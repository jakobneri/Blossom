//! MCP-Server unter `/mcp` (Spec §9): Streamable HTTP, zustandslos, JSON-Antworten.
//!
//! Die Tools sind dünn wie die REST-Handler: Parameter prüfen, Service-Schicht aufrufen,
//! Ergebnis als JSON zurückgeben. Die Anmeldung (Bearer-Token aus dem OAuth-Server oder
//! ein API-Token) passiert vor rmcp in einer axum-Middleware; der `Actor` reist in den
//! Request-Extensions mit.

mod params;
mod tools;

use std::sync::Arc;

use axum::{
    Router,
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use blossom_service::{Service, domain::Actor};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager,
};

pub use tools::Blossom;

/// Größte MCP-Anfrage (Notizen bis 1 MiB plus JSON-RPC-Hülle).
const MAX_BODY: usize = 2 * 1024 * 1024;

/// Router für `/mcp`. `allowed_hosts`: Hostnamen, unter denen der Server erreichbar ist
/// (Schutz gegen DNS-Rebinding); localhost ist immer dabei.
pub fn router(service: Arc<Service>, allowed_hosts: &[String]) -> Router {
    let mut hosts = vec![
        "localhost".to_owned(),
        "127.0.0.1".to_owned(),
        "::1".to_owned(),
    ];
    hosts.extend(allowed_hosts.iter().cloned());
    let config = StreamableHttpServerConfig::default()
        // Keine Sessions, keine offenen SSE-Streams: jede Anfrage steht für sich.
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_sse_keep_alive(None)
        .with_max_request_body_bytes(MAX_BODY)
        .with_allowed_hosts(hosts);
    let svc = Arc::clone(&service);
    let mcp = StreamableHttpService::new(
        move || Ok(Blossom::new(Arc::clone(&svc))),
        Arc::new(NeverSessionManager::default()),
        config,
    );
    Router::new()
        .route_service("/mcp", mcp)
        .layer(axum::middleware::from_fn_with_state(service, authenticate))
}

/// Bearer-Token prüfen und den `Actor` anhängen. Ohne gültiges Token 401; blossomd
/// ergänzt `WWW-Authenticate` mit dem Resource-Metadata-Dokument (RFC 9728).
async fn authenticate(State(svc): State<Arc<Service>>, mut req: Request, next: Next) -> Response {
    let token = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|t| t.trim().to_owned());
    let actor: Option<Actor> = match token {
        Some(t) => tokio::task::spawn_blocking(move || svc.authenticate(&t))
            .await
            .ok()
            .and_then(Result::ok),
        None => None,
    };
    match actor {
        Some(actor) => {
            req.extensions_mut().insert(actor);
            next.run(req).await
        }
        None => (
            StatusCode::UNAUTHORIZED,
            axum::Json(serde_json::json!({
                "error": "unauthorized",
                "message": "missing or invalid bearer token",
            })),
        )
            .into_response(),
    }
}
