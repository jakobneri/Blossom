//! Nutzer-Einstellungen (ADR 0012): eine TOML-Datei je Besitzer.

use axum::{
    Json,
    extract::{Path, Query, State},
};
use blossom_service::{Settings, SettingsHistory, SettingsPatch, SettingsSchema};
use serde::Deserialize;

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

#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SchemaQuery {
    /// `neu`: auch die Schlüssel der neuen Oberfläche (ADR 0026).
    pub include: Option<String>,
}

/// Katalog aller Schlüssel mit Standardwert, Grenzen und Beschreibung.
#[utoipa::path(get, path = "/settings/schema", tag = "settings", params(SchemaQuery),
    responses((status = 200, body = SettingsSchema)), security(("bearer" = [])))]
pub async fn schema(
    State(s): State<AppState>,
    Auth(a): Auth,
    Query(q): Query<SchemaQuery>,
) -> ApiResult<Json<SettingsSchema>> {
    let neu = q.include.as_deref() == Some("neu");
    Ok(Json(
        blocking(&s, move |svc| svc.settings_schema(&a, neu)).await?,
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

#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HistoryQuery {
    /// Nur Einträge mit kleinerer `version` (aus `next_cursor`).
    pub cursor: Option<String>,
    /// Standard 50, höchstens 200.
    pub limit: Option<usize>,
}

/// Verlauf der Einstellungen, neueste zuerst. Nur Nutzer, Agenten bekommen 403.
#[utoipa::path(get, path = "/settings/history", tag = "settings", params(HistoryQuery),
    responses((status = 200, body = SettingsHistory), (status = 403, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn history(
    State(s): State<AppState>,
    Auth(a): Auth,
    Query(q): Query<HistoryQuery>,
) -> ApiResult<Json<SettingsHistory>> {
    let cursor = match q.cursor.as_deref() {
        None => None,
        Some(c) => Some(c.parse::<i64>().map_err(|_| {
            blossom_service::Error::Validation(blossom_service::domain::ValidationError::new(
                "cursor",
                "not a cursor",
            ))
        })?),
    };
    Ok(Json(
        blocking(&s, move |svc| svc.settings_history(&a, cursor, q.limit)).await?,
    ))
}

/// Eine Änderung zurücknehmen. Nur Nutzer. 409 bei Konflikt (`conflicting_keys`).
#[utoipa::path(post, path = "/settings/history/{version}/undo", tag = "settings",
    params(("version" = i64, Path, description = "Version der Änderung")),
    responses((status = 200, body = Settings), (status = 403, body = ErrorBody),
        (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn undo(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(version): Path<i64>,
) -> ApiResult<Json<Settings>> {
    Ok(Json(
        blocking(&s, move |svc| svc.undo_settings(&a, version)).await?,
    ))
}
