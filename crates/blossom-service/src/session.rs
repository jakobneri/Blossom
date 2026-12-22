//! Web-Sessions nach Google-Login (Spec §11): HttpOnly-Cookie plus CSRF-Token.

use blossom_domain::{Actor, Id, Scope, Source, Timestamp, now};
use blossom_store::ClientRow;
use serde::Serialize;

use crate::{
    Error, Result, Service,
    tokens::{format_scopes, hash_token, random_token},
};

/// Name des Session-Cookies.
pub const SESSION_COOKIE: &str = "blossom_session";
/// Gültigkeit einer Web-Session.
pub const SESSION_TTL_MS: i64 = 30 * 24 * 60 * 60 * 1000;
const WEB_OAUTH_CLIENT: &str = "web";
const LAST_SEEN_INTERVAL_MS: i64 = 5 * 60 * 1000;

/// Was der Google-Login über den Nutzer weiß (aus dem geprüften ID-Token).
#[derive(Debug, Clone)]
pub struct GoogleIdentity {
    pub sub: String,
    pub email: String,
    pub email_verified: bool,
    pub name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewSession {
    /// Klartext für das Cookie; gespeichert wird nur der Hash.
    pub token: String,
    pub expires_at: Timestamp,
}

/// Antwort von `GET /api/v1/session`.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct SessionInfo {
    pub user_id: Id,
    pub email: String,
    pub name: Option<String>,
    pub role: String,
    /// Bei schreibenden Anfragen mit Cookie als Header `X-CSRF-Token` mitschicken.
    pub csrf_token: String,
    pub expires_at: Timestamp,
}

#[derive(Debug, Clone)]
pub struct SessionAuth {
    pub actor: Actor,
    pub csrf: String,
}

fn role_scopes(role: &str) -> Vec<Scope> {
    if role == "admin" {
        vec![Scope::Admin]
    } else {
        vec![
            Scope::NotesRead,
            Scope::NotesWrite,
            Scope::KnowledgeRead,
            Scope::KnowledgeWrite,
        ]
    }
}

impl Service {
    /// Meldet ein Google-Konto an, wenn es bestätigt und zugelassen ist.
    /// Nutzer werden über `google_sub`, beim ersten Login über die E-Mail zugeordnet.
    pub fn login_google(&self, id: &GoogleIdentity, allowed: &[String]) -> Result<NewSession> {
        let email = id.email.trim().to_lowercase();
        if !id.email_verified
            || !allowed
                .iter()
                .any(|a| a.trim().eq_ignore_ascii_case(&email))
        {
            tracing::warn!(%email, "google login rejected: account not allowed");
            return Err(Error::AccountNotAllowed);
        }
        let token = random_token()?;
        let hash = hash_token(&token);
        let csrf = random_token()?;
        let ts = now();
        let expires_at = ts + SESSION_TTL_MS;
        self.store.write(|repo| {
            let user = match repo.user_by_google_sub(&id.sub)? {
                Some(u) => u,
                None => match repo.user_by_email(&email)? {
                    Some(u) => u,
                    None => {
                        let uid = Id::new();
                        repo.insert_user(uid, &email, "user", ts)?;
                        repo.user_by_id(uid)?.ok_or(Error::NotFound)?
                    }
                },
            };
            repo.set_user_google(user.id, &id.sub, id.name.as_deref())?;
            repo.insert_session(&hash, user.id, &csrf, ts, expires_at)?;
            repo.insert_audit(
                user.id,
                None,
                "session.create",
                &format!("user:{}", user.id),
                ts,
            )?;
            Ok::<_, Error>(())
        })?;
        tracing::info!(%email, "google login");
        Ok(NewSession { token, expires_at })
    }

    /// Meldet einen lokalen Nutzer über ein gültiges API-Token an und erzeugt eine Web-Session.
    pub fn login_api_token(&self, api_token: &str) -> Result<(NewSession, SessionInfo)> {
        let actor = self.authenticate(api_token.trim())?;
        // Nur lokale Web-Tokens (`token create --kind web`): ein Agent- oder Android-Token
        // darf sich nicht zu einer vollwertigen Web-Session hochstufen.
        if actor.source != Source::Web {
            return Err(Error::Unauthorized);
        }
        let token = random_token()?;
        let hash = hash_token(&token);
        let csrf = random_token()?;
        let ts = now();
        let expires_at = ts + SESSION_TTL_MS;
        let user = self.store.write(|repo| {
            let user = repo
                .user_by_id(actor.owner_id)?
                .ok_or(Error::Unauthorized)?;
            repo.insert_session(&hash, user.id, &csrf, ts, expires_at)?;
            repo.insert_audit(
                user.id,
                actor.client_id,
                "session.create_token",
                &format!("user:{}", user.id),
                ts,
            )?;
            Ok::<_, Error>(user)
        })?;
        tracing::info!(email = %user.email, "api token web login");
        Ok((
            NewSession { token, expires_at },
            SessionInfo {
                user_id: user.id,
                email: user.email,
                name: user.name,
                role: user.role,
                csrf_token: csrf,
                expires_at,
            },
        ))
    }

    /// Prüft ein Session-Cookie.
    pub fn authenticate_session(&self, token: &str) -> Result<SessionAuth> {
        let hash = hash_token(token);
        let ts = now();
        let (session, user) = self.store.read(|repo| {
            let s = repo.session_by_hash(&hash)?.ok_or(Error::Unauthorized)?;
            let u = repo.user_by_id(s.owner_id)?.ok_or(Error::Unauthorized)?;
            Ok::<_, Error>((s, u))
        })?;
        if session.expires_at <= ts {
            return Err(Error::Unauthorized);
        }
        let scopes = role_scopes(&user.role);
        let client = self.store.write(|repo| {
            if session
                .last_seen
                .is_none_or(|t| t < ts - LAST_SEEN_INTERVAL_MS)
            {
                repo.touch_session(&hash, ts)?;
            }
            // Ein Web-Client pro Nutzer, damit Audit und Revisionen „Webapp“ zeigen.
            if let Some(c) = repo.client_by_oauth(user.id, WEB_OAUTH_CLIENT)? {
                return Ok::<_, Error>(c);
            }
            if !repo.oauth_client_exists(WEB_OAUTH_CLIENT)? {
                repo.insert_oauth_client(
                    WEB_OAUTH_CLIENT,
                    None,
                    "static",
                    "Webapp",
                    "[]",
                    "{}",
                    ts,
                )?;
            }
            let c = ClientRow {
                id: Id::new(),
                name: "Webapp".into(),
                kind: "web".into(),
                scopes: format_scopes(&scopes),
                oauth_client_id: Some(WEB_OAUTH_CLIENT.into()),
                created_at: ts,
                last_seen: Some(ts),
            };
            repo.insert_client(user.id, &c)?;
            Ok(c)
        })?;
        Ok(SessionAuth {
            actor: Actor {
                owner_id: user.id,
                client_id: Some(client.id),
                source: Source::Web,
                scopes,
                rights: Default::default(),
            },
            csrf: session.csrf,
        })
    }

    pub fn session_info(&self, token: &str) -> Result<SessionInfo> {
        let hash = hash_token(token);
        let auth = self.authenticate_session(token)?;
        self.store.read(|repo| {
            let s = repo.session_by_hash(&hash)?.ok_or(Error::Unauthorized)?;
            let u = repo.user_by_id(s.owner_id)?.ok_or(Error::Unauthorized)?;
            Ok(SessionInfo {
                user_id: u.id,
                email: u.email,
                name: u.name,
                role: u.role,
                csrf_token: auth.csrf,
                expires_at: s.expires_at,
            })
        })
    }

    pub fn logout(&self, token: &str) -> Result<()> {
        let hash = hash_token(token);
        self.store.write(|repo| {
            if let Some(s) = repo.session_by_hash(&hash)? {
                repo.delete_session(&hash)?;
                repo.insert_audit(
                    s.owner_id,
                    None,
                    "session.delete",
                    &format!("user:{}", s.owner_id),
                    now(),
                )?;
            }
            Ok(())
        })
    }
}
