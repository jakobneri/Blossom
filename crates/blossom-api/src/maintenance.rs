use axum::{Json, extract::State};
use blossom_service::MaintenanceReport;

use crate::{
    AppState,
    auth::WsAuth,
    blocking,
    error::{ApiResult, ErrorBody},
};

/// Pflegebericht über mögliche Dubletten, Konflikte, kürzlich abgelaufenes Wissen,
/// verwaiste Entitäten und Merge-Vorschläge.
#[utoipa::path(get, path = "/maintenance", tag = "knowledge",
    responses((status = 200, body = MaintenanceReport), (status = 403, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn report(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
) -> ApiResult<Json<MaintenanceReport>> {
    Ok(Json(
        blocking(&s, move |svc| svc.maintenance_report(&a)).await?,
    ))
}
