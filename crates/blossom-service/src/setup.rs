//! Browser-Setup und lokaler Passwort-Login (Business-Spec B1, ADR 0020).
//!
//! Eine frische Instanz hat keinen Nutzer. Dann gibt der Server beim Start einen
//! Einmal-Token ins Log aus; mit ihm legt der erste Admin im Browser sein Konto an und
//! wählt die Login-Methoden. Danach ist das Setup für immer geschlossen.

use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
};
use blossom_domain::{Id, ValidationError, now};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    Error, Result, Service,
    session::{NewSession, SessionInfo},
    tokens::{hash_token, random_token},
};

const METHODS_KEY: &str = "login_methods";
pub(crate) const MIN_PASSWORD: usize = 10;
pub(crate) const MAX_PASSWORD: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LoginMethod {
    /// E-Mail und Passwort (argon2id).
    Local,
    Google,
}

impl LoginMethod {
    fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Google => "google",
        }
    }
}

/// Öffentlicher Zustand für die Loginseite und den Setup-Assistenten.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct SetupStatus {
    /// Es gibt noch keinen Nutzer: `/setup` mit Token ist offen.
    pub setup_required: bool,
    /// Passwort-Login anbieten (mindestens ein Passwort-Konto existiert).
    pub local_login: bool,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetupRequest {
    pub token: String,
    pub methods: Vec<LoginMethod>,
    pub email: String,
    pub password: String,
}

pub(crate) fn invalid(field: &'static str, msg: &str) -> Error {
    Error::Validation(ValidationError::new(field, msg))
}

pub(crate) fn hash_password(password: &str) -> Result<String> {
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).map_err(Error::internal)?;
    let salt = SaltString::encode_b64(&salt).map_err(|e| Error::internal(e.to_string()))?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| Error::internal(e.to_string()))
}

fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .map(|h| {
            Argon2::default()
                .verify_password(password.as_bytes(), &h)
                .is_ok()
        })
        .unwrap_or(false)
}

fn same(a: &str, b: &str) -> bool {
    let (a, b) = (Sha256::digest(a.as_bytes()), Sha256::digest(b.as_bytes()));
    a.iter()
        .zip(b.iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

impl Service {
    /// Erzeugt den Setup-Token, wenn es noch keinen Nutzer gibt. `None` = Setup nicht nötig.
    pub fn begin_setup(&self) -> Result<Option<String>> {
        if self.store.read(|repo| repo.user_count())? > 0 {
            return Ok(None);
        }
        let token = random_token()?;
        *self.setup_token.lock().unwrap_or_else(|e| e.into_inner()) = Some(token.clone());
        Ok(Some(token))
    }

    /// Prüft den Setup-Token (solange das Setup offen ist).
    pub fn check_setup_token(&self, token: &str) -> Result<()> {
        let expected = self
            .setup_token
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        match expected {
            Some(t) if same(&t, token.trim()) => Ok(()),
            _ => Err(Error::Unauthorized),
        }
    }

    pub fn setup_status(&self) -> Result<SetupStatus> {
        self.store.read(|repo| {
            Ok(SetupStatus {
                setup_required: repo.user_count()? == 0,
                local_login: repo.credential_exists("password")?,
            })
        })
    }

    /// Gewählte Login-Methoden (leer bei Altinstallationen vor dem Setup-Assistenten).
    pub fn login_methods(&self) -> Result<Vec<String>> {
        let raw = self.store.read(|repo| repo.instance_setting(METHODS_KEY))?;
        Ok(raw
            .and_then(|r| serde_json::from_str(&r).ok())
            .unwrap_or_default())
    }

    /// Legt den ersten Admin an und meldet ihn an. Funktioniert genau einmal.
    pub fn complete_setup(&self, req: &SetupRequest) -> Result<(NewSession, SessionInfo)> {
        let expected = self
            .setup_token
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        // Gleiche Antwort für „kein Setup“ und „falscher Token“.
        match &expected {
            Some(t) if same(t, req.token.trim()) => {}
            _ => return Err(Error::Unauthorized),
        }
        if req.methods.is_empty() {
            return Err(invalid("methods", "mindestens eine Login-Methode wählen"));
        }
        let email = req.email.trim().to_lowercase();
        if email.len() > 254
            || !email.contains('@')
            || email.starts_with('@')
            || email.ends_with('@')
        {
            return Err(invalid("email", "ungültige E-Mail-Adresse"));
        }
        let chars = req.password.chars().count();
        if !(MIN_PASSWORD..=MAX_PASSWORD).contains(&chars) {
            return Err(invalid("password", "10 bis 256 Zeichen"));
        }
        let hash = hash_password(&req.password)?;
        let methods: Vec<&str> = req.methods.iter().map(|m| m.as_str()).collect();
        let methods_json = serde_json::to_string(&methods).map_err(Error::internal)?;

        let (session_token, csrf, ts) = (random_token()?, random_token()?, now());
        let expires_at = ts + crate::SESSION_TTL_MS;
        let session_hash = hash_token(&session_token);
        let user_id = Id::new();
        self.store.write(|repo| {
            if repo.user_count()? > 0 {
                return Err(Error::Unauthorized);
            }
            repo.insert_user(user_id, &email, "admin", ts)?;
            repo.set_credential(user_id, "password", &hash, ts)?;
            repo.set_instance_setting(METHODS_KEY, &methods_json)?;
            repo.insert_session(&session_hash, user_id, &csrf, ts, expires_at)?;
            repo.insert_audit(
                user_id,
                None,
                "setup.complete",
                &format!("user:{user_id}"),
                ts,
            )?;
            Ok::<_, Error>(())
        })?;
        *self.setup_token.lock().unwrap_or_else(|e| e.into_inner()) = None;
        tracing::info!(%email, "setup completed, admin account created");
        Ok((
            NewSession {
                token: session_token,
                expires_at,
            },
            SessionInfo {
                user_id,
                email,
                name: None,
                role: "admin".into(),
                csrf_token: csrf,
                expires_at,
            },
        ))
    }

    /// Passwort-Login. Rechenaufwand und Antwort sind für „unbekannt“ und „falsch“ gleich.
    pub fn login_password(&self, email: &str, password: &str) -> Result<(NewSession, SessionInfo)> {
        let email = email.trim().to_lowercase();
        if password.chars().count() > MAX_PASSWORD {
            return Err(Error::Unauthorized);
        }
        let found = self.store.read(|repo| {
            let Some(user) = repo.user_by_email(&email)? else {
                return Ok::<_, Error>(None);
            };
            Ok(repo
                .credential_hash(user.id, "password")?
                .map(|h| (user, h)))
        })?;
        let ok = match &found {
            Some((_, hash)) => verify_password(password, hash),
            None => {
                static DUMMY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
                let dummy =
                    DUMMY.get_or_init(|| hash_password("dummy-password").unwrap_or_default());
                let _ = verify_password(password, dummy);
                false
            }
        };
        let (Some((user, _)), true) = (found, ok) else {
            tracing::warn!(%email, "password login rejected");
            return Err(Error::Unauthorized);
        };
        let (token, csrf, ts) = (random_token()?, random_token()?, now());
        let expires_at = ts + crate::SESSION_TTL_MS;
        let hash = hash_token(&token);
        self.store.write(|repo| {
            repo.insert_session(&hash, user.id, &csrf, ts, expires_at)?;
            repo.insert_audit(
                user.id,
                None,
                "session.create_password",
                &format!("user:{}", user.id),
                ts,
            )?;
            Ok::<_, Error>(())
        })?;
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
}
