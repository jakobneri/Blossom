//! MCP-Server unter `/mcp` (Spec §9): Streamable HTTP, zustandslos, JSON-Antworten.
//!
//! Die Tools sind dünn wie die REST-Handler: Parameter prüfen, Service-Schicht aufrufen,
//! Ergebnis als JSON zurückgeben. Die Anmeldung (Bearer-Token aus dem OAuth-Server oder
//! ein API-Token) passiert vor rmcp in einer axum-Middleware; der `Actor` reist in den
//! Request-Extensions mit.

mod params;
mod tools;

use std::{sync::Arc, time::Instant};

use axum::{
    Router,
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use blossom_service::{ActorSlot, MetricRow, Service, domain::Actor};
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
    let auth = Arc::clone(&svc);
    let actor: Option<Actor> = match token {
        Some(t) => tokio::task::spawn_blocking(move || auth.authenticate(&t))
            .await
            .ok()
            .and_then(Result::ok),
        None => None,
    };
    let Some(actor) = actor else {
        return (
            StatusCode::UNAUTHORIZED,
            axum::Json(serde_json::json!({
                "error": "unauthorized",
                "message": "missing or invalid bearer token",
            })),
        )
            .into_response();
    };
    if let Some(slot) = req.extensions().get::<ActorSlot>() {
        slot.set(actor.owner_id, actor.client_id);
    }
    let who = Some((actor.owner_id, actor.client_id));
    req.extensions_mut().insert(actor);
    if !svc.metrics_enabled() || req.method() != axum::http::Method::POST {
        return next.run(req).await;
    }
    // Statistik je Tool (ADR 0005): Toolname steht nur im JSON-RPC-Body.
    let (parts, body) = req.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, MAX_BODY).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let tool = tool_name(&bytes);
    let started = Instant::now();
    let res = next
        .run(Request::from_parts(parts, axum::body::Body::from(bytes)))
        .await;
    let Some(tool) = tool else { return res };
    let (parts, body) = res.into_parts();
    let bytes = axum::body::to_bytes(body, usize::MAX)
        .await
        .unwrap_or_default();
    let ok = parts.status.is_success() && !tool_failed(&bytes);
    svc.record(MetricRow::new("mcp", tool, started.elapsed().as_micros() as i64, ok).by(who));
    Response::from_parts(parts, axum::body::Body::from(bytes))
}

/// `params.name` eines `tools/call`.
fn tool_name(body: &[u8]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    (v.get("method")?.as_str()? == "tools/call")
        .then(|| v.pointer("/params/name")?.as_str().map(str::to_owned))
        .flatten()
}

/// JSON-RPC-Fehler oder Tool-Ergebnis mit `isError`.
fn tool_failed(body: &[u8]) -> bool {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else {
        return false;
    };
    v.get("error").is_some()
        || v.pointer("/result/isError")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tool_names_and_errors() {
        let call = br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{}}}"#;
        assert_eq!(tool_name(call).as_deref(), Some("search"));
        assert_eq!(tool_name(br#"{"method":"tools/list"}"#), None);
        assert_eq!(tool_name(b"nope"), None);
        assert!(tool_failed(br#"{"result":{"isError":true}}"#));
        assert!(tool_failed(br#"{"error":{"code":-32602}}"#));
        assert!(!tool_failed(br#"{"result":{"content":[]}}"#));
    }
}
