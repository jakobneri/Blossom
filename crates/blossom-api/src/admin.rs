use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use blossom_service::{AuditEntry, Client, HealthReport, domain::Id};
use serde::Deserialize;
use utoipa::IntoParams;

use crate::{
    AppState,
    auth::Auth,
    blocking,
    error::{ApiResult, ErrorBody},
};

#[utoipa::path(get, path = "/health", tag = "system", responses((status = 200, body = HealthReport)))]
pub async fn health(State(s): State<AppState>) -> ApiResult<Json<HealthReport>> {
    Ok(Json(blocking(&s, |svc| Ok(svc.health())).await?))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AuditQuery {
    /// `seq` des letzten Eintrags der vorigen Seite.
    pub before: Option<i64>,
    pub limit: Option<u32>,
}

#[utoipa::path(get, path = "/audit", tag = "system", params(AuditQuery),
    responses((status = 200, body = Vec<AuditEntry>), (status = 403, body = ErrorBody)), security(("bearer" = [])))]
pub async fn audit(
    State(s): State<AppState>,
    Auth(a): Auth,
    Query(q): Query<AuditQuery>,
) -> ApiResult<Json<Vec<AuditEntry>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.list_audit(&a, q.before, q.limit)).await?,
    ))
}

#[utoipa::path(get, path = "/clients", tag = "system",
    responses((status = 200, body = Vec<Client>), (status = 403, body = ErrorBody)), security(("bearer" = [])))]
pub async fn clients(State(s): State<AppState>, Auth(a): Auth) -> ApiResult<Json<Vec<Client>>> {
    Ok(Json(blocking(&s, move |svc| svc.list_clients(&a)).await?))
}

/// Widerruft alle Tokens des Clients.
#[utoipa::path(delete, path = "/clients/{id}", tag = "system", params(("id" = String, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)), security(("bearer" = [])))]
pub async fn revoke_client(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<StatusCode> {
    blocking(&s, move |svc| svc.revoke_client(&a, id)).await?;
    Ok(StatusCode::NO_CONTENT)
}
