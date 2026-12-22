//! Felder, Themen und Gelesen-Marken der neuen Oberfläche (ADR 0026, docs/neu/vertrag.md).

use axum::{Json, extract::State, http::StatusCode};
use blossom_service::{FieldsView, ReadRequest};

use crate::{
    AppState,
    auth::WsAuth,
    blocking,
    error::{ApiResult, ErrorBody},
};

/// Felder aus den Einstellungen mit Themen, Zahlen, Gewicht und Farbtönen.
#[utoipa::path(get, path = "/fields", tag = "neu",
    responses((status = 200, body = FieldsView), (status = 403, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn fields(State(s): State<AppState>, WsAuth(a): WsAuth) -> ApiResult<Json<FieldsView>> {
    Ok(Json(blocking(&s, move |svc| svc.list_fields(&a)).await?))
}

/// Merkt die gelesene Version von Einträgen (höchstens 200). Unbekannte werden übergangen.
#[utoipa::path(post, path = "/entries/read", tag = "neu", request_body = ReadRequest,
    responses((status = 204), (status = 403, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn mark_read(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Json(req): Json<ReadRequest>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.mark_entries_read(&a, req)).await?;
    Ok(StatusCode::NO_CONTENT)
}
