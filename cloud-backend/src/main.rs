use axum::{
    Router,
    http::{StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use smarthome_rust::{
    SmartHomeBffState, SmartHomeState,
    http_smarthome::with_smarthome_arc,
    http_static::with_smarthome_static,
    transport_tls::{TlsListener, TransportSecurity},
    with_smarthome_bff,
};
use std::{env, error::Error, net::SocketAddr, sync::Arc};

async fn health() -> impl IntoResponse {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/json; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        "{\"status\":\"ok\"}",
    )
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let address: SocketAddr =
        match env::var("PASSI_SMARTHOME_LISTEN").or_else(|_| env::var("PASSI_RUST_LISTEN")) {
            Ok(value) if !value.trim().is_empty() => value.parse()?,
            _ => {
                let port = env::var("PORT")
                    .ok()
                    .filter(|v| !v.trim().is_empty())
                    .unwrap_or_else(|| "5091".into());
                format!("0.0.0.0:{port}").parse()?
            }
        };

    let state = SmartHomeState::from_environment(address)
        .await?
        .ok_or("PASSI_SMARTHOME_CONFIG or PASSI_CONTRACT_SMARTHOME_CONFIG is required")?;
    let state = Arc::new(state);

    let mut app = Router::new()
        .route("/health", get(health))
        .route("/smart-home/health", get(health));
    app = with_smarthome_arc(app, Arc::clone(&state));

    if let Some(bff_state) = SmartHomeBffState::from_environment(Arc::clone(&state)).await? {
        app = with_smarthome_bff(app, bff_state);
    }

    app = with_smarthome_static(app)?;
    app = smarthome_rust::telemetry_shipper::with_telemetry_layer(app, "smarthome", false);

    if let (Some(tls_addr), Some((cert, key))) = (state.tls_address(), state.tls_material()) {
        let tls_listener = if tls_addr.ip().is_loopback() {
            TlsListener::bind(tls_addr, cert, key).await?
        } else {
            TlsListener::bind_public(tls_addr, cert, key).await?
        };
        let tls_app = app.clone();
        tokio::spawn(async move {
            let _ = axum::serve(
                tls_listener,
                tls_app.into_make_service_with_connect_info::<TransportSecurity>(),
            )
            .await;
        });
    }

    let listener = tokio::net::TcpListener::bind(address).await?;
    eprintln!("smarthome-rust listening on {address}");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}
