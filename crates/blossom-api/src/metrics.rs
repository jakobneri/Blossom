//! Statistik je HTTP-Anfrage (ADR 0005) und `GET /stats`.

use std::time::Instant;

use axum::{
    Json,
    extract::{MatchedPath, Query, Request, State},
    middleware::Next,
    response::Response,
};
use blossom_service::{ActorSlot, MetricRow, StatsReport};
use serde::Deserialize;

use crate::{
    AppState,
    auth::Auth,
    blocking,
    error::{ApiResult, ErrorBody},
};

/// Nur API, MCP und Login zählen; Web-Assets nicht.
const MEASURED: [&str; 4] = ["/api/", "/mcp", "/oauth/", "/.well-known/"];

/// Misst jede Anfrage unter [`MEASURED`]. Muss außen um alle Router liegen.
pub async fn layer(State(s): State<AppState>, mut req: Request, next: Next) -> Response {
    let path = req.uri().path();
    if !s.metrics_enabled() || !MEASURED.iter().any(|p| path.starts_with(p)) {
        return next.run(req).await;
    }
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map(|m| m.as_str().to_owned())
        .unwrap_or_else(|| path.to_owned());
    let name = format!("{} {route}", req.method());
    let slot = ActorSlot::default();
    req.extensions_mut().insert(slot.clone());
    let started = Instant::now();
    let res = next.run(req).await;
    s.record(
        MetricRow::new(
            "http",
            name,
            started.elapsed().as_micros() as i64,
            // Fehler: Status ab 400 (auch 401/404, etwa abgelaufene Tokens).
            res.status().as_u16() < 400,
        )
        .by(slot.get()),
    );
    res
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StatsParams {
    /// Zeitraum in Tagen: 1, 7 oder 30 (Standard 7)
    pub days: Option<u32>,
}

/// Statistik: Antwortzeiten, Suchen, Embeddings, Clients, Wachstum (ADR 0005).
#[utoipa::path(get, path = "/stats", tag = "system", params(StatsParams),
    responses((status = 200, body = StatsReport), (status = 403, body = ErrorBody)), security(("bearer" = [])))]
pub async fn stats(
    State(s): State<AppState>,
    Auth(a): Auth,
    Query(p): Query<StatsParams>,
) -> ApiResult<Json<StatsReport>> {
    let days = p.days.unwrap_or(7);
    Ok(Json(blocking(&s, move |svc| svc.stats(&a, days)).await?))
}
