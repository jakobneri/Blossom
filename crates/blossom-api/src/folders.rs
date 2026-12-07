use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};
use blossom_service::{FolderEntry, FolderListing, domain::FolderPath};
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};

use crate::{
    AppState,
    auth::Auth,
    blocking,
    error::{ApiResult, ErrorBody},
};

#[derive(Debug, Deserialize, IntoParams, ToSchema)]
#[into_params(parameter_in = Query)]
pub struct FolderQuery {
    /// Ordnerpfad, leer für die Wurzel.
    #[serde(default)]
    pub path: String,
}

/// Ganzer Ordnerbaum als flache, sortierte Liste.
#[utoipa::path(get, path = "/folders", tag = "folders",
    responses((status = 200, body = Vec<FolderEntry>)), security(("bearer" = [])))]
pub async fn tree(State(s): State<AppState>, Auth(a): Auth) -> ApiResult<Json<Vec<FolderEntry>>> {
    Ok(Json(blocking(&s, move |svc| svc.folder_tree(&a)).await?))
}

/// Inhalt eines Ordners: direkte Unterordner und Notizen.
#[utoipa::path(get, path = "/folders/list", tag = "folders", params(FolderQuery),
    responses((status = 200, body = FolderListing), (status = 422, body = ErrorBody)), security(("bearer" = [])))]
pub async fn list(
    State(s): State<AppState>,
    Auth(a): Auth,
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
    Auth(a): Auth,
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
    Auth(a): Auth,
    Query(q): Query<FolderQuery>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.delete_folder(&a, &q.path)).await?;
    Ok(StatusCode::NO_CONTENT)
}
