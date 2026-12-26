//! Static SPA file server for `/smart-home` and `/smart-home/*`.
use axum::{
    Router,
    body::Body,
    extract::{Request, State},
    http::{Method, StatusCode, header},
    middleware::{self, Next},
    response::Response,
};
use std::{
    path::{Component, Path, PathBuf},
    sync::Arc,
};

#[derive(Clone)]
struct SmartHomeStaticRoot(Arc<PathBuf>);

pub fn with_smarthome_static(app: Router) -> Result<Router, &'static str> {
    let root = match std::env::var_os("PASSI_SMARTHOME_WWWROOT").filter(|v| !v.is_empty()) {
        Some(value) => PathBuf::from(value),
        None => {
            let default = PathBuf::from("/app/public");
            if default.is_dir() {
                default
            } else {
                return Ok(app);
            }
        }
    };
    if !root.is_absolute() {
        return Err("SmartHome wwwroot must be an absolute directory");
    }
    let root = root
        .canonicalize()
        .map_err(|_| "SmartHome wwwroot does not exist")?;
    if !root.is_dir() {
        return Err("SmartHome wwwroot is not a directory");
    }
    Ok(app.layer(middleware::from_fn_with_state(
        SmartHomeStaticRoot(Arc::new(root)),
        endpoint,
    )))
}

async fn endpoint(
    State(root): State<SmartHomeStaticRoot>,
    request: Request,
    next: Next,
) -> Response {
    let method = request.method().clone();
    let original_path = request.uri().path().to_owned();
    let response = next.run(request).await;
    if response.status() != StatusCode::NOT_FOUND {
        return response;
    }

    let relative = if original_path == "/smart-home" || original_path == "/smart-home/" {
        "/index.html"
    } else if let Some(rest) = original_path.strip_prefix("/smart-home/") {
        if rest.is_empty() {
            "/index.html"
        } else {
            &original_path["/smart-home".len()..]
        }
    } else {
        return response;
    };

    if method != Method::GET && method != Method::HEAD {
        return Response::builder()
            .status(StatusCode::METHOD_NOT_ALLOWED)
            .body(Body::empty())
            .unwrap();
    }

    if let Some((bytes, media_type, immutable)) = resolve_file(&root.0, relative).await {
        return build_response(&method, bytes, media_type, immutable);
    }

    if relative
        .rsplit('/')
        .next()
        .is_some_and(|segment| segment.contains('.'))
    {
        return response;
    }

    match resolve_file(&root.0, "/index.html").await {
        Some((bytes, media_type, _)) => build_response(&method, bytes, media_type, false),
        None => response,
    }
}

async fn resolve_file(root: &Path, relative: &str) -> Option<(Vec<u8>, &'static str, bool)> {
    let rel = relative.trim_start_matches('/');
    if rel.is_empty() {
        return None;
    }
    let candidate_rel = Path::new(rel);
    if candidate_rel
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return None;
    }
    let joined = root.join(candidate_rel);
    let canonical = tokio::fs::canonicalize(&joined).await.ok()?;
    if !canonical.starts_with(root) {
        return None;
    }
    let meta = tokio::fs::metadata(&canonical).await.ok()?;
    if !meta.is_file() || meta.len() > 16 * 1024 * 1024 {
        return None;
    }
    let bytes = tokio::fs::read(&canonical).await.ok()?;
    let ext = canonical
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let media_type = match ext.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    };
    let immutable = rel.starts_with("assets/") && ext != "html";
    Some((bytes, media_type, immutable))
}

fn build_response(
    method: &Method,
    bytes: Vec<u8>,
    media_type: &'static str,
    immutable: bool,
) -> Response {
    let cache = if immutable {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache, no-store, must-revalidate"
    };
    let len = bytes.len();
    let body = if *method == Method::HEAD {
        Body::empty()
    } else {
        Body::from(bytes)
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, media_type)
        .header(header::CONTENT_LENGTH, len.to_string())
        .header(header::CACHE_CONTROL, cache)
        .body(body)
        .unwrap()
}
