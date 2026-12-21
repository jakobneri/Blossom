use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use blossom_service::{
    NoteQuery, NoteSuggestions, Revision,
    domain::{Id, NewNote, Note, NotePatch, NoteSummary},
};
use serde::Deserialize;
use utoipa::IntoParams;

use crate::{
    AppState,
    auth::WsAuth,
    blocking,
    error::{ApiResult, ErrorBody},
};

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct VersionQuery {
    /// Erwartete aktuelle Version (Optimistic Locking, 409 bei Abweichung).
    pub version: Option<i64>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PathQuery {
    pub path: String,
}

#[utoipa::path(get, path = "/notes", tag = "notes", params(NoteQuery),
    responses((status = 200, body = Vec<NoteSummary>), (status = 401, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn list(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Query(q): Query<NoteQuery>,
) -> ApiResult<Json<Vec<NoteSummary>>> {
    Ok(Json(blocking(&s, move |svc| svc.list_notes(&a, &q)).await?))
}

/// Ohne `path` landet die Notiz in `Inbox/`; endet `path` auf `/`, ist es ein Ordner.
#[utoipa::path(post, path = "/notes", tag = "notes", request_body = NewNote,
    responses((status = 201, body = Note), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn create(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Json(input): Json<NewNote>,
) -> ApiResult<(StatusCode, Json<Note>)> {
    let note = blocking(&s, move |svc| svc.create_note(&a, input)).await?;
    Ok((StatusCode::CREATED, Json(note)))
}

#[utoipa::path(get, path = "/notes/by-path", tag = "notes", params(PathQuery),
    responses((status = 200, body = Note), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn by_path(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Query(q): Query<PathQuery>,
) -> ApiResult<Json<Note>> {
    Ok(Json(
        blocking(&s, move |svc| svc.get_note_by_path(&a, &q.path)).await?,
    ))
}

#[utoipa::path(get, path = "/notes/{id}", tag = "notes", params(("id" = String, Path)),
    responses((status = 200, body = Note), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn get(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
) -> ApiResult<Json<Note>> {
    Ok(Json(blocking(&s, move |svc| svc.get_note(&a, id)).await?))
}

#[utoipa::path(patch, path = "/notes/{id}", tag = "notes", params(("id" = String, Path)), request_body = NotePatch,
    responses((status = 200, body = Note), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn update(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
    Json(p): Json<NotePatch>,
) -> ApiResult<Json<Note>> {
    Ok(Json(
        blocking(&s, move |svc| svc.update_note(&a, id, p)).await?,
    ))
}

#[derive(Debug, serde::Deserialize, utoipa::ToSchema)]
pub struct RenameBody {
    pub title: String,
    pub version: Option<i64>,
}

/// Titel ändern und Dateinamen im Pfad mitziehen.
#[utoipa::path(post, path = "/notes/{id}/rename", tag = "notes", params(("id" = String, Path)), request_body = RenameBody,
    responses((status = 200, body = Note), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn rename(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
    Json(b): Json<RenameBody>,
) -> ApiResult<Json<Note>> {
    Ok(Json(
        blocking(&s, move |svc| svc.rename_note(&a, id, &b.title, b.version)).await?,
    ))
}

/// Soft-Delete; über die Revisionen wiederherstellbar.
#[utoipa::path(delete, path = "/notes/{id}", tag = "notes", params(("id" = String, Path), VersionQuery),
    responses((status = 200, body = Note), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn delete(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
    Query(v): Query<VersionQuery>,
) -> ApiResult<Json<Note>> {
    Ok(Json(
        blocking(&s, move |svc| svc.delete_note(&a, id, v.version)).await?,
    ))
}

#[utoipa::path(get, path = "/notes/{id}/revisions", tag = "notes", params(("id" = String, Path)),
    responses((status = 200, body = [Revision<Note>]), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn revisions(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
) -> ApiResult<Json<Vec<Revision<Note>>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.note_revisions(&a, id)).await?,
    ))
}

/// Vorschläge für Tags, Ordner und Links aus den ähnlichsten Notizen (ADR 0005).
/// Ohne Embeddings leer.
#[utoipa::path(get, path = "/notes/{id}/suggestions", tag = "notes", params(("id" = String, Path)),
    responses((status = 200, body = NoteSuggestions), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn suggestions(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
) -> ApiResult<Json<NoteSuggestions>> {
    Ok(Json(
        blocking(&s, move |svc| svc.note_suggestions(&a, id)).await?,
    ))
}

/// Stellt den Stand einer Revision wieder her (auch gelöschte Notizen). Erzeugt eine neue Version.
#[utoipa::path(post, path = "/notes/{id}/revisions/{rev}/restore", tag = "notes",
    params(("id" = String, Path), ("rev" = i64, Path), VersionQuery),
    responses((status = 200, body = Note), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn restore(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path((id, rev)): Path<(Id, i64)>,
    Query(v): Query<VersionQuery>,
) -> ApiResult<Json<Note>> {
    Ok(Json(
        blocking(&s, move |svc| svc.restore_note(&a, id, rev, v.version)).await?,
    ))
}
