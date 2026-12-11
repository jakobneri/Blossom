//! Browser-Einrichtung des verschlüsselten Backups (Google Drive, Einstellungen → Backup).
//!
//! Alles liegt im Datenverzeichnis (`<data_dir>/backup/`), nicht unter `/etc`: Unter systemd ist
//! `/etc/blossom` schreibgeschützt. Das Backup selbst übernimmt `deploy/backup/blossom-backup.sh`
//! (eingebettet): konsistenter Snapshot, restic (clientseitig verschlüsselt) über rclone nach Drive.
//! Dieses Modul speichert nur Drive-Zugang und Passwort, startet den Lauf und merkt sich das Ergebnis.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use blossom_service::{Error, SESSION_COOKIE, Service, domain::Scope};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

const SCRIPT: &str = include_str!("../../../deploy/backup/blossom-backup.sh");
const REPOSITORY: &str = "rclone:gdrive:blossom-backup";
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const RETRY_MS: i64 = 6 * 60 * 60 * 1000;
const MIN_PASSWORD: usize = 12;

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct LastRun {
    /// Letzter Versuch (ms seit Epoche).
    at: i64,
    ok: bool,
    message: String,
    /// Letzter erfolgreicher Lauf.
    last_ok_at: Option<i64>,
    /// Drive-Zugang abgelaufen oder widerrufen: neu verbinden.
    #[serde(default)]
    reconnect: bool,
}

pub struct BackupCtx {
    service: Arc<Service>,
    dir: PathBuf,
    config_path: Option<PathBuf>,
    snapshot_dir: PathBuf,
    client_id: String,
    client_secret: String,
    oidc: Option<Arc<blossom_auth::GoogleOidc>>,
    last: Mutex<LastRun>,
    running: AtomicBool,
    wake: Notify,
}

impl std::fmt::Debug for BackupCtx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BackupCtx")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

impl BackupCtx {
    pub fn new(
        service: Arc<Service>,
        data_dir: &Path,
        snapshot_dir: Option<PathBuf>,
        config_path: Option<PathBuf>,
        client_id: String,
        client_secret: String,
    ) -> Arc<Self> {
        let dir = data_dir.join("backup");
        let last = std::fs::read_to_string(dir.join("status.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let oidc = (!client_id.is_empty()).then(|| {
            Arc::new(blossom_auth::GoogleOidc::new(
                client_id.clone(),
                client_secret.clone(),
                String::new(),
            ))
        });
        Arc::new(Self {
            oidc,
            service,
            snapshot_dir: snapshot_dir.unwrap_or_else(|| data_dir.join("snapshots")),
            dir,
            config_path,
            client_id,
            client_secret,
            last: Mutex::new(last),
            running: AtomicBool::new(false),
            wake: Notify::new(),
        })
    }

    fn rclone_conf(&self) -> PathBuf {
        self.dir.join("rclone.conf")
    }
    fn password_file(&self) -> PathBuf {
        self.dir.join("restic-password")
    }
    fn account_file(&self) -> PathBuf {
        self.dir.join("drive-account")
    }
    fn refresh_file(&self) -> PathBuf {
        self.dir.join("drive-refresh-token")
    }
    /// Verbunden heißt: Refresh-Token liegt vor (rclone.conf wird bei jedem Lauf neu erzeugt).
    fn drive_connected(&self) -> bool {
        self.refresh_file().is_file()
    }
    fn password_set(&self) -> bool {
        self.password_file().is_file()
    }
    fn ready(&self) -> bool {
        self.drive_connected() && self.password_set() && have("restic") && have("rclone")
    }
    fn last(&self) -> LastRun {
        self.last.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn ensure_dir(&self) -> std::io::Result<()> {
        let mut b = std::fs::DirBuilder::new();
        b.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
        b.create(&self.dir)
    }

    fn save_last(&self, run: LastRun) {
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = run.clone();
        if let Ok(text) = serde_json::to_string(&run)
            && self.ensure_dir().is_ok()
        {
            let _ = write_private(&self.dir.join("status.json"), &text);
        }
    }

    /// Speichert den Drive-Zugang als rclone-Konfiguration (Client wie beim Login).
    fn connect_drive(&self, refresh_token: &str, account: &str) -> Result<(), String> {
        if refresh_token.is_empty()
            || !refresh_token
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_./~+=".contains(c))
        {
            return Err("unexpected refresh token".into());
        }
        self.ensure_dir().map_err(|e| e.to_string())?;
        write_private(&self.refresh_file(), refresh_token).map_err(|e| e.to_string())?;
        write_private(&self.account_file(), account).map_err(|e| e.to_string())?;
        self.wake.notify_one();
        Ok(())
    }

    /// Führt das Backup-Skript aus. `None`, wenn schon eines läuft.
    async fn run_backup(&self) -> Option<LastRun> {
        if self.running.swap(true, Ordering::SeqCst) {
            return None;
        }
        let result = self.run_inner().await;
        self.running.store(false, Ordering::SeqCst);
        let prev_ok = self.last().last_ok_at;
        let at = blossom_service::domain::now();
        let run = match result {
            Ok(msg) => LastRun {
                at,
                ok: true,
                message: msg,
                last_ok_at: Some(at),
                reconnect: false,
            },
            Err(msg) => LastRun {
                at,
                ok: false,
                reconnect: msg == RECONNECT,
                message: msg,
                last_ok_at: prev_ok,
            },
        };
        self.save_last(run.clone());
        Some(run)
    }

    /// Erneuert das Access-Token selbst und schreibt die rclone-Konfiguration frisch.
    /// rclone behält so jederzeit einen gültigen Token und muss nicht selbst refreshen.
    async fn write_rclone_conf(&self) -> Result<(), String> {
        let refresh = std::fs::read_to_string(self.refresh_file())
            .map_err(|_| RECONNECT.to_owned())?
            .trim()
            .to_owned();
        let oidc = self
            .oidc
            .clone()
            .ok_or_else(|| "Google-Zugangsdaten fehlen.".to_owned())?;
        let r = refresh.clone();
        let (access, secs) = tokio::task::spawn_blocking(move || oidc.refresh_access_token(&r))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| match e {
                blossom_auth::GoogleError::Revoked => RECONNECT.to_owned(),
                e => format!("Google-Token konnte nicht erneuert werden: {e}"),
            })?;
        let expiry = rfc3339(blossom_service::domain::now() / 1000 + secs - 120);
        let conf = rclone_conf(
            &self.client_id,
            &self.client_secret,
            &refresh,
            &access,
            &expiry,
        );
        write_private(&self.rclone_conf(), &conf).map_err(|e| e.to_string())
    }

    async fn run_inner(&self) -> Result<String, String> {
        self.ensure_dir().map_err(|e| e.to_string())?;
        self.write_rclone_conf().await?;
        let script = self.dir.join("run.sh");
        write_private(&script, SCRIPT).map_err(|e| e.to_string())?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut cmd = tokio::process::Command::new("bash");
        cmd.arg(&script)
            .env("RESTIC_REPOSITORY", REPOSITORY)
            .env("RESTIC_PASSWORD_FILE", self.password_file())
            .env("RCLONE_CONFIG", self.rclone_conf())
            .env("RESTIC_CACHE_DIR", self.dir.join("cache"))
            .env("XDG_CACHE_HOME", self.dir.join("cache"))
            .env("BLOSSOM_BIN", exe)
            .env("BLOSSOM_SNAPSHOT_DIR", &self.snapshot_dir)
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true);
        if let Some(c) = &self.config_path {
            cmd.env("BLOSSOM_CONFIG", c);
        }
        let out = tokio::time::timeout(Duration::from_secs(3600), cmd.output())
            .await
            .map_err(|_| "Zeitüberschreitung nach 60 min".to_owned())?
            .map_err(|e| e.to_string())?;
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        let tail = tail(&text, 600);
        if out.status.success() {
            Ok(tail)
        } else {
            tracing::warn!(output = %tail, "backup run failed");
            Err(tail)
        }
    }
}

const RECONNECT: &str = "Der Google-Zugang ist abgelaufen oder widerrufen. Bitte unter Einstellungen → Backup neu verbinden.";

/// Unix-Sekunden als RFC 3339 (UTC), wie rclone es im Token erwartet.
fn rfc3339(secs: i64) -> String {
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Bürgerliches Datum aus Tagen seit 1970 (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// rclone-Konfiguration für den Drive-Zugang. Der `access_token` darf nie leer sein: Mit leerem
/// Wert verwirft rclone den Refresh-Token beim ersten Lauf und schreibt die Datei ohne ihn neu.
fn rclone_conf(
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
    access_token: &str,
    expiry: &str,
) -> String {
    let token = serde_json::json!({
        "access_token": access_token,
        "token_type": "Bearer",
        "refresh_token": refresh_token,
        "expiry": expiry,
    });
    format!(
        "[gdrive]\ntype = drive\nclient_id = {client_id}\nclient_secret = {client_secret}\nscope = drive.file\ntoken = {token}\n"
    )
}

/// Letzte `max` Zeichen, ohne mitten in ein Zeichen zu schneiden.
fn tail(s: &str, max: usize) -> String {
    let s = s.trim();
    let n = s.chars().count();
    if n <= max {
        return s.to_owned();
    }
    s.chars().skip(n - max).collect()
}

fn have(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
        .unwrap_or(false)
}

fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)
}

#[derive(Debug)]
pub struct DriveSink(pub Arc<BackupCtx>);

impl blossom_auth::BackupSink for DriveSink {
    fn connected(&self, refresh_token: &str, account: &str) -> Result<(), String> {
        self.0.connect_drive(refresh_token, account)
    }
}

/// Nächtlicher Lauf ohne Polling: schläft bis zur Fälligkeit, wacht bei Konfigurationsänderung.
pub fn spawn_scheduler(ctx: Arc<BackupCtx>) {
    tokio::spawn(async move {
        loop {
            if !ctx.ready() {
                // Bis Drive und Passwort gesetzt sind (Einrichtung weckt uns), sonst stündlich
                // prüfen, ob restic/rclone inzwischen installiert wurden.
                let _ = tokio::time::timeout(Duration::from_secs(3600), ctx.wake.notified()).await;
                continue;
            }
            let last = ctx.last();
            let now = blossom_service::domain::now();
            let mut due = last.last_ok_at.map_or(now + 5 * 60_000, |t| t + DAY_MS);
            if !last.ok && last.at > 0 {
                due = due.max(last.at + RETRY_MS);
            }
            let wait = (due - now).max(0) as u64;
            tokio::select! {
                () = tokio::time::sleep(Duration::from_millis(wait)) => {
                    if ctx.ready() && let Some(run) = ctx.run_backup().await {
                        tracing::info!(ok = run.ok, "scheduled backup finished");
                    }
                }
                () = ctx.wake.notified() => {}
            }
        }
    });
}

pub fn router(ctx: Arc<BackupCtx>) -> Router {
    Router::new()
        .route("/api/v1/backup", get(status))
        .route("/api/v1/backup/password", post(set_password))
        .route("/api/v1/backup/run", post(run))
        .route("/api/v1/backup/drive", delete(disconnect))
        .with_state(ctx)
}

fn err(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(serde_json::json!({ "error": code, "message": message })),
    )
        .into_response()
}

/// Admin-Session; bei Schreibzugriffen zusätzlich CSRF-Token.
async fn authorize(ctx: &BackupCtx, headers: &HeaderMap, write: bool) -> Result<(), Response> {
    let service = Arc::clone(&ctx.service);
    let cookie = blossom_auth::read_cookie(headers, SESSION_COOKIE);
    let csrf = headers
        .get("x-csrf-token")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let ok = tokio::task::spawn_blocking(move || -> Result<(), Error> {
        let auth = service.authenticate_session(&cookie.ok_or(Error::Unauthorized)?)?;
        let csrf_ok = !write || csrf.as_deref() == Some(auth.csrf.as_str());
        if csrf_ok && auth.actor.scopes.contains(&Scope::Admin) {
            Ok(())
        } else {
            Err(Error::Unauthorized)
        }
    })
    .await;
    match ok {
        Ok(Ok(())) => Ok(()),
        _ => Err(err(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "Nicht berechtigt.",
        )),
    }
}

#[derive(Serialize)]
struct Status {
    restic: bool,
    rclone: bool,
    /// Google-Client in den Secrets vorhanden (Voraussetzung für „Mit Drive verbinden“).
    drive_available: bool,
    drive_connected: bool,
    /// Google-Konto, in dessen Drive gesichert wird (kann vom Login-Konto abweichen).
    drive_account: Option<String>,
    password_set: bool,
    running: bool,
    repository: &'static str,
    last: Option<LastRun>,
}

fn snapshot(ctx: &BackupCtx) -> Status {
    let last = ctx.last();
    Status {
        restic: have("restic"),
        rclone: have("rclone"),
        drive_available: !ctx.client_id.is_empty(),
        drive_connected: ctx.drive_connected(),
        drive_account: std::fs::read_to_string(ctx.account_file())
            .ok()
            .filter(|_| ctx.drive_connected()),
        password_set: ctx.password_set(),
        running: ctx.running.load(Ordering::SeqCst),
        repository: REPOSITORY,
        last: (last.at > 0).then_some(last),
    }
}

async fn json(ctx: &BackupCtx) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], Json(snapshot(ctx))).into_response()
}

async fn status(State(ctx): State<Arc<BackupCtx>>, headers: HeaderMap) -> Response {
    if let Err(r) = authorize(&ctx, &headers, false).await {
        return r;
    }
    json(&ctx).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PasswordRequest {
    password: String,
}

async fn set_password(
    State(ctx): State<Arc<BackupCtx>>,
    headers: HeaderMap,
    Json(req): Json<PasswordRequest>,
) -> Response {
    if let Err(r) = authorize(&ctx, &headers, true).await {
        return r;
    }
    if ctx.password_set() {
        return err(
            StatusCode::CONFLICT,
            "already_set",
            "Das Passwort ist schon gesetzt und lässt sich nicht ändern, sonst wären bestehende Backups unlesbar.",
        );
    }
    if req.password.chars().count() < MIN_PASSWORD || req.password.len() > 256 {
        return err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid",
            &format!("Mindestens {MIN_PASSWORD} Zeichen."),
        );
    }
    if let Err(e) = ctx
        .ensure_dir()
        .and_then(|()| write_private(&ctx.password_file(), &req.password))
    {
        tracing::warn!(error = %e, "backup: writing password failed");
        return err(
            StatusCode::CONFLICT,
            "not_writable",
            "Passwort konnte nicht gespeichert werden.",
        );
    }
    ctx.wake.notify_one();
    json(&ctx).await
}

async fn run(State(ctx): State<Arc<BackupCtx>>, headers: HeaderMap) -> Response {
    if let Err(r) = authorize(&ctx, &headers, true).await {
        return r;
    }
    if !ctx.ready() {
        return err(
            StatusCode::CONFLICT,
            "not_ready",
            "Drive verbinden, Passwort setzen und restic/rclone installieren.",
        );
    }
    if ctx.running.load(Ordering::SeqCst) {
        return err(StatusCode::CONFLICT, "running", "Ein Backup läuft bereits.");
    }
    // Im Hintergrund; der Client fragt den Status ab.
    let bg = Arc::clone(&ctx);
    tokio::spawn(async move {
        bg.run_backup().await;
    });
    (
        StatusCode::ACCEPTED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(serde_json::json!({ "started": true })),
    )
        .into_response()
}

async fn disconnect(State(ctx): State<Arc<BackupCtx>>, headers: HeaderMap) -> Response {
    if let Err(r) = authorize(&ctx, &headers, true).await {
        return r;
    }
    let _ = std::fs::remove_file(ctx.rclone_conf());
    let _ = std::fs::remove_file(ctx.refresh_file());
    let _ = std::fs::remove_file(ctx.account_file());
    json(&ctx).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_keeps_the_end() {
        assert_eq!(tail("  abc  ", 10), "abc");
        assert_eq!(tail("äöüxyz", 3), "xyz");
        assert_eq!(tail("äöüxyz", 4), "üxyz");
    }

    #[test]
    fn rclone_token_keeps_refresh_token() {
        let c = rclone_conf("id", "sec", "1//r", "ya29.x", "2030-01-01T00:00:00Z");
        assert!(c.contains("client_id = id") && c.contains("client_secret = sec"));
        let line = c.lines().find(|l| l.starts_with("token = ")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&line["token = ".len()..]).unwrap();
        assert_eq!(v["refresh_token"], "1//r");
        assert!(!v["access_token"].as_str().unwrap().is_empty());
    }

    #[test]
    fn rfc3339_formats_utc() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(951_782_400 + 3661), "2000-02-29T01:01:01Z");
        assert_eq!(rfc3339(1_797_000_000), "2026-12-11T14:40:00Z");
    }

    #[test]
    fn script_is_embedded() {
        assert!(SCRIPT.starts_with("#!/usr/bin/env bash"));
        assert!(SCRIPT.contains("restic backup"));
    }
}
