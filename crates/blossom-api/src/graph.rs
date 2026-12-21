use axum::{
    Json,
    extract::{Path, Query, State},
};
use blossom_service::{
    EntityDetail, Graph, GraphQuery, MergeSuggestion, SearchHit, SearchQuery, SearchScope,
    domain::{Entity, Id, NodeKind},
};
use serde::Deserialize;

use crate::{
    AppState,
    auth::WsAuth,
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
    /// Auch abgelaufenes Agent-Wissen zurückgeben (Standard: false)
    #[serde(default)]
    pub include_expired: bool,
}

/// Volltextsuche über Notizen und Agent-Wissen (hybrid mit Embeddings ab M3).
#[utoipa::path(get, path = "/search", tag = "search", params(SearchParams),
    responses((status = 200, body = Vec<SearchHit>), (status = 422, body = ErrorBody)), security(("bearer" = [])))]
pub async fn search(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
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
        include_expired: p.include_expired,
    };
    Ok(Json(blocking(&s, move |svc| svc.search(&a, &q)).await?))
}

/// Entität per ID oder Name, mit Wissen, Notizen und Relationen.
#[utoipa::path(get, path = "/entities/{id}", tag = "search", params(("id" = String, Path, description = "ID oder Name")),
    responses((status = 200, body = EntityDetail), (status = 404, body = ErrorBody)), security(("bearer" = [])))]
pub async fn entity(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<String>,
) -> ApiResult<Json<EntityDetail>> {
    Ok(Json(
        blocking(&s, move |svc| svc.get_entity(&a, &id)).await?,
    ))
}

/// Graph für die 3D-Ansicht: Knoten (Notizen, Wissen, Entitäten, optional Tags) und Kanten.
#[utoipa::path(get, path = "/graph", tag = "graph", params(GraphQuery),
    responses((status = 200, body = Graph), (status = 422, body = ErrorBody)), security(("bearer" = [])))]
pub async fn graph(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Query(q): Query<GraphQuery>,
) -> ApiResult<Json<Graph>> {
    Ok(Json(blocking(&s, move |svc| svc.graph(&a, &q)).await?))
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct NeighborParams {
    /// Schritte, 1 bis 3 (Standard 1)
    pub depth: Option<u8>,
}

/// Nachbarschaft eines Knotens (ohne Tags), höchstens 500 Knoten.
#[utoipa::path(get, path = "/graph/node/{kind}/{id}/neighbors", tag = "graph",
    params(("kind" = NodeKind, Path), ("id" = Id, Path), NeighborParams),
    responses((status = 200, body = Graph), (status = 404, body = ErrorBody)), security(("bearer" = [])))]
pub async fn neighbors(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path((kind, id)): Path<(NodeKind, Id)>,
    Query(p): Query<NeighborParams>,
) -> ApiResult<Json<Graph>> {
    let depth = p.depth.unwrap_or(1);
    Ok(Json(
        blocking(&s, move |svc| svc.neighbors(&a, kind, id, depth)).await?,
    ))
}

/// Mögliche Dubletten unter den Entitäten (nur Vorschläge, kein Auto-Merge).
#[utoipa::path(get, path = "/entities/suggestions", tag = "graph",
    responses((status = 200, body = Vec<MergeSuggestion>)), security(("bearer" = [])))]
pub async fn suggestions(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
) -> ApiResult<Json<Vec<MergeSuggestion>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.entity_suggestions(&a)).await?,
    ))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MergeBody {
    /// Ziel-Entität; die Entität aus dem Pfad wird zum Alias und gelöscht.
    pub into: Id,
}

/// Entität in eine andere zusammenführen.
#[utoipa::path(post, path = "/entities/{id}/merge", tag = "graph", params(("id" = Id, Path)),
    request_body = MergeBody,
    responses((status = 200, body = Entity), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn merge(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
    Json(b): Json<MergeBody>,
) -> ApiResult<Json<Entity>> {
    Ok(Json(
        blocking(&s, move |svc| svc.merge_entity(&a, id, b.into)).await?,
    ))
}
