use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
};
use blossom_service::{
    CodeGraphView, CodeGraphViewQuery, ImportCodeGraph,
    domain::{CodeGraph, Id},
};
use serde::Deserialize;
use utoipa::IntoParams;

use crate::{
    AppState,
    auth::Auth,
    blocking,
    error::{ApiResult, ErrorBody},
    notes::VersionQuery,
};

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ImportCodeGraphParams {
    /// Eindeutiger Name des Code-Graphen (z. B. Repo-Name).
    pub name: String,
    pub repo_url: Option<String>,
    /// Optionale Projekt-Entität (wird aufgelöst oder angelegt und per `about` verknüpft).
    pub project: Option<String>,
    pub built_at_commit: Option<String>,
}

/// Importiert oder ersetzt einen Code-Graph im Graphify-Format (`graph.json`, max. 16 MiB).
#[utoipa::path(
    post,
    path = "/code-graphs",
    tag = "code-graphs",
    params(ImportCodeGraphParams),
    request_body(content = String, content_type = "application/json", description = "Graphify graph.json"),
    responses(
        (status = 201, body = CodeGraph),
        (status = 200, body = CodeGraph, description = "Vorhandener Code-Graph gleichen Namens ersetzt"),
        (status = 413, description = "Body größer als 16 MiB"),
        (status = 422, body = ErrorBody)
    ),
    security(("bearer" = []))
)]
pub async fn import(
    State(s): State<AppState>,
    Auth(a): Auth,
    Query(q): Query<ImportCodeGraphParams>,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<CodeGraph>)> {
    let graph = blocking(&s, move |svc| {
        svc.import_code_graph(
            &a,
            ImportCodeGraph {
                name: &q.name,
                repo_url: q.repo_url.as_deref(),
                project: q.project.as_deref(),
                built_at_commit: q.built_at_commit.as_deref(),
                json: &body,
            },
        )
    })
    .await?;
    let status = if graph.version == 1 {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(graph)))
}

#[utoipa::path(
    get,
    path = "/code-graphs",
    tag = "code-graphs",
    responses((status = 200, body = Vec<CodeGraph>), (status = 401, body = ErrorBody)),
    security(("bearer" = []))
)]
pub async fn list(State(s): State<AppState>, Auth(a): Auth) -> ApiResult<Json<Vec<CodeGraph>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.list_code_graphs(&a)).await?,
    ))
}

#[utoipa::path(
    get,
    path = "/code-graphs/{id}",
    tag = "code-graphs",
    params(("id" = String, Path)),
    responses((status = 200, body = CodeGraph), (status = 404, body = ErrorBody)),
    security(("bearer" = []))
)]
pub async fn get(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<Json<CodeGraph>> {
    Ok(Json(
        blocking(&s, move |svc| svc.get_code_graph(&a, id)).await?,
    ))
}

/// Soft-Delete; entfernt auch verknüpfte Kanten im Hauptgraph.
#[utoipa::path(
    delete,
    path = "/code-graphs/{id}",
    tag = "code-graphs",
    params(("id" = String, Path), VersionQuery),
    responses((status = 200, body = CodeGraph), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = []))
)]
pub async fn delete(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
    Query(v): Query<VersionQuery>,
) -> ApiResult<Json<CodeGraph>> {
    Ok(Json(
        blocking(&s, move |svc| svc.delete_code_graph(&a, id, v.version)).await?,
    ))
}

/// Knoten, Kanten und Community-Cluster eines Code-Graphen für `/code/{id}` (max. 5000 Knoten).
#[utoipa::path(
    get,
    path = "/code-graphs/{id}/graph",
    tag = "code-graphs",
    params(("id" = String, Path), CodeGraphViewQuery),
    responses((status = 200, body = CodeGraphView), (status = 404, body = ErrorBody)),
    security(("bearer" = []))
)]
pub async fn graph(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
    Query(q): Query<CodeGraphViewQuery>,
) -> ApiResult<Json<CodeGraphView>> {
    Ok(Json(
        blocking(&s, move |svc| svc.code_graph_view(&a, id, q.limit)).await?,
    ))
}
