//! OAuth 2.1 Authorization Server (DCR, CIMD, PKCE S256, Refresh-Rotation), Google OIDC, Sessions.
//!
//! Bisher: Login über Google (`/oauth/google/login` → Google → `/oauth/google/callback`),
//! danach ein Session-Cookie. Die Prüfung des Cookies passiert in `blossom-api`.

mod google;
mod oauth;
mod pending;
mod util;

use std::{sync::Arc, time::Duration};

use axum::{
    Router,
    extract::{Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use blossom_service::{Error, SESSION_COOKIE, SESSION_TTL_MS, Service, domain::Scope};
use serde::Deserialize;

pub use google::{GoogleError, GoogleOidc};
pub use oauth::{OAuthServer, oauth_router};
pub use util::{cookie, read_cookie};

use pending::Pending;

/// HTTP-Client für ausgehende Aufrufe (Google, Client-Metadaten). TLS mit rustls + ring.
pub(crate) fn http_agent(timeout: Duration) -> ureq::Agent {
    // ring statt aws-lc (baut ohne cmake). Post-Quantum-Kex fehlt dort; für kurze
    // Aufrufe an Google und Client-Metadaten vertretbar.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(provider)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .new_agent()
}

/// Bindet einen angefangenen Login an den Browser (Login-CSRF).
const LOGIN_COOKIE: &str = "blossom_login";

/// Nimmt den Refresh-Token der Drive-Einwilligung entgegen (Backup, Browser-Einrichtung).
pub trait BackupSink: Send + Sync + std::fmt::Debug {
    fn connected(&self, refresh_token: &str, account: &str) -> Result<(), String>;
}

#[derive(Debug, Clone)]
pub struct GoogleLogin {
    pub oidc: Arc<GoogleOidc>,
    /// Zugelassene Google-Konten (Spec §11).
    pub allowed_accounts: Arc<Vec<String>>,
    /// `Secure`-Flag für Cookies (bei HTTPS).
    pub secure_cookies: bool,
    /// Gesetzt: `/oauth/google/backup` verbindet Google Drive für das Backup.
    pub backup: Option<Arc<dyn BackupSink>>,
}

#[derive(Debug, Clone)]
struct AuthState {
    service: Arc<Service>,
    google: GoogleLogin,
    pending: Arc<Pending>,
}

/// Routen für den Google-Login.
pub fn google_router(service: Arc<Service>, google: GoogleLogin) -> Router {
    let state = AuthState {
        service,
        google,
        pending: Arc::new(Pending::default()),
    };
    Router::new()
        .route("/oauth/google/login", get(login))
        .route("/oauth/google/backup", get(backup_start))
        .route("/oauth/google/callback", get(callback))
        .with_state(state)
}

#[derive(Debug, Deserialize)]
struct LoginQuery {
    next: Option<String>,
}

async fn login(State(s): State<AuthState>, Query(q): Query<LoginQuery>) -> Response {
    let (Ok(state), Ok(nonce), Ok(verifier)) = (
        util::random_b64(24),
        util::random_b64(24),
        util::random_b64(32),
    ) else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "no randomness").into_response();
    };
    let url = s
        .google
        .oidc
        .authorize_url(&state, &nonce, &util::pkce_challenge(&verifier));
    s.pending.insert(
        state.clone(),
        nonce,
        verifier,
        util::safe_next(q.next.as_deref()),
        false,
    );
    let login_cookie = cookie(
        LOGIN_COOKIE,
        &state,
        "/oauth/google",
        600,
        s.google.secure_cookies,
    );
    let mut res = Redirect::to(&url).into_response();
    if let Ok(v) = HeaderValue::from_str(&login_cookie) {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    res
}

/// Prüft die Admin-Session aus dem Cookie (nur Administratoren dürfen das Backup anbinden).
fn is_admin(service: &Service, headers: &HeaderMap) -> bool {
    read_cookie(headers, SESSION_COOKIE)
        .and_then(|c| service.authenticate_session(&c).ok())
        .is_some_and(|a| a.actor.scopes.contains(&Scope::Admin))
}

/// Startet die Drive-Einwilligung fürs Backup (Browser-Einrichtung in den Einstellungen).
async fn backup_start(State(s): State<AuthState>, headers: HeaderMap) -> Response {
    if s.google.backup.is_none() {
        return fail(StatusCode::NOT_FOUND, "Backup-Anbindung nicht verfügbar");
    }
    let service = Arc::clone(&s.service);
    let allowed = tokio::task::spawn_blocking({
        let headers = headers.clone();
        move || is_admin(&service, &headers)
    })
    .await
    .unwrap_or(false);
    if !allowed {
        return fail(StatusCode::UNAUTHORIZED, "Administrator-Anmeldung nötig");
    }
    let (Ok(state), Ok(nonce), Ok(verifier)) = (
        util::random_b64(24),
        util::random_b64(24),
        util::random_b64(32),
    ) else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "no randomness").into_response();
    };
    let url = s
        .google
        .oidc
        .backup_authorize_url(&state, &nonce, &util::pkce_challenge(&verifier));
    s.pending
        .insert(state.clone(), nonce, verifier, BACKUP_RETURN.into(), true);
    let login_cookie = cookie(
        LOGIN_COOKIE,
        &state,
        "/oauth/google",
        600,
        s.google.secure_cookies,
    );
    let mut res = Redirect::to(&url).into_response();
    if let Ok(v) = HeaderValue::from_str(&login_cookie) {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    res
}

const BACKUP_RETURN: &str = "/settings";

/// Abschluss der Drive-Einwilligung: Refresh-Token an die Backup-Konfiguration übergeben.
async fn backup_finish(
    s: AuthState,
    headers: HeaderMap,
    code: String,
    verifier: String,
    nonce: String,
) -> Response {
    let (Some(sink), service, oidc) = (
        s.google.backup.clone(),
        Arc::clone(&s.service),
        Arc::clone(&s.google.oidc),
    ) else {
        return fail(StatusCode::NOT_FOUND, "Backup-Anbindung nicht verfügbar");
    };
    let result = tokio::task::spawn_blocking(move || -> Result<(), String> {
        if !is_admin(&service, &headers) {
            return Err("Administrator-Anmeldung nötig".into());
        }
        let now_secs = (blossom_service::domain::now() / 1000) as i64;
        let (token, account) = oidc
            .exchange_backup(&code, &verifier, &nonce, now_secs)
            .map_err(|e| {
                tracing::warn!(error = %e, "google drive token exchange failed");
                "Google hat keinen dauerhaften Zugriff erteilt".to_owned()
            })?;
        sink.connected(&token, &account)
    })
    .await;
    let secure = s.google.secure_cookies;
    let (status, to) = match result {
        Ok(Ok(())) => ("ok", format!("{BACKUP_RETURN}?backup=ok")),
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "backup drive connect failed");
            ("error", format!("{BACKUP_RETURN}?backup=error"))
        }
        Err(e) => {
            tracing::error!(error = %e, "backup task failed");
            ("error", format!("{BACKUP_RETURN}?backup=error"))
        }
    };
    tracing::info!(status, "backup: google drive consent handled");
    let mut res = Redirect::to(&to).into_response();
    if let Ok(v) = HeaderValue::from_str(&cookie(LOGIN_COOKIE, "", "/oauth/google", 0, secure)) {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    res
}

#[derive(Debug, Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

fn fail(status: StatusCode, msg: &str) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        format!("Login fehlgeschlagen: {msg}\n"),
    )
        .into_response()
}

async fn callback(
    State(s): State<AuthState>,
    headers: HeaderMap,
    Query(q): Query<CallbackQuery>,
) -> Response {
    if let Some(e) = q.error {
        return fail(StatusCode::BAD_REQUEST, &format!("Google meldet {e}"));
    }
    let (Some(code), Some(state)) = (q.code, q.state) else {
        return fail(StatusCode::BAD_REQUEST, "code oder state fehlt");
    };
    if read_cookie(&headers, LOGIN_COOKIE).as_deref() != Some(state.as_str()) {
        return fail(
            StatusCode::BAD_REQUEST,
            "Login wurde in einem anderen Browser begonnen",
        );
    }
    let Some(pending) = s.pending.take(&state) else {
        return fail(
            StatusCode::BAD_REQUEST,
            "Login abgelaufen, bitte neu starten",
        );
    };

    if pending.backup {
        return backup_finish(s, headers, code, pending.verifier, pending.nonce).await;
    }

    let oidc = Arc::clone(&s.google.oidc);
    let service = Arc::clone(&s.service);
    let allowed = Arc::clone(&s.google.allowed_accounts);
    let result = tokio::task::spawn_blocking(move || {
        let now_secs = (blossom_service::domain::now() / 1000) as i64;
        let identity = oidc
            .exchange(&code, &pending.verifier, &pending.nonce, now_secs)
            .map_err(|e| {
                tracing::warn!(error = %e, "google token exchange failed");
                Error::Unauthorized
            })?;
        service
            .login_google(&identity, &allowed)
            .map(|s| (s, pending.next))
    })
    .await;

    match result {
        Ok(Ok((session, next))) => {
            let secure = s.google.secure_cookies;
            let mut res = Redirect::to(&next).into_response();
            let h = res.headers_mut();
            for c in [
                cookie(
                    SESSION_COOKIE,
                    &session.token,
                    "/",
                    SESSION_TTL_MS / 1000,
                    secure,
                ),
                cookie(LOGIN_COOKIE, "", "/oauth/google", 0, secure),
            ] {
                if let Ok(v) = HeaderValue::from_str(&c) {
                    h.append(header::SET_COOKIE, v);
                }
            }
            res
        }
        Ok(Err(Error::AccountNotAllowed)) => fail(
            StatusCode::FORBIDDEN,
            "dieses Google-Konto ist nicht zugelassen",
        ),
        Ok(Err(Error::Unauthorized)) => fail(StatusCode::BAD_GATEWAY, "Google-Antwort ungültig"),
        Ok(Err(e)) => {
            tracing::error!(error = %e, "google login failed");
            fail(StatusCode::INTERNAL_SERVER_ERROR, "interner Fehler")
        }
        Err(e) => {
            tracing::error!(error = %e, "login task failed");
            fail(StatusCode::INTERNAL_SERVER_ERROR, "interner Fehler")
        }
    }
}
