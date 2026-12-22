//! Felder, Themen und Gelesen-Marken der neuen Oberfläche (ADR 0026, docs/neu/vertrag.md).

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use blossom_service::{
    EntryDetail, EntryKind, EntryPage, EntryQuery, FieldSearch, FieldSearchQuery, FieldsView,
    ReadRequest, domain::Id,
};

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

/// Einträge auflisten, neueste Änderung zuerst. Filter gelten zusammen; `unassigned` mit
/// `field` oder `topic` ist 422.
#[utoipa::path(get, path = "/entries", tag = "neu", params(EntryQuery),
    responses((status = 200, body = EntryPage), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn entries(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Query(q): Query<EntryQuery>,
) -> ApiResult<Json<EntryPage>> {
    Ok(Json(
        blocking(&s, move |svc| svc.list_entries(&a, &q)).await?,
    ))
}

/// Ein Eintrag mit Text und Verbindungen. Markiert nichts als gelesen.
#[utoipa::path(get, path = "/entries/{kind}/{id}", tag = "neu",
    params(("kind" = EntryKind, Path), ("id" = String, Path)),
    responses((status = 200, body = EntryDetail), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn entry(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path((kind, id)): Path<(EntryKind, Id)>,
) -> ApiResult<Json<EntryDetail>> {
    Ok(Json(
        blocking(&s, move |svc| svc.get_entry(&a, kind, id)).await?,
    ))
}

/// Suche wie `/search`, Treffer nach Feld gruppiert.
#[utoipa::path(get, path = "/search/fields", tag = "neu", params(FieldSearchQuery),
    responses((status = 200, body = FieldSearch)), security(("bearer" = [])))]
pub async fn search_fields(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Query(q): Query<FieldSearchQuery>,
) -> ApiResult<Json<FieldSearch>> {
    Ok(Json(
        blocking(&s, move |svc| svc.search_fields(&a, &q)).await?,
    ))
}
