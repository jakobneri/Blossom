use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};
use blossom_service::{
    FolderEntry, FolderListing, FolderOpResult,
    domain::{FolderPath, Id, Note},
};
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};

use crate::{
    AppState,
    auth::WsAuth,
    blocking,
    error::{ApiResult, ErrorBody},
};

#[derive(Debug, Deserialize, IntoParams, ToSchema)]
#[into_params(parameter_in = Query)]
pub struct FolderQuery {
    /// Ordnerpfad, leer für die Wurzel.
    #[serde(default)]
    pub path: String,
    /// Nur bei DELETE: Ordner samt Inhalt löschen (Notizen in den Papierkorb).
    #[serde(default)]
    pub recursive: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct FolderMove {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct NotesMove {
    pub ids: Vec<Id>,
    /// Zielordner, leer für die Wurzel.
    #[serde(default)]
    pub folder: String,
}

/// Ganzer Ordnerbaum als flache, sortierte Liste.
#[utoipa::path(get, path = "/folders", tag = "folders",
    responses((status = 200, body = Vec<FolderEntry>)), security(("bearer" = [])))]
pub async fn tree(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
) -> ApiResult<Json<Vec<FolderEntry>>> {
    Ok(Json(blocking(&s, move |svc| svc.folder_tree(&a)).await?))
}

/// Inhalt eines Ordners: direkte Unterordner und Notizen.
#[utoipa::path(get, path = "/folders/list", tag = "folders", params(FolderQuery),
    responses((status = 200, body = FolderListing), (status = 422, body = ErrorBody)), security(("bearer" = [])))]
pub async fn list(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Query(q): Query<FolderQuery>,
) -> ApiResult<Json<FolderListing>> {
    Ok(Json(
        blocking(&s, move |svc| svc.list_folder(&a, &q.path)).await?,
    ))
}

/// Leeren Ordner anlegen (idempotent).
#[utoipa::path(post, path = "/folders", tag = "folders", request_body = FolderQuery,
    responses((status = 201, body = FolderPath), (status = 422, body = ErrorBody)), security(("bearer" = [])))]
pub async fn create(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Json(q): Json<FolderQuery>,
) -> ApiResult<(StatusCode, Json<FolderPath>)> {
    let path = blocking(&s, move |svc| svc.create_folder(&a, &q.path)).await?;
    Ok((StatusCode::CREATED, Json(path)))
}

/// Leeren Ordner entfernen; Ordner mit Notizen → 409.
#[utoipa::path(delete, path = "/folders", tag = "folders", params(FolderQuery),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)), security(("bearer" = [])))]
pub async fn delete(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Query(q): Query<FolderQuery>,
) -> ApiResult<StatusCode> {
    if q.recursive {
        blocking(&s, move |svc| svc.delete_folder_tree(&a, &q.path)).await?;
    } else {
        blocking(&s, move |svc| svc.delete_folder(&a, &q.path)).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Ordner umbenennen/verschieben; Inhalte werden mit dem Ziel zusammengeführt.
#[utoipa::path(post, path = "/folders/move", tag = "folders", request_body = FolderMove,
    responses((status = 200, body = FolderOpResult), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn move_folder(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Json(m): Json<FolderMove>,
) -> ApiResult<Json<FolderOpResult>> {
    Ok(Json(
        blocking(&s, move |svc| svc.move_folder(&a, &m.from, &m.to)).await?,
    ))
}

/// Mehrere Notizen in einen Ordner verschieben.
#[utoipa::path(post, path = "/notes/move", tag = "notes", request_body = NotesMove,
    responses((status = 200, body = Vec<Note>), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn move_notes(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Json(m): Json<NotesMove>,
) -> ApiResult<Json<Vec<Note>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.move_notes(&a, &m.ids, &m.folder)).await?,
    ))
}
