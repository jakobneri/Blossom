//! Gemeinsame Zugriffsprüfung für die Admin-Endpunkte in `blossomd` (Backup, Update, Zeitpläne).

use std::sync::Arc;

use axum::{
    Json,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use blossom_service::{Error, SESSION_COOKIE, Service, domain::Scope};

pub fn err(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(serde_json::json!({ "error": code, "message": message })),
    )
        .into_response()
}

/// Admin-Session; bei Schreibzugriffen zusätzlich CSRF-Token.
pub async fn authorize(
    service: &Arc<Service>,
    headers: &HeaderMap,
    write: bool,
) -> Result<(), Response> {
    let service = Arc::clone(service);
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
