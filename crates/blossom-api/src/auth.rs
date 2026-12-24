use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, Method, request::Parts},
};
use blossom_service::{Error, SESSION_COOKIE, domain::Actor};

use crate::{AppState, error::ApiError};

/// Header, in dem die Webapp das CSRF-Token bei schreibenden Anfragen mitschickt.
pub const CSRF_HEADER: &str = "x-csrf-token";

/// Authentifizierter Aufrufer: `Authorization: Bearer <token>` (Agenten, Android, CLI)
/// oder Session-Cookie der Webapp. Mit Cookie brauchen schreibende Anfragen das CSRF-Token.
pub struct Auth(pub Actor);

pub(crate) fn read_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(axum::http::header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_owned())
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.strip_prefix("Bearer ")
                .or_else(|| v.strip_prefix("bearer "))
        })
        .map(|t| t.trim().to_owned())
}

fn is_safe(method: &Method) -> bool {
    matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

impl FromRequestParts<AppState> for Auth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        if let Some(token) = bearer(&parts.headers) {
            let actor = crate::blocking(state, move |svc| svc.authenticate(&token)).await?;
            note_actor(parts, &actor);
            return Ok(Auth(actor));
        }
        let token =
            read_cookie(&parts.headers, SESSION_COOKIE).ok_or(ApiError(Error::Unauthorized))?;
        let session = crate::blocking(state, move |svc| svc.authenticate_session(&token)).await?;
        if !is_safe(&parts.method) {
            let sent = parts.headers.get(CSRF_HEADER).and_then(|v| v.to_str().ok());
            if sent != Some(session.csrf.as_str()) {
                return Err(ApiError(Error::Unauthorized));
            }
        }
        note_actor(parts, &session.actor);
        Ok(Auth(session.actor))
    }
}

/// Header, mit dem ein Client den Workspace wählt (ID oder Slug). Ohne ihn gilt der
/// persönliche Workspace des Nutzers.
pub const WORKSPACE_HEADER: &str = "x-workspace";

/// Wie [`Auth`], aber der Actor arbeitet im per `X-Workspace` gewählten Workspace
/// (Mitgliedschaft geprüft, Scopes nach Rolle). Für alle Inhalts-Endpunkte.
pub struct WsAuth(pub Actor);

impl FromRequestParts<AppState> for WsAuth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let Auth(actor) = Auth::from_request_parts(parts, state).await?;
        let Some(ws) = parts
            .headers
            .get(WORKSPACE_HEADER)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
        else {
            // Verknüpfte Konten haben keinen persönlichen Workspace (ADR 0030).
            // Agenten laufen immer durch `scoped_actor`: mit offenem Thread-Ruf (ADR 0031) ist
            // der persönliche Workspace für sie gesperrt.
            if state.linked_possible() || actor.source == blossom_service::domain::Source::Agent {
                let scoped =
                    crate::blocking(state, move |svc| svc.scoped_actor(&actor, None)).await?;
                return Ok(WsAuth(scoped));
            }
            return Ok(WsAuth(actor));
        };
        let scoped = crate::blocking(state, move |svc| svc.scoped_actor(&actor, Some(&ws))).await?;
        Ok(WsAuth(scoped))
    }
}

/// Für die Statistik: wer die Anfrage gestellt hat (siehe `metrics::layer`).
fn note_actor(parts: &Parts, actor: &blossom_service::domain::Actor) {
    if let Some(slot) = parts.extensions.get::<blossom_service::ActorSlot>() {
        slot.set(actor.owner_id, actor.client_id);
    }
}
