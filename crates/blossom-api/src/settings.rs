//! Nutzer-Einstellungen (ADR 0012): eine TOML-Datei je Besitzer.

use axum::{Json, extract::State};
use blossom_service::{Settings, SettingsPatch, SettingsSchema};

use crate::{
    AppState,
    auth::Auth,
    blocking,
    error::{ApiResult, ErrorBody},
};

/// Einstellungs-Datei (TOML) mit den wirksamen Werten aller Schlüssel.
#[utoipa::path(get, path = "/settings", tag = "settings",
    responses((status = 200, body = Settings)), security(("bearer" = [])))]
pub async fn get(State(s): State<AppState>, Auth(a): Auth) -> ApiResult<Json<Settings>> {
    Ok(Json(blocking(&s, move |svc| svc.get_settings(&a)).await?))
}

/// Katalog aller Schlüssel mit Standardwert, Grenzen und Beschreibung.
#[utoipa::path(get, path = "/settings/schema", tag = "settings",
    responses((status = 200, body = SettingsSchema)), security(("bearer" = [])))]
pub async fn schema(State(s): State<AppState>, Auth(a): Auth) -> ApiResult<Json<SettingsSchema>> {
    Ok(Json(
        blocking(&s, move |svc| svc.settings_schema(&a)).await?,
    ))
}

/// Einstellungen ändern: `set`/`reset` passen die Datei gezielt an (Kommentare bleiben),
/// `toml` ersetzt sie ganz. Ungültige Werte → 422, veraltete `version` → 409.
#[utoipa::path(patch, path = "/settings", tag = "settings", request_body = SettingsPatch,
    responses((status = 200, body = Settings), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn update(
    State(s): State<AppState>,
    Auth(a): Auth,
    Json(p): Json<SettingsPatch>,
) -> ApiResult<Json<Settings>> {
    Ok(Json(
        blocking(&s, move |svc| svc.update_settings(&a, p)).await?,
    ))
}
