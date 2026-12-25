//! Bearer-Tokens: zufällig erzeugt, nur als SHA-256 gespeichert.
//! API-Tokens (per CLI) und später OAuth-Access-Tokens laufen über denselben Pfad.

use blossom_domain::{Actor, Id, Scope, Source, Timestamp, now};
use blossom_store::{ClientRow, NewToken};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::{Error, Result, Service, require};

const TOKEN_PREFIX: &str = "bls_";
const TOKEN_BYTES: usize = 32;
/// API-Tokens laufen nicht ab; sie werden widerrufen.
const NEVER: Timestamp = i64::MAX;
const LAST_SEEN_INTERVAL_MS: i64 = 5 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ClientKind {
    Web,
    Android,
    Agent,
}

impl ClientKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::Android => "android",
            Self::Agent => "agent",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [Self::Web, Self::Android, Self::Agent]
            .into_iter()
            .find(|k| k.as_str() == s)
    }

    fn source(self) -> Source {
        match self {
            Self::Web => Source::Web,
            Self::Android => Source::Android,
            Self::Agent => Source::Agent,
        }
    }
}

/// Verbundener Client (Spec §10 `/clients`).
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Client {
    pub id: Id,
    pub name: String,
    pub kind: ClientKind,
    pub scopes: Vec<Scope>,
    pub created_at: Timestamp,
    pub last_seen: Option<Timestamp>,
}

impl TryFrom<ClientRow> for Client {
    type Error = Error;
    fn try_from(r: ClientRow) -> Result<Self> {
        Ok(Self {
            id: r.id,
            name: r.name,
            kind: ClientKind::parse(&r.kind).ok_or_else(|| Error::internal("bad client kind"))?,
            scopes: parse_scopes(&r.scopes),
            created_at: r.created_at,
            last_seen: r.last_seen,
        })
    }
}

pub(crate) fn parse_scopes(s: &str) -> Vec<Scope> {
    s.split_whitespace().filter_map(Scope::parse).collect()
}

pub(crate) fn format_scopes(scopes: &[Scope]) -> String {
    scopes
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn random_token() -> Result<String> {
    let mut bytes = [0u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(Error::internal)?;
    Ok(format!("{TOKEN_PREFIX}{}", hex(&bytes)))
}

pub(crate) fn hash_token(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 0xf) as usize] as char);
    }
    out
}

impl Service {
    /// Legt einen Client mit dauerhaftem API-Token an (für CLI, Skripte, Agenten ohne OAuth).
    /// Das Token wird nur hier im Klartext zurückgegeben.
    pub fn create_api_token(
        &self,
        owner: Id,
        name: &str,
        kind: ClientKind,
        scopes: &[Scope],
    ) -> Result<(Client, String)> {
        let name = name.trim();
        if name.is_empty() {
            return Err(blossom_domain::ValidationError::new("name", "must not be empty").into());
        }
        if scopes.is_empty() {
            return Err(
                blossom_domain::ValidationError::new("scopes", "at least one scope").into(),
            );
        }
        let token = random_token()?;
        let hash = hash_token(&token);
        let scope_str = format_scopes(scopes);
        let ts = now();
        let client_id = Id::new();
        let oauth_id = format!("static:{client_id}");
        let row = ClientRow {
            id: client_id,
            name: name.to_owned(),
            kind: kind.as_str().to_owned(),
            scopes: scope_str.clone(),
            oauth_client_id: Some(oauth_id.clone()),
            created_at: ts,
            last_seen: None,
        };
        self.store.write(|repo| {
            repo.insert_oauth_client(&oauth_id, Some(owner), "static", name, "[]", "{}", ts)?;
            repo.insert_client(owner, &row)?;
            repo.insert_token(&NewToken {
                hash: &hash,
                owner_id: owner,
                oauth_client_id: &oauth_id,
                kind: "access",
                scopes: &scope_str,
                family_id: Id::new(),
                created_at: ts,
                expires_at: NEVER,
                resource: None,
            })?;
            repo.insert_audit(
                owner,
                Some(client_id),
                "client.create",
                &format!("client:{client_id}"),
                ts,
            )?;
            Ok::<_, Error>(())
        })?;
        Ok((Client::try_from(row)?, token))
    }

    /// Prüft ein Bearer-Token und baut daraus den `Actor`.
    pub fn authenticate(&self, token: &str) -> Result<Actor> {
        if !token.starts_with(TOKEN_PREFIX) {
            return Err(Error::Unauthorized);
        }
        let hash = hash_token(token);
        let ts = now();
        let row = self
            .store
            .read(|repo| repo.token_by_hash(&hash))?
            .ok_or(Error::Unauthorized)?;
        if row.kind != "access" || row.revoked_at.is_some() || row.expires_at <= ts {
            return Err(Error::Unauthorized);
        }
        let client = row.client.ok_or(Error::Unauthorized)?;
        let kind = ClientKind::parse(&client.kind).ok_or(Error::Unauthorized)?;
        // Nicht kritisch: ein fehlgeschlagenes last_seen-Update blockiert keinen Request.
        if client
            .last_seen
            .is_none_or(|t| t < ts - LAST_SEEN_INTERVAL_MS)
            && let Err(e) = self
                .store
                .write(|repo| repo.touch_client(client.id, ts, LAST_SEEN_INTERVAL_MS))
        {
            tracing::warn!(error = %e, "could not update client last_seen");
        }
        // Rechte gelten nur für Agenten; Nutzer (Web, Android) sind immer offen.
        let rights = if kind == ClientKind::Agent {
            self.store
                .read(|repo| crate::rights::load_rights(repo, client.id))?
                .0
        } else {
            Default::default()
        };
        Ok(Actor {
            owner_id: row.owner_id,
            client_id: Some(client.id),
            source: kind.source(),
            scopes: parse_scopes(&row.scopes),
            rights,
        })
    }

    pub fn list_clients(&self, actor: &Actor) -> Result<Vec<Client>> {
        require(actor, Scope::Admin)?;
        self.store
            .read(|repo| repo.list_clients(actor.owner_id))?
            .into_iter()
            .map(Client::try_from)
            .collect()
    }

    /// Widerruft alle Tokens eines Clients. Der Eintrag bleibt für Audit und Revisionen.
    pub fn revoke_client(&self, actor: &Actor, id: Id) -> Result<usize> {
        require(actor, Scope::Admin)?;
        self.store.write(|repo| {
            let client = repo
                .get_client(actor.owner_id, id)?
                .ok_or(Error::NotFound)?;
            // Freigaben für Teams verfallen mit der Verbindung.
            repo.set_agent_grants(id, &[], now())?;
            repo.delete_remote_agent_grants_for_client(id)?;
            // Auch die Weck-Adresse und ihr Secret verfallen.
            repo.clear_wake_hook(id)?;
            let Some(oauth_id) = client.oauth_client_id else {
                return Ok(0);
            };
            let ts = now();
            let n = repo.revoke_client_tokens(actor.owner_id, &oauth_id, ts)?;
            repo.insert_audit(
                actor.owner_id,
                actor.client_id,
                "client.revoke",
                &format!("client:{id}"),
                ts,
            )?;
            Ok(n)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_random_and_hex() {
        let a = random_token().unwrap();
        let b = random_token().unwrap();
        assert_ne!(a, b);
        assert_eq!(a.len(), TOKEN_PREFIX.len() + 64);
        assert!(
            a[TOKEN_PREFIX.len()..]
                .chars()
                .all(|c| c.is_ascii_hexdigit())
        );
    }

    #[test]
    fn scope_string_roundtrip() {
        let s = format_scopes(&[Scope::NotesRead, Scope::Admin]);
        assert_eq!(s, "notes:read admin");
        assert_eq!(parse_scopes(&s), [Scope::NotesRead, Scope::Admin]);
    }
}
