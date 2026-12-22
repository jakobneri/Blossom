//! Rechte je Agent, Standard für neue Agenten und Sperre von Einträgen (S1b).

use axum::{
    Json,
    extract::{Path, State},
};
use blossom_service::{ClientRights, DefaultRights, LockRef, LockState, RightsUpdate, domain::Id};
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    auth::Auth,
    blocking,
    error::{ApiResult, ErrorBody},
};

/// Rechte eines Clients. Nur Nutzer, Agenten bekommen 403.
#[utoipa::path(get, path = "/clients/{id}/rights", tag = "clients",
    params(("id" = String, Path, description = "Client-ID")),
    responses((status = 200, body = ClientRights), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn get(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<Json<ClientRights>> {
    Ok(Json(
        blocking(&s, move |svc| svc.client_rights(&a, id)).await?,
    ))
}

/// Ersetzt alle Rechte eines Clients. Fehlende Schlüssel gelten als Standard.
#[utoipa::path(put, path = "/clients/{id}/rights", tag = "clients",
    params(("id" = String, Path, description = "Client-ID")), request_body = RightsUpdate,
    responses((status = 200, body = ClientRights), (status = 403, body = ErrorBody),
        (status = 404, body = ErrorBody), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn put(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
    Json(u): Json<RightsUpdate>,
) -> ApiResult<Json<ClientRights>> {
    Ok(Json(
        blocking(&s, move |svc| svc.set_client_rights(&a, id, u)).await?,
    ))
}

/// Die eigenen Rechte des Clients, schreibgeschützt.
#[utoipa::path(get, path = "/clients/me/rights", tag = "clients",
    responses((status = 200, body = ClientRights)), security(("bearer" = [])))]
pub async fn me(State(s): State<AppState>, Auth(a): Auth) -> ApiResult<Json<ClientRights>> {
    Ok(Json(blocking(&s, move |svc| svc.my_rights(&a)).await?))
}

/// Vorlage für neue Agenten. Nur Nutzer.
#[utoipa::path(get, path = "/clients/default/rights", tag = "clients",
    responses((status = 200, body = DefaultRights), (status = 403, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn default_get(
    State(s): State<AppState>,
    Auth(a): Auth,
) -> ApiResult<Json<DefaultRights>> {
    Ok(Json(blocking(&s, move |svc| svc.default_rights(&a)).await?))
}

#[utoipa::path(put, path = "/clients/default/rights", tag = "clients", request_body = RightsUpdate,
    responses((status = 200, body = DefaultRights), (status = 403, body = ErrorBody),
        (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn default_put(
    State(s): State<AppState>,
    Auth(a): Auth,
    Json(u): Json<RightsUpdate>,
) -> ApiResult<Json<DefaultRights>> {
    Ok(Json(
        blocking(&s, move |svc| svc.set_default_rights(&a, u)).await?,
    ))
}

#[derive(Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct LockBody {
    pub version: Option<i64>,
}

fn entry(kind: &str, id: Id, body: LockBody) -> ApiResult<LockRef> {
    let kind = match kind {
        "note" => blossom_service::EntryKind::Note,
        "knowledge" => blossom_service::EntryKind::Knowledge,
        _ => return Err(blossom_service::Error::NotFound.into()),
    };
    Ok(LockRef {
        kind,
        id,
        version: body.version,
    })
}

/// Eintrag sperren. Nur Nutzer; zählt `version` hoch.
#[utoipa::path(post, path = "/entries/{kind}/{id}/lock", tag = "entries",
    params(("kind" = String, Path, description = "`note` oder `knowledge`"), ("id" = String, Path, description = "Eintrags-ID")),
    request_body(content = LockBody, description = "optional"),
    responses((status = 200, body = LockState), (status = 403, body = ErrorBody),
        (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn lock(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path((kind, id)): Path<(String, Id)>,
    body: Option<Json<LockBody>>,
) -> ApiResult<Json<LockState>> {
    let r = entry(&kind, id, body.map(|b| b.0).unwrap_or_default())?;
    Ok(Json(blocking(&s, move |svc| svc.lock_entry(&a, r)).await?))
}

/// Sperre aufheben. Nur Nutzer.
#[utoipa::path(post, path = "/entries/{kind}/{id}/unlock", tag = "entries",
    params(("kind" = String, Path, description = "`note` oder `knowledge`"), ("id" = String, Path, description = "Eintrags-ID")),
    request_body(content = LockBody, description = "optional"),
    responses((status = 200, body = LockState), (status = 403, body = ErrorBody),
        (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn unlock(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path((kind, id)): Path<(String, Id)>,
    body: Option<Json<LockBody>>,
) -> ApiResult<Json<LockState>> {
    let r = entry(&kind, id, body.map(|b| b.0).unwrap_or_default())?;
    Ok(Json(
        blocking(&s, move |svc| svc.unlock_entry(&a, r)).await?,
    ))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct LockMany {
    /// Höchstens 200, alle oder keiner.
    pub items: Vec<LockRef>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct Changed {
    pub changed: usize,
}

/// Mehrere Einträge sperren. Nur Nutzer.
#[utoipa::path(post, path = "/entries/lock", tag = "entries", request_body = LockMany,
    responses((status = 200, body = Changed), (status = 403, body = ErrorBody),
        (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn lock_many(
    State(s): State<AppState>,
    Auth(a): Auth,
    Json(b): Json<LockMany>,
) -> ApiResult<Json<Changed>> {
    let changed = blocking(&s, move |svc| svc.lock_entries(&a, b.items, true)).await?;
    Ok(Json(Changed { changed }))
}

#[utoipa::path(post, path = "/entries/unlock", tag = "entries", request_body = LockMany,
    responses((status = 200, body = Changed), (status = 403, body = ErrorBody),
        (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn unlock_many(
    State(s): State<AppState>,
    Auth(a): Auth,
    Json(b): Json<LockMany>,
) -> ApiResult<Json<Changed>> {
    let changed = blocking(&s, move |svc| svc.lock_entries(&a, b.items, false)).await?;
    Ok(Json(Changed { changed }))
}
