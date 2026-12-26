//! Browser BFF for `/api/smarthome` and `/api/smarthome/*` backed by the shared
//! Passi WebApp DataProtection cookie, antiforgery CSRF validation, OIDC token
//! auto-refresh, and zero-hop in-process SmartHome dispatch.
use crate::http_smarthome::{SmartHomeState, empty, with_smarthome_arc};
use crate::news_context::{Config as ContextConfig, NewsContext, SavedAuthTicket};
use axum::{
    Router,
    body::{Body, to_bytes},
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::Response,
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio_postgres::NoTls;
use tower::ServiceExt;
use uuid::Uuid;

const PRODUCTION_SESSION_SECONDS: i64 = 30 * 86_400;
const ACCESS_TOKEN_REFRESH_LEEWAY_SECS: i64 = 60;
const REFRESH_CACHE_TTL: Duration = Duration::from_secs(15);
const REFRESH_CACHE_MAX_ENTRIES: usize = 512;
const EMAIL_CLAIM: &str = "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/emailaddress";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WebConfigFile {
    postgres_url: String,
    context: ContextConfig,
    web_login: Option<WebLoginConfig>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WebLoginConfig {
    provider_url: String,
    client_id: String,
}

#[derive(Clone)]
struct RefreshedTokens {
    access_token: String,
    refresh_token: Option<String>,
    id_token: Option<String>,
    cached_at: Instant,
}

enum RefreshSlot {
    InFlight(Arc<tokio::sync::Notify>),
    Done(RefreshedTokens),
}

struct TokenRefresher {
    origin: url::Url,
    client_id: String,
    client: reqwest::Client,
    token_endpoint: Mutex<Option<url::Url>>,
    refresh_slots: tokio::sync::Mutex<HashMap<String, RefreshSlot>>,
}

pub struct SmartHomeBffState {
    context: NewsContext,
    refresher: Option<TokenRefresher>,
    internal_router: Router,
}

impl TokenRefresher {
    fn new(cfg: WebLoginConfig) -> Result<Self, &'static str> {
        let mut origin =
            url::Url::parse(&cfg.provider_url).map_err(|_| "Invalid WebLogin providerUrl")?;
        if origin.scheme() != "https"
            || origin.host_str().is_none_or(str::is_empty)
            || !origin.username().is_empty()
            || origin.password().is_some()
            || origin.query().is_some()
            || origin.fragment().is_some()
        {
            return Err("WebLogin providerUrl must be a clean HTTPS origin");
        }
        origin.set_path("/");
        if cfg.client_id.trim().is_empty() {
            return Err("WebLogin clientId is required");
        }
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| "Cannot construct OIDC refresh HTTP client")?;
        Ok(Self {
            origin,
            client_id: cfg.client_id,
            client,
            token_endpoint: Mutex::new(None),
            refresh_slots: tokio::sync::Mutex::new(HashMap::new()),
        })
    }

    async fn refresh_session(
        &self,
        headers: &HeaderMap,
        context: &NewsContext,
        ticket: &SavedAuthTicket,
    ) -> Option<(String, Vec<HeaderValue>)> {
        let old_refresh = ticket.refresh_token.as_deref().filter(|v| !v.is_empty())?;
        let tokens = self.exchange_coalesced(old_refresh).await?;
        let now = Utc::now();
        let expires =
            now.checked_add_signed(chrono::Duration::seconds(PRODUCTION_SESSION_SECONDS))?;
        let rfc = |date: DateTime<Utc>| date.format("%a, %d %b %Y %H:%M:%S GMT").to_string();

        let mut claims = ticket.claims.clone();
        replace_claim(&mut claims, "access_token", &tokens.access_token);
        if let Some(id_token) = &tokens.id_token {
            replace_claim(&mut claims, "id_token", id_token);
        }
        if let Some(refresh_token) = &tokens.refresh_token {
            replace_claim(&mut claims, "refresh_token", refresh_token);
        }

        let mut properties = ticket.properties.clone();
        properties.insert(".expires".into(), rfc(expires));
        properties.insert(".Token.access_token".into(), tokens.access_token.clone());
        if let Some(id_token) = &tokens.id_token {
            properties.insert(".Token.id_token".into(), id_token.clone());
        }
        if let Some(refresh_token) = &tokens.refresh_token {
            properties.insert(".Token.refresh_token".into(), refresh_token.clone());
        }

        let cookie = context.issue_web_cookie(claims, properties)?;
        let request_cookie = |key: &str| {
            headers
                .get_all(header::COOKIE)
                .iter()
                .filter_map(|value| value.to_str().ok())
                .flat_map(|value| value.split(';'))
                .filter_map(|value| value.trim().split_once('='))
                .rfind(|(name, _)| name.eq_ignore_ascii_case(key))
                .map(|(_, value)| value.trim_matches('"'))
        };
        let old_chunks = request_cookie(".AspNetCore.Cookies")
            .and_then(|value| value.strip_prefix("chunks-"))
            .filter(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(0);
        let mut set_cookies = Vec::new();
        for line in crate::admin_cookie::auth_cookie_headers(
            &cookie,
            Some(expires),
            "; path=/; secure; samesite=lax; httponly",
            old_chunks,
            |key| request_cookie(key).is_some_and(|value| !value.is_empty()),
        ) {
            if let Ok(val) = HeaderValue::from_str(&line) {
                set_cookies.push(val);
            }
        }
        Some((tokens.access_token, set_cookies))
    }

    async fn exchange_coalesced(&self, refresh_token: &str) -> Option<RefreshedTokens> {
        let key: String = Sha256::digest(refresh_token.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        loop {
            let waiter = {
                let mut slots = self.refresh_slots.lock().await;
                let now = Instant::now();
                slots.retain(|_, slot| match slot {
                    RefreshSlot::InFlight(_) => true,
                    RefreshSlot::Done(done) => {
                        now.saturating_duration_since(done.cached_at) < REFRESH_CACHE_TTL
                    }
                });
                match slots.get(&key) {
                    Some(RefreshSlot::Done(done)) => return Some(done.clone()),
                    Some(RefreshSlot::InFlight(notify)) => Some(Arc::clone(notify)),
                    None => {
                        if slots.len() >= REFRESH_CACHE_MAX_ENTRIES {
                            slots.retain(|_, slot| matches!(slot, RefreshSlot::InFlight(_)));
                        }
                        let notify = Arc::new(tokio::sync::Notify::new());
                        slots.insert(key.clone(), RefreshSlot::InFlight(Arc::clone(&notify)));
                        drop(slots);
                        let result = self.exchange(refresh_token).await;
                        let mut slots = self.refresh_slots.lock().await;
                        if let Some(tokens) = &result {
                            slots.insert(key.clone(), RefreshSlot::Done(tokens.clone()));
                        } else {
                            slots.remove(&key);
                        }
                        notify.notify_waiters();
                        return result;
                    }
                }
            };
            if let Some(notify) = waiter {
                notify.notified().await;
            }
        }
    }

    async fn exchange(&self, refresh_token: &str) -> Option<RefreshedTokens> {
        let cached = self.token_endpoint.lock().ok()?.clone();
        let endpoint = match cached {
            Some(url) => url,
            None => {
                let discovery_url = self
                    .origin
                    .join("openidc/.well-known/openid-configuration")
                    .ok()?;
                let resp = self
                    .client
                    .get(discovery_url)
                    .header("custom_trace_id", Uuid::new_v4().to_string())
                    .send()
                    .await
                    .ok()?;
                if !resp.status().is_success() {
                    return None;
                }
                let doc: Value = resp.json().await.ok()?;
                let raw = doc.get("token_endpoint")?.as_str()?;
                let parsed = url::Url::parse(raw).ok()?;
                if parsed.origin() != self.origin.origin()
                    || !parsed.username().is_empty()
                    || parsed.password().is_some()
                    || parsed.fragment().is_some()
                {
                    return None;
                }
                if let Ok(mut guard) = self.token_endpoint.lock() {
                    *guard = Some(parsed.clone());
                }
                parsed
            }
        };
        let resp = self
            .client
            .post(endpoint)
            .header("custom_trace_id", Uuid::new_v4().to_string())
            .form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
                ("client_id", self.client_id.as_str()),
            ])
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let tokens: Value = resp.json().await.ok()?;
        let access_token = tokens
            .get("access_token")
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())?
            .to_owned();
        let new_refresh = tokens
            .get("refresh_token")
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_owned);
        let id_token = tokens
            .get("id_token")
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_owned);
        Some(RefreshedTokens {
            access_token,
            refresh_token: new_refresh,
            id_token,
            cached_at: Instant::now(),
        })
    }
}

fn replace_claim(claims: &mut Vec<(String, String)>, key: &str, value: &str) {
    if let Some((_, slot)) = claims.iter_mut().find(|(k, _)| k == key) {
        *slot = value.to_owned();
    } else {
        claims.push((key.to_owned(), value.to_owned()));
    }
}

fn access_token_needs_refresh(token: &str, now_unix: i64) -> bool {
    let mut parts = token.split('.');
    let Some(_header) = parts.next() else {
        return false;
    };
    let Some(payload) = parts.next() else {
        return false;
    };
    if parts.next().is_none() || parts.next().is_some() {
        return false;
    }
    let Ok(bytes) = URL_SAFE_NO_PAD.decode(payload) else {
        return false;
    };
    let Ok(claims) = serde_json::from_slice::<Value>(&bytes) else {
        return false;
    };
    let Some(exp) = claims.get("exp").and_then(Value::as_i64) else {
        return false;
    };
    exp <= now_unix.saturating_add(ACCESS_TOKEN_REFRESH_LEEWAY_SECS)
}

impl SmartHomeBffState {
    pub async fn from_environment(
        smarthome: Arc<SmartHomeState>,
    ) -> Result<Option<Self>, &'static str> {
        let Some(path) = std::env::var_os("PASSI_SMARTHOME_WEB_CONFIG")
            .or_else(|| std::env::var_os("PASSI_NEWS_CONFIG"))
            .filter(|v| !v.is_empty())
        else {
            return Ok(None);
        };
        let canonical = Path::new(&path)
            .canonicalize()
            .map_err(|_| "Cannot locate SmartHome web config")?;
        let raw = std::fs::read(&canonical).map_err(|_| "Cannot read SmartHome web config")?;
        if raw.is_empty() || raw.len() > 262_144 {
            return Err("Invalid SmartHome web config size");
        }
        let cfg: WebConfigFile =
            serde_json::from_slice(&raw).map_err(|_| "Invalid SmartHome web config JSON")?;
        let (mut client, connection) = tokio_postgres::connect(&cfg.postgres_url, NoTls)
            .await
            .map_err(|_| "Cannot connect to WebApp DataProtection database")?;
        tokio::spawn(async move {
            let _ = connection.await;
        });
        let context = NewsContext::load_production(cfg.context, &mut client).await?;
        context.enable_refresh(cfg.postgres_url);
        let refresher = cfg.web_login.map(TokenRefresher::new).transpose()?;
        let internal_router = with_smarthome_arc(Router::new(), smarthome);
        Ok(Some(Self {
            context,
            refresher,
            internal_router,
        }))
    }
}

pub fn with_smarthome_bff(router: Router, state: SmartHomeBffState) -> Router {
    router.layer(middleware::from_fn_with_state(
        Arc::new(state),
        dispatch_bff,
    ))
}

async fn dispatch_bff(
    State(state): State<Arc<SmartHomeBffState>>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    let trimmed = path.trim_end_matches('/');
    if !trimmed.eq_ignore_ascii_case("/api/smarthome")
        && !trimmed
            .get(..15)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("/api/smarthome/"))
    {
        return next.run(request).await;
    }

    if request.method() == Method::GET && trimmed.eq_ignore_ascii_case("/api/smarthome/session") {
        let headers = request.headers();
        let (authenticated, claims) = state.context.user_identity(headers);
        let email = claims
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(EMAIL_CLAIM) || k.eq_ignore_ascii_case("email"))
            .map(|(_, v)| v.clone());
        let mut resp = crate::http_format::json(
            StatusCode::OK,
            json!({
                "authenticated": authenticated,
                "email": email,
            }),
            headers,
        );
        resp.headers_mut()
            .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
        return resp;
    }

    let renewal = state.context.prepare_renewal(request.headers(), Utc::now());
    let req_headers = request.headers().clone();
    let mut response = handle_bff_request(&state, request).await;
    if let Some(pending) = renewal
        && !response.headers().contains_key(header::SET_COOKIE)
    {
        state
            .context
            .apply_renewal(&mut response, pending, &req_headers);
    }
    response
}

fn bff_route_component(input: &str) -> Option<String> {
    fn byte_at(bytes: &[u8], at: usize) -> Option<u8> {
        if bytes.get(at) != Some(&b'%') {
            return None;
        }
        let hi = char::from(*bytes.get(at + 1)?).to_digit(16)?;
        let lo = char::from(*bytes.get(at + 2)?).to_digit(16)?;
        Some((hi * 16 + lo) as u8)
    }
    let source = input.as_bytes();
    let mut output = Vec::with_capacity(source.len());
    let mut at = 0;
    while at < source.len() {
        let Some(first) = byte_at(source, at) else {
            output.push(source[at]);
            at += 1;
            continue;
        };
        if first == 0 {
            return None;
        }
        if first == b'/' {
            output.extend_from_slice(&source[at..at + 3]);
            at += 3;
            continue;
        }
        if first.is_ascii() {
            output.push(first);
            at += 3;
            continue;
        }
        let width = match first {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => 0,
        };
        let mut scalar = [0; 4];
        scalar[0] = first;
        let complete = width != 0
            && (1..width).all(|offset| {
                if let Some(value) = byte_at(source, at + offset * 3) {
                    scalar[offset] = value;
                    value & 0xc0 == 0x80
                } else {
                    false
                }
            });
        if complete && std::str::from_utf8(&scalar[..width]).is_ok() {
            output.extend_from_slice(&scalar[..width]);
            at += width * 3;
        } else {
            output.extend_from_slice(&source[at..at + 3]);
            at += 3;
        }
    }
    String::from_utf8(output).ok()
}

pub(crate) fn smart_home_bff_route(
    method: &Method,
    path: &str,
) -> Result<(String, bool, usize, bool), StatusCode> {
    let parts: Vec<_> = path.trim_end_matches('/').split('/').collect();
    let write = *method == Method::POST;
    if *method == Method::GET && parts.len() == 3 {
        return Ok((String::new(), false, 4096, false));
    }
    if *method == Method::GET
        && parts.len() == 4
        && (parts[3].eq_ignore_ascii_case("access") || parts[3].eq_ignore_ascii_case("csrf"))
    {
        return Ok((
            "access".to_owned(),
            false,
            4096,
            parts[3].eq_ignore_ascii_case("csrf"),
        ));
    }
    if write && parts.len() == 4 && parts[3].eq_ignore_ascii_case("homes") {
        return Ok(("homes".to_owned(), true, 4096, false));
    }
    if write
        && parts
            .get(3)
            .is_some_and(|s| s.eq_ignore_ascii_case("homes"))
    {
        let Some(home) = parts.get(4).and_then(|s| Uuid::parse_str(s).ok()) else {
            return Err(StatusCode::NOT_FOUND);
        };
        if parts.len() == 6
            && (parts[5].eq_ignore_ascii_case("enrollment")
                || parts[5].eq_ignore_ascii_case("revoke"))
        {
            return Ok((
                format!("homes/{home}/{}", parts[5].to_ascii_lowercase()),
                false,
                4096,
                false,
            ));
        }
        const COMPONENT: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
            .remove(b'-')
            .remove(b'.')
            .remove(b'_')
            .remove(b'~');
        if parts.len() == 8
            && parts[5].eq_ignore_ascii_case("devices")
            && (parts[7].eq_ignore_ascii_case("power") || parts[7].eq_ignore_ascii_case("schedule"))
        {
            let Some(device) = bff_route_component(parts[6]) else {
                return Err(StatusCode::BAD_REQUEST);
            };
            let action = parts[7].to_ascii_lowercase();
            let limit = if action == "schedule" {
                64 * 1024
            } else {
                4096
            };
            return Ok((
                format!(
                    "homes/{home}/devices/{}/{action}",
                    percent_encoding::utf8_percent_encode(&device, COMPONENT)
                ),
                true,
                limit,
                false,
            ));
        }
        if parts.len() == 9
            && parts[5].eq_ignore_ascii_case("devices")
            && parts[7].eq_ignore_ascii_case("schedule")
            && parts[8].eq_ignore_ascii_case("resume")
        {
            let Some(device) = bff_route_component(parts[6]) else {
                return Err(StatusCode::BAD_REQUEST);
            };
            return Ok((
                format!(
                    "homes/{home}/devices/{}/schedule/resume",
                    percent_encoding::utf8_percent_encode(&device, COMPONENT)
                ),
                true,
                4096,
                false,
            ));
        }
    }
    Err(StatusCode::NOT_FOUND)
}

struct BffTokenSession {
    access_token: String,
    set_cookies: Vec<HeaderValue>,
    refreshed: bool,
}

async fn resolve_token(state: &SmartHomeBffState, headers: &HeaderMap) -> Option<BffTokenSession> {
    let ticket = state.context.saved_auth_ticket(headers)?;
    if access_token_needs_refresh(&ticket.access_token, Utc::now().timestamp())
        && let Some(refresher) = state.refresher.as_ref()
        && let Some((access_token, set_cookies)) = refresher
            .refresh_session(headers, &state.context, &ticket)
            .await
    {
        return Some(BffTokenSession {
            access_token,
            set_cookies,
            refreshed: true,
        });
    }
    Some(BffTokenSession {
        access_token: ticket.access_token,
        set_cookies: Vec::new(),
        refreshed: false,
    })
}

async fn refresh_on_401(
    state: &SmartHomeBffState,
    headers: &HeaderMap,
    session: &mut BffTokenSession,
) -> bool {
    if session.refreshed {
        return false;
    }
    let Some(refresher) = state.refresher.as_ref() else {
        return false;
    };
    let Some(ticket) = state.context.saved_auth_ticket(headers) else {
        return false;
    };
    let Some((access_token, set_cookies)) = refresher
        .refresh_session(headers, &state.context, &ticket)
        .await
    else {
        return false;
    };
    session.access_token = access_token;
    session.set_cookies = set_cookies;
    session.refreshed = true;
    true
}

fn attach_set_cookies(response: &mut Response, set_cookies: &[HeaderValue]) {
    for value in set_cookies {
        response
            .headers_mut()
            .append(header::SET_COOKIE, value.clone());
    }
}

async fn call_internal(
    router: &Router,
    method: Method,
    relative: &str,
    access_token: &str,
    payload: Option<&str>,
    incoming_headers: &HeaderMap,
) -> Result<(StatusCode, Vec<u8>), ()> {
    let uri = if relative.is_empty() {
        "/passiapi/api/smarthome".to_owned()
    } else {
        format!("/passiapi/api/smarthome/{relative}")
    };
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {access_token}"));
    if let Some(proto) = incoming_headers.get("x-forwarded-proto") {
        builder = builder.header("x-forwarded-proto", proto);
    }
    if let Some(forwarded_for) = incoming_headers.get("x-forwarded-for") {
        builder = builder.header("x-forwarded-for", forwarded_for);
    }
    if let Some(corr) = incoming_headers.get("x-correlation-id") {
        builder = builder.header("x-correlation-id", corr);
    }
    let body = if let Some(raw) = payload {
        builder = builder.header(header::CONTENT_TYPE, "application/json; charset=utf-8");
        Body::from(raw.to_owned())
    } else {
        Body::empty()
    };
    let req = builder.body(body).map_err(|_| ())?;
    let resp = router.clone().oneshot(req).await.map_err(|_| ())?;
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), 4 * 1024 * 1024)
        .await
        .map_err(|_| ())?;
    Ok((status, bytes.to_vec()))
}

async fn handle_bff_request(state: &SmartHomeBffState, request: Request) -> Response {
    let write = request.method() == Method::POST;
    let (relative, bind_json, body_limit, csrf_endpoint) =
        match smart_home_bff_route(request.method(), request.uri().path()) {
            Ok(parsed) => parsed,
            Err(status) => return empty(status),
        };
    let (parts, body) = request.into_parts();
    let headers = &parts.headers;
    let mut token_session = resolve_token(state, headers).await;
    let media = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    if write {
        let tokens: Vec<_> = headers
            .get_all("RequestVerificationToken")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .collect();
        let valid = !tokens.is_empty() && state.context.validate(headers, &tokens.join(","));
        if !valid {
            return crate::http_format::encoded(
                StatusCode::BAD_REQUEST,
                json!({
                    "type": "https://tools.ietf.org/html/rfc9110#section-15.5.1",
                    "title": "Bad Request",
                    "status": 400,
                })
                .to_string(),
                "application/problem+json",
                headers,
            );
        }
    }

    let payload = if bind_json {
        if media != "application/json"
            && media != "text/json"
            && !(media.starts_with("application/") && media.ends_with("+json"))
        {
            return crate::http_format::encoded(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                json!({
                    "type": "https://tools.ietf.org/html/rfc9110#section-15.5.16",
                    "title": "Unsupported Media Type",
                    "status": 415,
                })
                .to_string(),
                "application/problem+json",
                headers,
            );
        }
        let bytes = match to_bytes(body, body_limit).await {
            Ok(bytes) => bytes,
            Err(_) => return empty(StatusCode::PAYLOAD_TOO_LARGE),
        };
        if bytes.is_empty() {
            return crate::http_format::encoded(
                StatusCode::BAD_REQUEST,
                json!({
                    "type": "https://tools.ietf.org/html/rfc9110#section-15.5.1",
                    "title": "One or more validation errors occurred.",
                    "status": 400,
                    "errors": { "": ["A non-empty request body is required."] },
                })
                .to_string(),
                "application/problem+json",
                headers,
            );
        }
        let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
        let raw: &serde_json::value::RawValue = match serde_json::from_slice(bytes) {
            Ok(raw) => raw,
            Err(_) => {
                return crate::http_format::encoded(
                    StatusCode::BAD_REQUEST,
                    json!({
                        "type": "https://tools.ietf.org/html/rfc9110#section-15.5.1",
                        "title": "One or more validation errors occurred.",
                        "status": 400,
                        "errors": { "$": ["Invalid JSON payload."] },
                    })
                    .to_string(),
                    "application/problem+json",
                    headers,
                );
            }
        };
        Some(raw.get().to_owned())
    } else {
        None
    };

    let mut response = if let Some(session) = token_session.as_mut() {
        let mut result = call_internal(
            &state.internal_router,
            parts.method.clone(),
            &relative,
            &session.access_token,
            payload.as_deref(),
            headers,
        )
        .await;
        if matches!(result, Ok((StatusCode::UNAUTHORIZED, _)))
            && refresh_on_401(state, headers, session).await
        {
            result = call_internal(
                &state.internal_router,
                parts.method,
                &relative,
                &session.access_token,
                payload.as_deref(),
                headers,
            )
            .await;
        }
        match result {
            Ok((StatusCode::OK, _)) if csrf_endpoint => {
                let mut resp = state
                    .context
                    .smart_home_response(headers)
                    .unwrap_or_else(|_| empty(StatusCode::INTERNAL_SERVER_ERROR));
                attach_set_cookies(&mut resp, &session.set_cookies);
                return resp;
            }
            Ok((status, bytes)) if !status.is_redirection() => {
                let text = String::from_utf8_lossy(
                    bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes),
                )
                .into_owned();
                let mut resp = Response::new(Body::from(if status == StatusCode::NO_CONTENT {
                    String::new()
                } else {
                    text
                }));
                *resp.status_mut() = status;
                if status != StatusCode::NO_CONTENT {
                    resp.headers_mut().insert(
                        header::CONTENT_TYPE,
                        "application/json; charset=utf-8".parse().unwrap(),
                    );
                }
                attach_set_cookies(&mut resp, &session.set_cookies);
                resp
            }
            _ => empty(StatusCode::BAD_GATEWAY),
        }
    } else {
        empty(StatusCode::UNAUTHORIZED)
    };
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bff_routes_schedule_and_resume_with_expected_limits() {
        let home = Uuid::new_v4();
        let (rel, bind, limit, csrf) = smart_home_bff_route(
            &Method::POST,
            &format!("/api/smarthome/homes/{home}/devices/Plug.Main%3A01/schedule"),
        )
        .expect("schedule route");
        assert_eq!(rel, format!("homes/{home}/devices/Plug.Main%3A01/schedule"));
        assert!(bind);
        assert_eq!(limit, 64 * 1024);
        assert!(!csrf);

        let (rel, bind, limit, csrf) = smart_home_bff_route(
            &Method::POST,
            &format!("/api/smarthome/homes/{home}/devices/Plug.Main%3A01/schedule/resume"),
        )
        .expect("resume route");
        assert_eq!(
            rel,
            format!("homes/{home}/devices/Plug.Main%3A01/schedule/resume")
        );
        assert!(bind);
        assert_eq!(limit, 4096);
        assert!(!csrf);
    }
}
