//! Update-Prüfung und -Auslösung im Browser (Einstellungen → Update, ADR 0024).
//!
//! Prüfen: fragt die GitHub-Releases `server-v<Version>` ab, nur auf Anfrage und höchstens alle
//! sechs Stunden (kein Hintergrund-Job). Auslösen: ein Container kann sich nicht selbst ersetzen,
//! deshalb ruft der Server optional einen Updater-Sidecar (Watchtower mit HTTP-API, siehe
//! `docker-compose.yml`, Profil `updater`) auf. Ohne Sidecar zeigt die Webapp den passenden Befehl.

use std::{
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
use blossom_service::{Error, SESSION_COOKIE, Service, domain::Scope};
use serde::{Deserialize, Serialize};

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

pub struct UpdateCtx {
    service: Arc<Service>,
    check: bool,
    repo: String,
    /// Updater-Sidecar: Basis-URL und Token (aus der Umgebung, nie aus der Datenbank).
    updater: Option<(String, String)>,
    cache: Mutex<Cached>,
}

impl std::fmt::Debug for UpdateCtx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpdateCtx")
            .field("repo", &self.repo)
            .finish_non_exhaustive()
    }
}

impl UpdateCtx {
    pub fn new(
        service: Arc<Service>,
        check: bool,
        repo: String,
        updater_url: Option<String>,
        updater_token: Option<String>,
    ) -> Arc<Self> {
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
            cache: Mutex::new(Cached::default()),
        })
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

fn err(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(serde_json::json!({ "error": code, "message": message })),
    )
        .into_response()
}

/// Admin-Session; bei Schreibzugriffen zusätzlich CSRF-Token.
async fn authorize(ctx: &UpdateCtx, headers: &HeaderMap, write: bool) -> Result<(), Response> {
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
    current: &'static str,
    check_enabled: bool,
    latest: Option<Latest>,
    update_available: bool,
    checked_at: Option<i64>,
    error: Option<String>,
    /// `updater`: Button löst das Update aus; `manual`: nur Befehl anzeigen.
    mode: &'static str,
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
        mode: if ctx.updater.is_some() {
            "updater"
        } else {
            "manual"
        },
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

/// Stößt den Updater-Sidecar an. Der Aufruf läuft im Hintergrund: Der Updater ersetzt diesen
/// Container, die Verbindung bricht dabei meist ab. Die Webapp wartet auf `/health`.
async fn apply(State(ctx): State<Arc<UpdateCtx>>, headers: HeaderMap) -> Response {
    if let Err(r) = authorize(&ctx, &headers, true).await {
        return r;
    }
    let Some((url, token)) = ctx.updater.clone() else {
        return err(
            StatusCode::CONFLICT,
            "no_updater",
            "Kein Updater eingerichtet. Update per Befehl, siehe Einstellungen → Update.",
        );
    };
    tokio::task::spawn_blocking(move || {
        let agent = blossom_auth::http_agent(Duration::from_secs(600));
        match agent
            .post(&format!("{url}/v1/update"))
            .header("Authorization", &format!("Bearer {token}"))
            .send_empty()
        {
            Ok(r) => tracing::info!(status = %r.status(), "updater called"),
            // Erwartet, wenn der Container mitten in der Antwort ersetzt wird.
            Err(e) => tracing::info!(error = %e, "updater call ended"),
        }
    });
    (
        StatusCode::ACCEPTED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(serde_json::json!({ "started": true })),
    )
        .into_response()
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
