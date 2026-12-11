use std::sync::Arc;

use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
};
use blossom_service::{ImportJob, ImportOptions, ImportReport, domain::Id};
use serde::Deserialize;
use utoipa::IntoParams;

use crate::{
    AppState,
    auth::Auth,
    blocking,
    error::{ApiResult, ErrorBody},
};

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct VaultParams {
    /// Nur prüfen und zählen, nichts schreiben.
    #[serde(default)]
    pub dry_run: bool,
    /// Zielordner in Blossom (leer = Wurzel).
    #[serde(default)]
    pub folder: String,
}

/// Obsidian-Vault oder Markdown-ZIP (Body = ZIP-Datei, max. 128 MiB).
///
/// Mit `dry_run=true` kommt sofort die Vorschau (200). Sonst startet ein Import-Auftrag
/// (202), dessen Fortschritt über `GET /import/{id}` abrufbar ist. Wiederholbar: bereits
/// importierte, unveränderte Notizen werden übersprungen.
#[utoipa::path(
    post,
    path = "/import/vault",
    tag = "import",
    params(VaultParams),
    responses(
        (status = 200, body = ImportReport, description = "Vorschau (dry_run)"),
        (status = 202, body = ImportJob, description = "Import gestartet"),
        (status = 413, description = "Datei größer als 128 MiB"),
        (status = 422, body = ErrorBody)
    ),
    security(("bearer" = []))
)]
pub async fn vault(
    State(s): State<AppState>,
    Auth(a): Auth,
    Query(q): Query<VaultParams>,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    let opts = ImportOptions { folder: q.folder };
    if q.dry_run {
        let report = blocking(&s, move |svc| svc.preview_vault(&a, &body, &opts)).await?;
        return Ok((StatusCode::OK, Json(to_value(&report))));
    }
    // Fehler (kaputte ZIP, falscher Ordner) sollen sofort kommen, nicht erst im Auftrag.
    let (job, body) = blocking(&s, move |svc| {
        svc.preview_vault(&a, &body, &opts)?;
        let job = svc.create_import_job(&a, blossom_service::SOURCE_VAULT)?;
        Ok((job, (a, body, opts)))
    })
    .await?;
    let svc = Arc::clone(&s);
    let (actor, zip, opts) = body;
    let id = job.id;
    tokio::task::spawn_blocking(move || svc.run_vault_job(&actor, id, &zip, &opts));
    Ok((StatusCode::ACCEPTED, Json(to_value(&job))))
}

fn to_value<T: serde::Serialize>(v: &T) -> serde_json::Value {
    serde_json::to_value(v).unwrap_or_default()
}

#[utoipa::path(get, path = "/import", tag = "import",
    responses((status = 200, body = Vec<ImportJob>)), security(("bearer" = [])))]
pub async fn list(State(s): State<AppState>, Auth(a): Auth) -> ApiResult<Json<Vec<ImportJob>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.list_import_jobs(&a)).await?,
    ))
}

#[utoipa::path(get, path = "/import/{id}", tag = "import", params(("id" = String, Path)),
    responses((status = 200, body = ImportJob), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn get(
    State(s): State<AppState>,
    Auth(a): Auth,
    Path(id): Path<Id>,
) -> ApiResult<Json<ImportJob>> {
    Ok(Json(
        blocking(&s, move |svc| svc.get_import_job(&a, id)).await?,
    ))
}
