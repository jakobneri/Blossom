use axum::{
    Json,
    extract::{Path, Query, State},
};
use blossom_service::{EntityDetail, SearchHit, SearchQuery, SearchScope};
use serde::Deserialize;

use crate::{
    AppState,
    auth::Auth,
    blocking,
    error::{ApiResult, ErrorBody},
};

#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SearchParams {
    /// Suchbegriffe
    pub q: String,
    pub scope: Option<SearchScope>,
    /// Ordner (rekursiv), nur Notizen
    pub path: Option<String>,
    /// Kommagetrennt, alle müssen passen; nur Notizen
    pub tags: Option<String>,
    pub limit: Option<u32>,
}

/// Volltextsuche über Notizen und Agent-Wissen (hybrid mit Embeddings ab M3).
#[utoipa::path(get, path = "/search", tag = "search", params(SearchParams),
    responses((status = 200, body = Vec<SearchHit>), (status = 422, body = ErrorBody)), security(("bearer" = [])))]
pub async fn search(
    State(s): State<AppState>,
    Auth(a): Auth,
    Query(p): Query<SearchParams>,
) -> ApiResult<Json<Vec<SearchHit>>> {
    let q = SearchQuery {
        query: p.q,
        scope: p.scope,
        path: p.path,
        tags: p
            .tags
            .map(|t| t.split(',').map(str::to_owned).collect())
            .unwrap_or_default(),
        limit: p.limit,
    };
    Ok(Json(blocking(&s, move |svc| svc.search(&a, &q)).await?))
}

/// Entität per ID oder Name, mit Wissen, Notizen und Relationen.
#[utoipa::path(get, path = "/entities/{id}", tag = "search", params(("id" = String, Path, description = "ID oder Name")),
    responses((status = 200, body = EntityDetail), (status = 404, body = ErrorBody)), security(("bearer" = [])))]
pub async fn entity(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<String>,
) -> ApiResult<Json<EntityDetail>> {
    Ok(Json(
        blocking(&s, move |svc| svc.get_entity(&a, &id)).await?,
    ))
}
