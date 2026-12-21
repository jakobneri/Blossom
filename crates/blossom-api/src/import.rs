use std::sync::Arc;

use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
};
use blossom_service::{
    Error, ImportJob, ImportOptions, ImportReport, ImportSource,
    domain::{Actor, Id, Scope},
    open_remote_blossom, open_snapshot, open_vault,
};
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};

use crate::{
    AppState,
    auth::WsAuth,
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
    WsAuth(a): WsAuth,
    Query(q): Query<VaultParams>,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    let opts = ImportOptions { folder: q.folder };
    start(s, a, opts, q.dry_run, move |_| open_vault(&body)).await
}

/// Blossom-Backup: rohe SQLite-Snapshot-Datei (Body, max. 128 MiB), nur Admin.
///
/// Notizen und Agent-Wissen behalten ihre ursprünglichen IDs, wo möglich; was in dieser
/// Instanz schon existiert, bleibt unberührt. Antworten wie bei `/import/vault`.
#[utoipa::path(
    post,
    path = "/import/backup",
    tag = "import",
    params(VaultParams),
    responses(
        (status = 200, body = ImportReport, description = "Vorschau (dry_run)"),
        (status = 202, body = ImportJob, description = "Import gestartet"),
        (status = 422, body = ErrorBody, description = "Keine lesbare Blossom-Datenbank")
    ),
    security(("bearer" = []))
)]
pub async fn backup(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Query(q): Query<VaultParams>,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    let opts = ImportOptions { folder: q.folder };
    start(s, a, opts, q.dry_run, move |actor| {
        if !actor.has(Scope::Admin) {
            return Err(Error::Forbidden(Scope::Admin));
        }
        open_snapshot(&body)
    })
    .await
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BlossomBody {
    /// Adresse des anderen Servers, z. B. `https://blossom.example.org`.
    pub url: String,
    /// API-Token des anderen Servers (nur Lesen reicht); wird nicht gespeichert.
    pub token: String,
    /// Zielordner (leer = Wurzel).
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub dry_run: bool,
}

/// Import von einem anderen Blossom-Server: Notizen, Agent-Wissen und deren Entitäten.
/// Antworten wie bei `/import/vault`.
#[utoipa::path(
    post,
    path = "/import/blossom",
    tag = "import",
    request_body = BlossomBody,
    responses(
        (status = 200, body = ImportReport, description = "Vorschau (dry_run)"),
        (status = 202, body = ImportJob, description = "Import gestartet"),
        (status = 422, body = ErrorBody, description = "Server nicht erreichbar oder Token abgelehnt")
    ),
    security(("bearer" = []))
)]
pub async fn blossom(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Json(b): Json<BlossomBody>,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    // Ausgehende Aufrufe an fremde Adressen nur mit Admin-Recht.
    let opts = ImportOptions { folder: b.folder };
    let (url, token) = (b.url, b.token);
    start(s, a, opts, b.dry_run, move |actor| {
        if !actor.has(Scope::Admin) {
            return Err(Error::Forbidden(Scope::Admin));
        }
        open_remote_blossom(&url, &token)
    })
    .await
}

type Opener = Box<dyn FnOnce(&Actor) -> Result<Box<dyn ImportSource>, Error> + Send>;

/// Gemeinsamer Ablauf: Quelle öffnen, Vorschau oder Auftrag starten.
async fn start(
    s: AppState,
    a: Actor,
    opts: ImportOptions,
    dry_run: bool,
    open: impl FnOnce(&Actor) -> Result<Box<dyn ImportSource>, Error> + Send + 'static,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    let open: Opener = Box::new(open);
    if dry_run {
        let report = blocking(&s, move |svc| {
            let source = open(&a)?;
            svc.preview_import(&a, source.as_ref(), &opts)
        })
        .await?;
        return Ok((StatusCode::OK, Json(to_value(&report))));
    }
    // Fehler (kaputte ZIP, falscher Token, falscher Ordner) sollen sofort kommen,
    // nicht erst im Auftrag.
    let (job, source, a, opts) = blocking(&s, move |svc| {
        let source = open(&a)?;
        svc.preview_import(&a, source.as_ref(), &opts)?;
        let job = svc.create_import_job(&a, &source.kind())?;
        Ok((job, source, a, opts))
    })
    .await?;
    let svc = Arc::clone(&s);
    let id = job.id;
    tokio::task::spawn_blocking(move || svc.run_import_job(&a, id, source.as_ref(), &opts));
    Ok((StatusCode::ACCEPTED, Json(to_value(&job))))
}

fn to_value<T: serde::Serialize>(v: &T) -> serde_json::Value {
    serde_json::to_value(v).unwrap_or_default()
}

#[utoipa::path(get, path = "/import", tag = "import",
    responses((status = 200, body = Vec<ImportJob>)), security(("bearer" = [])))]
pub async fn list(State(s): State<AppState>, WsAuth(a): WsAuth) -> ApiResult<Json<Vec<ImportJob>>> {
    Ok(Json(
        blocking(&s, move |svc| svc.list_import_jobs(&a)).await?,
    ))
}

#[utoipa::path(get, path = "/import/{id}", tag = "import", params(("id" = String, Path)),
    responses((status = 200, body = ImportJob), (status = 404, body = ErrorBody)),
    security(("bearer" = [])))]
pub async fn get(
    State(s): State<AppState>,
    WsAuth(a): WsAuth,
    Path(id): Path<Id>,
) -> ApiResult<Json<ImportJob>> {
    Ok(Json(
        blocking(&s, move |svc| svc.get_import_job(&a, id)).await?,
    ))
}
