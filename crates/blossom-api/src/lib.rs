//! REST-Handler (/api/v1), OpenAPI.
//!
//! Handler sind dünn: Eingaben prüfen, die Service-Schicht aufrufen, Antwort serialisieren.

use std::sync::Arc;

use axum::{Json, Router, extract::State, routing::get};
use blossom_service::{HealthReport, Service};

pub type AppState = Arc<Service>;

/// Baut den Router für `/health` und `/api/v1/*`.
pub fn router(service: AppState) -> Router {
    let v1 = Router::new().route("/health", get(health));
    Router::new()
        // Ohne Präfix für Uptime-Checks und systemd/Reverse-Proxy-Health-Probes.
        .route("/health", get(health))
        .nest("/api/v1", v1)
        .with_state(service)
}

async fn health(State(service): State<AppState>) -> Json<HealthReport> {
    Json(service.health())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    async fn get_json(path: &str) -> (StatusCode, serde_json::Value) {
        let service = Service::new(blossom_service::Store::open_in_memory().unwrap());
        let app = router(Arc::new(service));
        let res = app
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let body = to_bytes(res.into_body(), 64 * 1024).await.unwrap();
        let json = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
        (status, json)
    }

    #[tokio::test]
    async fn health_on_both_paths() {
        for path in ["/health", "/api/v1/health"] {
            let (status, json) = get_json(path).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(json["status"], "ok");
            assert_eq!(json["embed_model"], "unloaded");
            assert_eq!(json["database"]["ok"], true);
        }
    }

    #[tokio::test]
    async fn unknown_path_is_404() {
        let (status, _) = get_json("/nope").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}
