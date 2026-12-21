use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use blossom_service::{
    KnowledgeQuery, Revision,
    domain::{AddedKnowledge, Id, Knowledge, KnowledgeDetail, KnowledgePatch, NewKnowledge},
};

use crate::{
    AppState,
    auth::WsAuth,
    blocking,
    error::{ApiResult, ErrorBody},
    notes::VersionQuery,
};

#[utoipa::path(get, path = "/knowledge", tag = "knowledge", params(KnowledgeQuery),
    responses((status = 200, body = Vec<KnowledgeDetail>)), security(("bearer" = [])))]
pub async fn list(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Query(q): Query<KnowledgeQuery>,
) -> ApiResult<Json<Vec<KnowledgeDetail>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.list_knowledge(&a, &q)).await?,
    ))
}

/// Legt Agent-Wissen an. Gibt es schon einen fast gleichen Eintrag, kommt dieser mit
/// `duplicate` und Status 200 zurück (Dubletten-Schutz, ADR 0005).
#[utoipa::path(post, path = "/knowledge", tag = "knowledge", request_body = NewKnowledge,
    responses((status = 201, body = AddedKnowledge), (status = 200, body = AddedKnowledge, description = "Fast gleicher Eintrag vorhanden, nichts angelegt"),
        (status = 404, body = ErrorBody), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)), security(("bearer" = [])))]
pub async fn create(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Json(input): Json<NewKnowledge>,
) -> ApiResult<(StatusCode, Json<AddedKnowledge>)> {
    let k = blocking(&s, move |svc| svc.add_knowledge(&a, input)).await?;
    let status = if k.duplicate.is_some() {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((status, Json(k)))
}

#[utoipa::path(get, path = "/knowledge/{id}", tag = "knowledge", params(("id" = String, Path)),
    responses((status = 200, body = KnowledgeDetail), (status = 404, body = ErrorBody)), security(("bearer" = [])))]
pub async fn get(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
) -> ApiResult<Json<KnowledgeDetail>> {
    Ok(Json(
        blocking(&s, move |svc| svc.get_knowledge(&a, id)).await?,
    ))
}

#[utoipa::path(patch, path = "/knowledge/{id}", tag = "knowledge", params(("id" = String, Path)), request_body = KnowledgePatch,
    responses((status = 200, body = Knowledge), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn update(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
    Json(p): Json<KnowledgePatch>,
) -> ApiResult<Json<Knowledge>> {
    Ok(Json(
        blocking(&s, move |svc| svc.update_knowledge(&a, id, p)).await?,
    ))
}

/// Vergessen (Soft-Delete).
#[utoipa::path(delete, path = "/knowledge/{id}", tag = "knowledge", params(("id" = String, Path), VersionQuery),
    responses((status = 200, body = Knowledge), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn delete(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
    Query(v): Query<VersionQuery>,
) -> ApiResult<Json<Knowledge>> {
    Ok(Json(
        blocking(&s, move |svc| svc.forget_knowledge(&a, id, v.version)).await?,
    ))
}

#[utoipa::path(get, path = "/knowledge/{id}/revisions", tag = "knowledge", params(("id" = String, Path)),
    responses((status = 200, body = [Revision<Knowledge>]), (status = 404, body = ErrorBody)), security(("bearer" = [])))]
pub async fn revisions(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
) -> ApiResult<Json<Vec<Revision<Knowledge>>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.knowledge_revisions(&a, id)).await?,
    ))
}

#[utoipa::path(post, path = "/knowledge/{id}/revisions/{rev}/restore", tag = "knowledge",
    params(("id" = String, Path), ("rev" = i64, Path), VersionQuery),
    responses((status = 200, body = Knowledge), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn restore(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path((id, rev)): Path<(Id, i64)>,
    Query(v): Query<VersionQuery>,
) -> ApiResult<Json<Knowledge>> {
    Ok(Json(
        blocking(&s, move |svc| svc.restore_knowledge(&a, id, rev, v.version)).await?,
    ))
}
