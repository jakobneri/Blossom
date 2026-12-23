use axum::{
    Json,
    extract::{Path, State},
};
use blossom_service::domain::{Weg, WegSummary};

use crate::{
    AppState,
    auth::WsAuth,
    blocking,
    error::{ApiResult, ErrorBody},
};

/// Wege: Abläufe im Code in Alltagssprache (ADR 0027).
#[utoipa::path(
    get,
    path = "/wege",
    tag = "wege",
    responses((status = 200, body = Vec<WegSummary>)),
    security(("bearer" = []))
)]
pub async fn list(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
) -> ApiResult<Json<Vec<WegSummary>>> {
    Ok(Json(blocking(&s, move |svc| svc.list_wege(&a)).await?))
}

/// Ein Weg mit Zeilen, Signaturen und Doku aus dem Code-Graphen.
#[utoipa::path(
    get,
    path = "/wege/{id}",
    tag = "wege",
    params(("id" = String, Path)),
    responses((status = 200, body = Weg), (status = 404, body = ErrorBody)),
    security(("bearer" = []))
)]
pub async fn get(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<String>,
) -> ApiResult<Json<Weg>> {
    Ok(Json(blocking(&s, move |svc| svc.get_weg(&a, &id)).await?))
}
