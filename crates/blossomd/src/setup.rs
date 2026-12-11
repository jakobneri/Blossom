//! Browser-Setup, Schritt „Google“ (ADR 0020): schreibt Zugangsdaten und Zulassungsliste in
//! die Konfigurationsdateien und startet den Prozess neu, damit Google-Login, OAuth-Server
//! und MCP-Hosts konsistent aus der Konfiguration entstehen.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool, atomic::Ordering},
    time::Duration,
};

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use blossom_service::{Error, SESSION_COOKIE, Service, domain::Scope};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

#[derive(Clone)]
pub struct SetupCtx {
    pub service: Arc<Service>,
    pub config_path: Option<PathBuf>,
    pub secrets_path: Option<PathBuf>,
    pub restart: Arc<Notify>,
    pub restart_flag: Arc<AtomicBool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GoogleRequest {
    /// Setup-Token (Google als einzige Methode); sonst Admin-Session.
    token: Option<String>,
    public_url: String,
    /// Nur mit Token nötig; mit Admin-Session gilt dessen E-Mail.
    email: Option<String>,
    client_id: String,
    client_secret: String,
}

#[derive(Serialize)]
struct GoogleResponse {
    redirect_uri: String,
    restarting: bool,
}

pub fn router(ctx: SetupCtx) -> Router {
    Router::new()
        .route("/api/v1/setup/google", post(google))
        .with_state(ctx)
}

fn err(status: StatusCode, code: &str, message: &str) -> Response {
    #[derive(Serialize)]
    struct Body<'a> {
        error: &'a str,
        message: &'a str,
    }
    (
        status,
        Json(Body {
            error: code,
            message,
        }),
    )
        .into_response()
}

async fn google(
    State(ctx): State<SetupCtx>,
    headers: HeaderMap,
    Json(req): Json<GoogleRequest>,
) -> Response {
    let service = Arc::clone(&ctx.service);
    let cookie = blossom_auth::read_cookie(&headers, SESSION_COOKIE);
    let csrf = headers
        .get("x-csrf-token")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let (token, email_in) = (req.token.clone(), req.email.clone());
    // Wer darf? Token (Setup offen) oder Admin-Session mit CSRF. Ergebnis: Admin-E-Mail.
    let authz = tokio::task::spawn_blocking(move || -> Result<String, Error> {
        if let Some(t) = token {
            service.check_setup_token(&t)?;
            return email_in.ok_or(Error::Unauthorized);
        }
        let cookie = cookie.ok_or(Error::Unauthorized)?;
        let auth = service.authenticate_session(&cookie)?;
        if csrf.as_deref() != Some(auth.csrf.as_str()) || !auth.actor.scopes.contains(&Scope::Admin)
        {
            return Err(Error::Unauthorized);
        }
        Ok(service.session_info(&cookie)?.email)
    })
    .await;
    let email = match authz {
        Ok(Ok(e)) => e.trim().to_lowercase(),
        Ok(Err(_)) => {
            return err(
                StatusCode::UNAUTHORIZED,
                "unauthorized",
                "Nicht berechtigt.",
            );
        }
        Err(_) => {
            return err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "Interner Fehler.",
            );
        }
    };
    let public_url = req.public_url.trim().trim_end_matches('/').to_owned();
    if !valid_url(&public_url) {
        return err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid",
            "Öffentliche URL: http(s)://host erwartet.",
        );
    }
    if !email.contains('@') || email.len() > 254 {
        return err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid",
            "Ungültige E-Mail-Adresse.",
        );
    }
    let (id, secret) = (req.client_id.trim(), req.client_secret.trim());
    if id.is_empty() || secret.is_empty() || id.len() > 512 || secret.len() > 512 {
        return err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid",
            "Client-ID und Client-Secret sind nötig.",
        );
    }
    let (Some(config_path), Some(secrets_path)) = (&ctx.config_path, &ctx.secrets_path) else {
        return err(
            StatusCode::CONFLICT,
            "not_writable",
            "Server läuft ohne Konfigurationsdatei und Secrets-Datei; trage Google-Daten manuell ein (deploy/README.md).",
        );
    };
    if let Err(e) = persist(config_path, secrets_path, &public_url, &email, id, secret) {
        tracing::warn!(error = %e, "setup: writing configuration failed");
        return err(
            StatusCode::CONFLICT,
            "not_writable",
            &format!(
                "Konfiguration nicht beschreibbar ({e}); trage die Google-Daten manuell ein (deploy/README.md)."
            ),
        );
    }
    tracing::info!(%email, "setup: google configured, restarting to apply");
    let redirect_uri = format!("{public_url}/oauth/google/callback");
    ctx.restart_flag.store(true, Ordering::SeqCst);
    let restart = Arc::clone(&ctx.restart);
    tokio::spawn(async move {
        // Antwort noch ausliefern lassen.
        tokio::time::sleep(Duration::from_millis(700)).await;
        restart.notify_one();
    });
    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, "no-store")],
        Json(GoogleResponse {
            redirect_uri,
            restarting: true,
        }),
    )
        .into_response()
}

fn valid_url(u: &str) -> bool {
    let Some(rest) = u
        .strip_prefix("https://")
        .or_else(|| u.strip_prefix("http://"))
    else {
        return false;
    };
    !rest.is_empty()
        && rest.len() < 255
        && !rest.contains(['/', '?', '#', ' ', '"', '\\', '\n', '\r'])
}

/// Trägt öffentliche URL und Zulassung in `config.toml` ein und das Client-Secret in die
/// Secrets-Datei (0600). Bestehende Einträge und Kommentare bleiben erhalten.
fn persist(
    config_path: &Path,
    secrets_path: &Path,
    public_url: &str,
    email: &str,
    client_id: &str,
    client_secret: &str,
) -> anyhow::Result<()> {
    use toml_edit::{DocumentMut, Item, Table, value};

    let mut config: DocumentMut = std::fs::read_to_string(config_path)?.parse()?;
    config
        .entry("server")
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_mut()
        .ok_or_else(|| anyhow::anyhow!("[server] ist keine Tabelle"))?
        .insert("public_url", value(public_url));
    let auth = config
        .entry("auth")
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_mut()
        .ok_or_else(|| anyhow::anyhow!("[auth] ist keine Tabelle"))?;
    let mut list = auth
        .get("allowed_google_accounts")
        .and_then(|i| i.as_array())
        .cloned()
        .unwrap_or_default();
    if !list
        .iter()
        .any(|v| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case(email)))
    {
        list.push(email);
    }
    auth.insert("allowed_google_accounts", value(list));

    let mut secrets: DocumentMut = match std::fs::read_to_string(secrets_path) {
        Ok(t) => t.parse()?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => DocumentMut::new(),
        Err(e) => return Err(e.into()),
    };
    secrets["google_client_id"] = value(client_id);
    secrets["google_client_secret"] = value(client_secret);

    // Secrets zuerst: scheitert das Schreiben der Config, bleibt der Betrieb unverändert.
    write_atomic(secrets_path, &secrets.to_string(), true)?;
    write_atomic(config_path, &config.to_string(), false)?;
    Ok(())
}

fn write_atomic(path: &Path, text: &str, private: bool) -> anyhow::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(if private { 0o600 } else { 0o644 });
    }
    #[cfg(not(unix))]
    let _ = private;
    let mut f = opts.open(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persist_keeps_existing_and_writes_private_secrets() {
        let dir = std::env::temp_dir().join(format!("blossom-setup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (c, s) = (dir.join("config.toml"), dir.join("secrets.toml"));
        std::fs::write(&c, "# mine\n[server]\nlisten = \"0.0.0.0:8081\"\n[auth]\nallowed_google_accounts = [\"a@x.de\"]\n").unwrap();
        std::fs::write(&s, "signing_key = \"k\"\n").unwrap();
        persist(&c, &s, "https://b.example.com", "B@x.de", "id", "sec").unwrap();
        persist(&c, &s, "https://b.example.com", "b@x.de", "id", "sec").unwrap();
        let cfg = std::fs::read_to_string(&c).unwrap();
        assert!(cfg.contains("# mine") && cfg.contains("0.0.0.0:8081"));
        assert!(cfg.contains("https://b.example.com"));
        assert_eq!(
            cfg.matches("b@x.de").count() + cfg.matches("B@x.de").count(),
            1
        );
        crate::config::Config::parse(&cfg).unwrap();
        let sec = std::fs::read_to_string(&s).unwrap();
        assert!(sec.contains("signing_key") && sec.contains("google_client_secret = \"sec\""));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&s).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn url_validation() {
        assert!(valid_url("https://blossom.example.com"));
        assert!(valid_url("http://localhost:8081"));
        assert!(!valid_url("blossom.example.com"));
        assert!(!valid_url("https://x.de/path"));
        assert!(!valid_url("https://"));
    }
}
