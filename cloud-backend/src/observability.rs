//! Lightweight observability hooks for standalone SmartHome microservice.
use std::future::Future;

pub fn event(name: &str, fields: serde_json::Value) {
    crate::telemetry_shipper::record_event(Some("smarthome"), name, None);
    eprintln!(
        "{}",
        serde_json::json!({
            "event": name,
            "service": "PassiSmartHome",
            "fields": fields,
        })
    );
}

pub async fn send_traced(
    _client: &reqwest::Client,
    _span_name: &str,
    request: reqwest::RequestBuilder,
) -> Result<reqwest::Response, reqwest::Error> {
    request.send().await
}

pub async fn trace_span<F, T>(_name: &str, fut: F) -> T
where
    F: Future<Output = T>,
{
    fut.await
}

pub async fn trace_client_span<F, T>(_name: &str, fut: F) -> T
where
    F: Future<Output = T>,
{
    fut.await
}

pub async fn trace_db_span<F, T>(_name: &str, _sql: Option<&str>, fut: F) -> T
where
    F: Future<Output = T>,
{
    fut.await
}
