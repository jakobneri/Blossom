//! Passkeys als Anmeldung (WebAuthn, ES256). Die Prüfung steht in [`crate::webauthn`].
//!
//! Registrieren geht nur aus einer eingeloggten Sitzung (nie über die E-Mail verknüpfen).
//! Anmelden ist „discoverable“: der Browser wählt den Passkey, die Credential-ID führt zum
//! Konto. Challenges leben fünf Minuten im Speicher und gelten genau einmal.

use std::{collections::HashMap, sync::Mutex, time::Instant};

use blossom_domain::{Actor, Id, Timestamp, now};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    Error, Result, Service,
    server_config::is_user,
    session::{NewSession, SessionInfo},
    setup::invalid,
    tokens::{hash_token, random_token},
    webauthn::{self, WebauthnError, b64, unb64},
};

const CHALLENGE_TTL_SECS: u64 = 300;
const MAX_CHALLENGES: usize = 1000;
const MAX_PASSKEYS_PER_USER: usize = 20;

#[derive(Default)]
pub(crate) struct State {
    /// (Origin, RP-ID) aus der öffentlichen URL; `None` = Passkeys aus.
    rp: Mutex<Option<(String, String)>>,
    pending: Mutex<HashMap<String, Pending>>,
}

struct Pending {
    challenge: Vec<u8>,
    /// Registrierung: der Nutzer; Anmeldung: `None`.
    user: Option<Id>,
    expires: Instant,
    created: Instant,
}

/// Optionen für `navigator.credentials.create` bzw. `.get`, plus die ID der Challenge.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct PasskeyOptions {
    /// Beim Abschluss unverändert zurückschicken.
    pub challenge_id: String,
    /// `publicKey`-Objekt für die WebAuthn-API (Binärwerte base64url).
    #[schema(value_type = Object)]
    pub public_key: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct PasskeyInfo {
    #[schema(value_type = String)]
    pub id: Id,
    pub name: String,
    #[schema(value_type = i64)]
    pub created_at: Timestamp,
    #[schema(value_type = Option<i64>)]
    pub last_used: Option<Timestamp>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PasskeyRegisterFinish {
    pub challenge_id: String,
    /// Gerätename für die Liste, z. B. „Handy“.
    pub name: Option<String>,
    /// `credential.response.clientDataJSON`, base64url.
    pub client_data_json: String,
    /// `credential.response.attestationObject`, base64url.
    pub attestation_object: String,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PasskeyLoginFinish {
    pub challenge_id: String,
    /// `credential.rawId`, base64url.
    pub credential_id: String,
    pub client_data_json: String,
    pub authenticator_data: String,
    /// DER-Signatur, base64url.
    pub signature: String,
}

fn fail(e: WebauthnError) -> Error {
    tracing::warn!(error = %e, "passkey rejected");
    Error::Unauthorized
}

impl Service {
    /// Setzt Origin und RP-ID aus `server.public_url`. Ohne HTTPS (außer localhost) bleiben
    /// Passkeys aus, weil Browser sie dort ohnehin nicht zulassen.
    pub fn set_public_url(&self, url: &str) {
        let rest = url.trim().trim_end_matches('/');
        let (scheme, host_port) = match rest.split_once("://") {
            Some(p) => p,
            None => return,
        };
        let host = host_port.split(':').next().unwrap_or_default();
        let local = matches!(host, "localhost" | "127.0.0.1");
        if host.is_empty() || host_port.contains('/') || !(scheme == "https" || local) {
            return;
        }
        *self.passkeys.rp.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((format!("{scheme}://{host_port}"), host.to_owned()));
    }

    fn passkey_rp(&self) -> Result<(String, String)> {
        self.passkeys
            .rp
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| Error::conflict("passkeys need an https server.public_url", None))
    }

    fn put_challenge(&self, user: Option<Id>) -> Result<(String, Vec<u8>)> {
        let mut challenge = [0u8; 32];
        getrandom::fill(&mut challenge).map_err(Error::internal)?;
        let id = random_token()?;
        let mut map = self
            .passkeys
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let t = Instant::now();
        map.retain(|_, p| p.expires > t);
        // Getrennte Grenze je Art: Das öffentliche login/begin darf Registrierungen nicht verdrängen.
        // Beim Überlauf fällt die älteste Anfrage der gleichen Art weg.
        let same = |p: &Pending| p.user.is_none() == user.is_none();
        if map.values().filter(|p| same(p)).count() >= MAX_CHALLENGES
            && let Some(oldest) = map
                .iter()
                .filter(|(_, p)| same(p))
                .min_by_key(|(_, p)| p.created)
                .map(|(k, _)| k.clone())
        {
            map.remove(&oldest);
        }
        map.insert(
            id.clone(),
            Pending {
                challenge: challenge.to_vec(),
                user,
                created: t,
                expires: t + std::time::Duration::from_secs(CHALLENGE_TTL_SECS),
            },
        );
        Ok((id, challenge.to_vec()))
    }

    /// Challenge holen und verbrauchen.
    fn take_challenge(&self, id: &str) -> Result<Pending> {
        let p = self
            .passkeys
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
            .ok_or(Error::Unauthorized)?;
        if p.expires <= Instant::now() {
            return Err(Error::Unauthorized);
        }
        Ok(p)
    }

    /// Optionen zum Registrieren eines Passkeys (eingeloggter Nutzer).
    pub fn passkey_register_begin(&self, actor: &Actor) -> Result<PasskeyOptions> {
        if !is_user(actor) {
            return Err(Error::UserOnly);
        }
        let (_, rp_id) = self.passkey_rp()?;
        let (user, existing) = self.store.read(|repo| {
            let u = repo
                .user_by_id(actor.owner_id)?
                .ok_or(Error::Unauthorized)?;
            Ok::<_, Error>((u, repo.passkeys_of(actor.owner_id)?))
        })?;
        if existing.len() >= MAX_PASSKEYS_PER_USER {
            return Err(Error::conflict("too many passkeys", None));
        }
        let (challenge_id, challenge) = self.put_challenge(Some(user.id))?;
        let exclude: Vec<_> = existing
            .iter()
            .map(|p| json!({"type": "public-key", "id": b64(&p.credential_id)}))
            .collect();
        Ok(PasskeyOptions {
            challenge_id,
            public_key: json!({
                "challenge": b64(&challenge),
                "rp": {"id": rp_id, "name": "Blossom"},
                "user": {
                    "id": b64(user.id.as_bytes()),
                    "name": user.email,
                    "displayName": user.name.clone().unwrap_or_else(|| user.email.clone()),
                },
                "pubKeyCredParams": [{"type": "public-key", "alg": -7}],
                "excludeCredentials": exclude,
                "authenticatorSelection": {"residentKey": "required", "userVerification": "required"},
                "attestation": "none",
                "timeout": 60000,
            }),
        })
    }

    pub fn passkey_register_finish(
        &self,
        actor: &Actor,
        req: &PasskeyRegisterFinish,
    ) -> Result<PasskeyInfo> {
        if !is_user(actor) {
            return Err(Error::UserOnly);
        }
        let (origin, rp_id) = self.passkey_rp()?;
        let pending = self.take_challenge(&req.challenge_id)?;
        if pending.user != Some(actor.owner_id) {
            return Err(Error::Unauthorized);
        }
        let name = req
            .name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or("Passkey");
        if name.chars().count() > 60 {
            return Err(invalid("name", "höchstens 60 Zeichen"));
        }
        let reg = webauthn::verify_registration(
            &unb64(&req.client_data_json).map_err(fail)?,
            &unb64(&req.attestation_object).map_err(fail)?,
            &pending.challenge,
            &origin,
            &rp_id,
        )
        .map_err(fail)?;
        let (id, ts) = (Id::new(), now());
        self.store
            .write(|repo| {
                repo.insert_passkey(
                    id,
                    actor.owner_id,
                    &reg.credential_id,
                    &reg.public_key,
                    reg.sign_count,
                    name,
                    ts,
                )?;
                repo.insert_audit(
                    actor.owner_id,
                    actor.client_id,
                    "passkey.register",
                    &format!("passkey:{id}"),
                    ts,
                )?;
                Ok::<_, Error>(())
            })
            .map_err(|e| match e {
                Error::Store(s) if s.is_constraint() => {
                    Error::conflict("this passkey is already registered", None)
                }
                other => other,
            })?;
        Ok(PasskeyInfo {
            id,
            name: name.to_owned(),
            created_at: ts,
            last_used: None,
        })
    }

    pub fn list_passkeys(&self, actor: &Actor) -> Result<Vec<PasskeyInfo>> {
        if !is_user(actor) {
            return Err(Error::UserOnly);
        }
        let rows = self.store.read(|repo| repo.passkeys_of(actor.owner_id))?;
        Ok(rows
            .into_iter()
            .map(|p| PasskeyInfo {
                id: p.id,
                name: p.name,
                created_at: p.created_at,
                last_used: p.last_used,
            })
            .collect())
    }

    pub fn delete_passkey(&self, actor: &Actor, id: Id) -> Result<()> {
        if !is_user(actor) {
            return Err(Error::UserOnly);
        }
        let ts = now();
        self.store.write(|repo| {
            if !repo.delete_passkey(actor.owner_id, id)? {
                return Err(Error::NotFound);
            }
            repo.insert_audit(
                actor.owner_id,
                actor.client_id,
                "passkey.delete",
                &format!("passkey:{id}"),
                ts,
            )?;
            Ok(())
        })
    }

    /// Optionen zum Anmelden (öffentlich, ohne Konto: der Browser bietet seine Passkeys an).
    pub fn passkey_login_begin(&self) -> Result<PasskeyOptions> {
        let (_, rp_id) = self.passkey_rp()?;
        let (challenge_id, challenge) = self.put_challenge(None)?;
        Ok(PasskeyOptions {
            challenge_id,
            public_key: json!({
                "challenge": b64(&challenge),
                "rpId": rp_id,
                "allowCredentials": [],
                "userVerification": "required",
                "timeout": 60000,
            }),
        })
    }

    pub fn passkey_login_finish(
        &self,
        req: &PasskeyLoginFinish,
    ) -> Result<(NewSession, SessionInfo)> {
        let (origin, rp_id) = self.passkey_rp()?;
        let pending = self.take_challenge(&req.challenge_id)?;
        if pending.user.is_some() {
            return Err(Error::Unauthorized);
        }
        let credential_id = unb64(&req.credential_id).map_err(fail)?;
        let (token, csrf, ts) = (random_token()?, random_token()?, now());
        let expires_at = ts + crate::SESSION_TTL_MS;
        let hash = hash_token(&token);
        let user = self.store.write(|repo| {
            let pk = repo
                .passkey_by_credential(&credential_id)?
                .ok_or(Error::Unauthorized)?;
            let count = webauthn::verify_assertion(
                &unb64(&req.client_data_json).map_err(fail)?,
                &unb64(&req.authenticator_data).map_err(fail)?,
                &unb64(&req.signature).map_err(fail)?,
                &pk.public_key,
                pk.sign_count,
                &pending.challenge,
                &origin,
                &rp_id,
            )
            .map_err(fail)?;
            let user = repo.user_by_id(pk.user_id)?.ok_or(Error::Unauthorized)?;
            repo.touch_passkey(pk.id, count, ts)?;
            repo.insert_session(&hash, user.id, &csrf, ts, expires_at)?;
            repo.insert_audit(
                user.id,
                None,
                "session.create_passkey",
                &format!("user:{}", user.id),
                ts,
            )?;
            Ok::<_, Error>(user)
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
