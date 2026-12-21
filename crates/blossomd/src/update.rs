//! Update-Prüfung und -Auslösung im Browser (Einstellungen → Update, ADR 0024).
//!
//! Prüfen: fragt die GitHub-Releases `server-v<Version>` ab, nur auf Anfrage und höchstens alle
//! sechs Stunden (kein Hintergrund-Job). Auslösen: ein Container kann sich nicht selbst ersetzen,
//! deshalb ruft der Server optional einen Updater-Sidecar (Watchtower mit HTTP-API, siehe
//! `docker-compose.yml`, Profil `updater`) auf. Ohne Sidecar zeigt die Webapp den passenden Befehl.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use blossom_service::Service;
use serde::{Deserialize, Serialize};

use crate::{
    backup::BackupCtx,
    guard::err,
    schedule::{ScheduleStore, next_run_after},
};

const TTL_MS: i64 = 6 * 60 * 60 * 1000;
const MIN_REFRESH_MS: i64 = 60 * 1000;
const TAG_PREFIX: &str = "server-v";
const MAX_NOTES: usize = 4000;
const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Latest {
    pub version: String,
    pub url: String,
    pub notes: String,
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct Cached {
    checked_at: i64,
    latest: Option<Latest>,
    error: Option<String>,
}

/// Ergebnis des letzten automatischen Updates (Zeitplan), für die Anzeige.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoRun {
    pub at: i64,
    pub message: String,
}

pub struct UpdateCtx {
    service: Arc<Service>,
    check: bool,
    repo: String,
    /// Updater-Sidecar: Basis-URL und Token (aus der Umgebung, nie aus der Datenbank).
    updater: Option<(String, String)>,
    /// Anforderungsdatei für die systemd-Unit `blossom-update.path` (nativer Betrieb).
    trigger: Option<PathBuf>,
    cache: Mutex<Cached>,
    schedule: Arc<ScheduleStore>,
    backup: Arc<BackupCtx>,
    auto_file: PathBuf,
    auto: Mutex<Option<AutoRun>>,
}

impl std::fmt::Debug for UpdateCtx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpdateCtx")
            .field("repo", &self.repo)
            .finish_non_exhaustive()
    }
}

impl UpdateCtx {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        service: Arc<Service>,
        data_dir: &Path,
        check: bool,
        repo: String,
        updater_url: Option<String>,
        updater_token: Option<String>,
        trigger: Option<PathBuf>,
        schedule: Arc<ScheduleStore>,
        backup: Arc<BackupCtx>,
    ) -> Arc<Self> {
        let auto_file = data_dir.join("update-auto.json");
        let auto = std::fs::read_to_string(&auto_file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok());
        let updater = match (updater_url, updater_token) {
            (Some(u), Some(t))
                if (u.starts_with("http://") || u.starts_with("https://")) && !t.is_empty() =>
            {
                Some((u.trim_end_matches('/').to_owned(), t))
            }
            _ => None,
        };
        Arc::new(Self {
            service,
            check,
            repo,
            updater,
            trigger,
            cache: Mutex::new(Cached::default()),
            schedule,
            backup,
            auto_file,
            auto: Mutex::new(auto),
        })
    }

    /// `updater`: Sidecar-Container, `trigger`: systemd-Unit, `manual`: nur Befehl anzeigen.
    fn mode(&self) -> &'static str {
        if self.updater.is_some() {
            "updater"
        } else if self.trigger.is_some() {
            "trigger"
        } else {
            "manual"
        }
    }

    fn auto_last(&self) -> Option<AutoRun> {
        self.auto.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn save_auto(&self, message: String) {
        let run = AutoRun {
            at: blossom_service::domain::now(),
            message,
        };
        if let Ok(text) = serde_json::to_string(&run) {
            let _ = std::fs::write(&self.auto_file, text);
        }
        *self.auto.lock().unwrap_or_else(|e| e.into_inner()) = Some(run);
    }

    /// Stößt das Update auf `version` an: Sidecar (HTTP) oder Anforderungsdatei. Kehrt sofort
    /// zurück; der Ersatz des Servers passiert außerhalb dieses Prozesses.
    fn apply_now(&self, version: &str) -> Result<(), String> {
        if let Some((url, token)) = self.updater.clone() {
            // Im Hintergrund: Der Updater ersetzt diesen Container, die Verbindung bricht meist ab.
            tokio::task::spawn_blocking(move || {
                let agent = blossom_auth::http_agent(Duration::from_secs(600));
                match agent
                    .post(&format!("{url}/v1/update"))
                    .header("Authorization", &format!("Bearer {token}"))
                    .send_empty()
                {
                    Ok(r) => tracing::info!(status = %r.status(), "updater called"),
                    Err(e) => tracing::info!(error = %e, "updater call ended"),
                }
            });
            return Ok(());
        }
        if let Some(path) = &self.trigger {
            // Nur ein gültiger Tag landet in der Datei; die Unit prüft ihn noch einmal.
            parse_version(version).ok_or("invalid version")?;
            std::fs::write(path, format!("{TAG_PREFIX}{version}\n")).map_err(|e| e.to_string())?;
            tracing::info!(%version, "update requested via trigger file");
            return Ok(());
        }
        Err("no updater configured".into())
    }

    fn cached(&self) -> Cached {
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Holt die Releases, wenn der Cache fehlt/abgelaufen ist (oder `force` und nicht zu oft).
    async fn refresh(&self, force: bool) -> Cached {
        let now = blossom_service::domain::now();
        let cur = self.cached();
        let age = now - cur.checked_at;
        let fresh = cur.checked_at > 0 && age < TTL_MS && cur.error.is_none();
        if !self.check || (fresh && !force) || (force && age < MIN_REFRESH_MS) {
            return cur;
        }
        let repo = self.repo.clone();
        let res = tokio::task::spawn_blocking(move || fetch_latest(&repo))
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r);
        let next = match res {
            Ok(latest) => Cached {
                checked_at: now,
                latest,
                error: None,
            },
            Err(e) => {
                tracing::warn!(error = %e, "update check failed");
                Cached {
                    checked_at: now,
                    latest: cur.latest,
                    error: Some(e),
                }
            }
        };
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = next.clone();
        next
    }
}

/// Neuestes stabiles Server-Release (`server-v<x.y.z>`) aus der GitHub-Antwort.
fn pick_latest(releases: &serde_json::Value) -> Option<Latest> {
    #[derive(Deserialize)]
    struct Rel {
        tag_name: String,
        html_url: String,
        #[serde(default)]
        body: Option<String>,
        #[serde(default)]
        draft: bool,
        #[serde(default)]
        prerelease: bool,
        #[serde(default)]
        published_at: Option<String>,
    }
    let list: Vec<Rel> = serde_json::from_value(releases.clone()).ok()?;
    list.into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| {
            let v = r.tag_name.strip_prefix(TAG_PREFIX)?;
            let key = parse_version(v)?;
            Some((key, v.to_owned(), r))
        })
        .max_by_key(|(k, _, _)| *k)
        .map(|(_, version, r)| Latest {
            version,
            url: r.html_url,
            notes: r.body.unwrap_or_default().chars().take(MAX_NOTES).collect(),
            published_at: r.published_at,
        })
}

/// `x.y.z` (ohne Zusätze) als Vergleichsschlüssel; alles andere zählt nicht als Release.
fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let mut it = v.split('.');
    let key = (
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
    );
    it.next().is_none().then_some(key)
}

fn fetch_latest(repo: &str) -> Result<Option<Latest>, String> {
    if repo.split('/').count() != 2
        || !repo
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))
    {
        return Err("invalid update.repo".into());
    }
    let agent = blossom_auth::http_agent(Duration::from_secs(10));
    let mut res = agent
        .get(&format!(
            "https://api.github.com/repos/{repo}/releases?per_page=30"
        ))
        .header("User-Agent", &format!("blossomd/{CURRENT}"))
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        return Err(format!("GitHub antwortete mit {}", res.status()));
    }
    let json: serde_json::Value = res
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_json()
        .map_err(|e| e.to_string())?;
    Ok(pick_latest(&json))
}

pub fn router(ctx: Arc<UpdateCtx>) -> Router {
    Router::new()
        .route("/api/v1/update", get(status))
        .route("/api/v1/update/apply", post(apply))
        .with_state(ctx)
}

async fn authorize(ctx: &UpdateCtx, headers: &HeaderMap, write: bool) -> Result<(), Response> {
    crate::guard::authorize(&ctx.service, headers, write).await
}

#[derive(Serialize)]
struct Status {
    current: &'static str,
    check_enabled: bool,
    latest: Option<Latest>,
    update_available: bool,
    checked_at: Option<i64>,
    error: Option<String>,
    /// `updater`/`trigger`: Button löst das Update aus; `manual`: nur Befehl anzeigen.
    mode: &'static str,
    /// Letzter automatischer Lauf nach Zeitplan.
    auto_last: Option<AutoRun>,
    /// Läuft in einem Container (Befehl `docker compose …` statt `update.sh`).
    docker: bool,
}

fn status_of(ctx: &UpdateCtx, c: Cached) -> Status {
    let update_available = c.latest.as_ref().is_some_and(|l| {
        matches!((parse_version(&l.version), parse_version(CURRENT)), (Some(a), Some(b)) if a > b)
    });
    Status {
        current: CURRENT,
        check_enabled: ctx.check,
        latest: c.latest,
        update_available,
        checked_at: (c.checked_at > 0).then_some(c.checked_at),
        error: c.error,
        mode: ctx.mode(),
        auto_last: ctx.auto_last(),
        docker: std::path::Path::new("/.dockerenv").exists(),
    }
}

#[derive(Deserialize)]
struct StatusQuery {
    #[serde(default)]
    refresh: bool,
}

async fn status(
    State(ctx): State<Arc<UpdateCtx>>,
    headers: HeaderMap,
    Query(q): Query<StatusQuery>,
) -> Response {
    if let Err(r) = authorize(&ctx, &headers, false).await {
        return r;
    }
    let c = ctx.refresh(q.refresh).await;
    (
        [(header::CACHE_CONTROL, "no-store")],
        Json(status_of(&ctx, c)),
    )
        .into_response()
}

/// Stößt das Update an. Die Webapp wartet danach auf `/health` mit der neuen Version.
async fn apply(State(ctx): State<Arc<UpdateCtx>>, headers: HeaderMap) -> Response {
    if let Err(r) = authorize(&ctx, &headers, true).await {
        return r;
    }
    if ctx.mode() == "manual" {
        return err(
            StatusCode::CONFLICT,
            "no_updater",
            "Kein Updater eingerichtet. Update per Befehl, siehe Einstellungen → Update.",
        );
    }
    let latest = ctx.refresh(false).await.latest;
    let Some(latest) = latest else {
        return err(
            StatusCode::CONFLICT,
            "no_release",
            "Keine Version gefunden. Bitte zuerst prüfen.",
        );
    };
    if let Err(e) = ctx.apply_now(&latest.version) {
        tracing::warn!(error = %e, "update request failed");
        return err(
            StatusCode::CONFLICT,
            "not_writable",
            "Update konnte nicht angefordert werden.",
        );
    }
    (
        StatusCode::ACCEPTED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(serde_json::json!({ "started": true })),
    )
        .into_response()
}

/// Auto-Update nach Zeitplan: schläft bis zur Fälligkeit, ohne Polling. Vorher läuft ein Backup,
/// wenn eines eingerichtet ist; scheitert es, wird nicht aktualisiert.
pub fn spawn_scheduler(ctx: Arc<UpdateCtx>) {
    tokio::spawn(async move {
        let mut changed = ctx.schedule.subscribe();
        loop {
            let sched = ctx.schedule.get();
            if !sched.update.enabled || !ctx.check || ctx.mode() == "manual" {
                let _ = changed.changed().await;
                continue;
            }
            // Zählt ab Speichern des Zeitplans bzw. dem letzten Lauf, nie rückwirkend.
            let last = ctx.auto_last().map_or(0, |a| a.at).max(sched.saved_at);
            let now = blossom_service::domain::now();
            let due = next_run_after(&sched, &sched.update, last.max(1));
            let wait = (due - now).max(0) as u64;
            tokio::select! {
                () = tokio::time::sleep(Duration::from_millis(wait)) => run_auto(&ctx).await,
                _ = changed.changed() => {}
            }
        }
    });
}

async fn run_auto(ctx: &Arc<UpdateCtx>) {
    let c = ctx.refresh(true).await;
    let newer = status_of(ctx, c.clone());
    if !newer.update_available {
        let msg = match c.error {
            Some(e) => format!("Prüfung fehlgeschlagen: {e}"),
            None => format!("Kein Update nötig (Version {CURRENT})."),
        };
        ctx.save_auto(msg);
        return;
    }
    let Some(latest) = c.latest else { return };
    if ctx.backup.ready() {
        match ctx.backup.run_backup().await {
            Some(run) if !run.ok => {
                ctx.save_auto(format!(
                    "Auto-Update {} übersprungen: Backup vorher fehlgeschlagen.",
                    latest.version
                ));
                return;
            }
            _ => {}
        }
    }
    match ctx.apply_now(&latest.version) {
        Ok(()) => ctx.save_auto(format!("Update auf {} angefordert.", latest.version)),
        Err(e) => ctx.save_auto(format!("Update auf {} fehlgeschlagen: {e}", latest.version)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn picks_highest_stable_server_release() {
        let rels = json!([
            {"tag_name": "android-v9.9.9", "html_url": "a", "body": "x"},
            {"tag_name": "server-v0.2.0", "html_url": "u020", "body": "old"},
            {"tag_name": "server-v0.10.0", "html_url": "u0100", "body": "new", "published_at": "2026-12-14T00:00:00Z"},
            {"tag_name": "server-v0.11.0-rc1", "html_url": "rc", "prerelease": true},
            {"tag_name": "server-v1.0.0", "html_url": "draft", "draft": true},
        ]);
        let l = pick_latest(&rels).unwrap();
        assert_eq!(l.version, "0.10.0");
        assert_eq!(l.url, "u0100");
    }

    #[test]
    fn no_server_release_is_none() {
        assert!(pick_latest(&json!([{"tag_name": "android-v1.0.0", "html_url": "a"}])).is_none());
        assert!(pick_latest(&json!({"message": "rate limited"})).is_none());
    }

    #[test]
    fn version_parsing() {
        assert_eq!(parse_version("0.2.0"), Some((0, 2, 0)));
        assert!(parse_version("0.2").is_none());
        assert!(parse_version("0.2.0-rc1").is_none());
        assert!(parse_version("1.2.3.4").is_none());
        assert!(parse_version("0.10.0") > parse_version("0.9.9"));
    }
}
