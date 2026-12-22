//! Betriebswerte aus der `config.toml` (S1b): feste Whitelist, nur Nutzer mit `admin`.

use axum::{Json, extract::State};
use blossom_service::{ServerConfigItem, ServerConfigPatch};
use serde::Serialize;

use crate::{
    AppState,
    auth::Auth,
    blocking,
    error::{ApiResult, ErrorBody},
};

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ServerConfigList {
    pub items: Vec<ServerConfigItem>,
}

/// Änderbare Betriebswerte mit Standard und Grenzen. Nur Nutzer mit `admin`, nie ein Agent.
#[utoipa::path(get, path = "/server-config", tag = "system",
    responses((status = 200, body = ServerConfigList), (status = 403, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn get(State(s): State<AppState>, Auth(a): Auth) -> ApiResult<Json<ServerConfigList>> {
    let items = blocking(&s, move |svc| svc.server_config(&a)).await?;
    Ok(Json(ServerConfigList { items }))
}

/// Werte setzen oder zurücksetzen. Wirkt sofort. Unbekannte Schlüssel und Werte außerhalb der
/// Grenzen sind 422, eine nicht beschreibbare Datei ist 409 `read_only`.
#[utoipa::path(patch, path = "/server-config", tag = "system", request_body = ServerConfigPatch,
    responses((status = 200, body = ServerConfigList), (status = 403, body = ErrorBody),
        (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn update(
    State(s): State<AppState>,
    Auth(a): Auth,
    Json(p): Json<ServerConfigPatch>,
) -> ApiResult<Json<ServerConfigList>> {
    let items = blocking(&s, move |svc| svc.update_server_config(&a, p)).await?;
    Ok(Json(ServerConfigList { items }))
}
