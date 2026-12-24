//! Verbindung zu einer fremden Blossom-Instanz (Business B5, Modell B, ADR 0030).
//!
//! Die eigene Instanz zeigt einen Team-Workspace der anderen an. Daten bleiben dort, es wird
//! nichts kopiert oder zwischengespeichert: Anfragen gehen mit dem gespeicherten Token durch.
//! Nur Nutzer (Web, Android) dürfen verbinden und durchreichen, nie Agenten.

use blossom_domain::{Actor, Id, Timestamp, now};
use blossom_ingest::{ForwardRequest, ForwardResponse};
use blossom_store::RemoteInstanceRow;
use chacha20poly1305::{
    ChaCha20Poly1305, Key, Nonce,
    aead::{Aead, KeyInit, Payload},
};
use serde::Serialize;

use crate::{Error, Result, Service, setup::invalid, workspaces::require_user};

const MAX_PER_USER: usize = 10;
const MAX_NAME: usize = 80;
const MAX_TOKEN: usize = 512;
const MAX_QUERY: usize = 2048;
/// Größe einer durchgereichten Anfrage (Notizen sind kurz, Uploads gehören nicht hierher).
pub const MAX_FORWARD_BODY: usize = 2 * 1024 * 1024;
const TOUCH_AFTER_MS: i64 = 10 * 60 * 1000;
const FORMAT_V1: u8 = 1;

/// Schlüssel und Betriebsart für verknüpfte Instanzen.
#[derive(Clone)]
pub struct RemoteConfig {
    pub(crate) key: [u8; 32],
    /// Erlaubt `http` und lokale Adressen. Nur für Tests, nie im Betrieb.
    pub(crate) allow_local: bool,
}

impl RemoteConfig {
    pub fn new(key: [u8; 32]) -> Self {
        Self {
            key,
            allow_local: false,
        }
    }

    pub fn allow_local_for_tests(mut self) -> Self {
        self.allow_local = true;
        self
    }
}

impl std::fmt::Debug for RemoteConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteConfig").finish_non_exhaustive()
    }
}

/// Eine eingetragene Verbindung (ohne Token).
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct RemoteInstanceInfo {
    #[schema(value_type = String)]
    pub id: Id,
    pub name: String,
    pub base_url: String,
    #[schema(value_type = i64)]
    pub created_at: Timestamp,
    #[schema(value_type = Option<i64>)]
    pub last_ok_at: Option<Timestamp>,
}

impl From<&RemoteInstanceRow> for RemoteInstanceInfo {
    fn from(r: &RemoteInstanceRow) -> Self {
        Self {
            id: r.id,
            name: r.name.clone(),
            base_url: r.base_url.clone(),
            created_at: r.created_at,
            last_ok_at: r.last_ok_at,
        }
    }
}

/// Eine durchzureichende Inhalts-Anfrage.
#[derive(Debug)]
pub struct RemoteCall {
    /// Slug oder ID des Teams auf der fremden Instanz.
    pub workspace: String,
    pub method: String,
    /// Pfad ab `/api/v1`, mit Query.
    pub path_and_query: String,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

/// Ein Team auf der fremden Instanz.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct RemoteTeam {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub role: String,
}

/// Neu eingetragene Verbindung samt den Teams, die der Token dort sieht.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct RemoteLinked {
    #[serde(flatten)]
    pub instance: RemoteInstanceInfo,
    pub teams: Vec<RemoteTeam>,
}

pub(crate) fn seal(key: &[u8; 32], aad: &[u8], token: &str) -> Result<Vec<u8>> {
    let mut nonce = [0u8; 12];
    getrandom::fill(&mut nonce).map_err(Error::internal)?;
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let ct = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: token.as_bytes(),
                aad,
            },
        )
        .map_err(|_| Error::internal("token encryption failed"))?;
    let mut out = Vec::with_capacity(1 + 12 + ct.len());
    out.push(FORMAT_V1);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    Ok(out)
}

pub(crate) fn open(key: &[u8; 32], aad: &[u8], blob: &[u8]) -> Result<String> {
    if blob.len() < 1 + 12 + 16 || blob[0] != FORMAT_V1 {
        return Err(Error::Upstream(
            "the stored token cannot be read, link the server again".into(),
        ));
    }
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let pt = cipher
        .decrypt(
            Nonce::from_slice(&blob[1..13]),
            Payload {
                msg: &blob[13..],
                aad,
            },
        )
        .map_err(|_| {
            Error::Upstream("the stored token cannot be read, link the server again".into())
        })?;
    String::from_utf8(pt).map_err(Error::internal)
}

/// Der Token gehört zu genau dieser Zeile: Nutzer und ID gehen als zusätzliche Daten ein.
pub(crate) fn aad(user: Id, id: Id) -> Vec<u8> {
    let mut v = Vec::with_capacity(32);
    v.extend_from_slice(user.as_bytes());
    v.extend_from_slice(id.as_bytes());
    v
}

/// Erlaubter Pfad ab `/api/v1`: nur Inhalte, nie Konto, Einstellungen, Clients oder Import.
const FORWARD_ROOTS: [&str; 12] = [
    "notes",
    "folders",
    "knowledge",
    "entries",
    "fields",
    "topics",
    "rules",
    "search",
    "entities",
    "graph",
    "wege",
    "maintenance",
];

fn check_path(path_and_query: &str) -> Result<()> {
    let (path, query) = match path_and_query.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (path_and_query, None),
    };
    let ok_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '.');
    let rest = path.strip_prefix('/').unwrap_or("/");
    let segments: Vec<&str> = rest.split('/').collect();
    if !path.starts_with('/')
        || !path.chars().all(ok_char)
        || segments
            .iter()
            .any(|s| s.is_empty() || *s == "." || *s == "..")
        || !FORWARD_ROOTS.contains(&segments[0])
    {
        return Err(Error::NotFound);
    }
    if let Some(q) = query
        && (q.len() > MAX_QUERY || !q.chars().all(|c| c.is_ascii_graphic() && c != '#'))
    {
        return Err(Error::NotFound);
    }
    Ok(())
}

pub(crate) fn check_slug(slug: &str) -> Result<()> {
    if slug.is_empty()
        || slug.len() > 64
        || !slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(invalid(
            "workspace",
            "ungültiger Team-Name der anderen Instanz",
        ));
    }
    Ok(())
}

/// Die Fehlertexte des HTTP-Clients gehen nicht an den Nutzer (sie könnten verraten, was die
/// Instanz intern erreichen kann); sie landen nur im Log.
pub(crate) fn upstream(e: blossom_ingest::SourceError) -> Error {
    tracing::warn!(error = %e.0, "linked server call failed");
    Error::Upstream("cannot reach the server".into())
}

/// Höchstens so viele Weiterleitungen gleichzeitig (RAM auf dem Pi, Antworten bis 32 MiB).
const MAX_IN_FLIGHT: usize = 4;

pub(crate) struct Slot<'a>(&'a std::sync::atomic::AtomicUsize);

impl<'a> Slot<'a> {
    pub(crate) fn take(counter: &'a std::sync::atomic::AtomicUsize) -> Result<Self> {
        use std::sync::atomic::Ordering::SeqCst;
        if counter.fetch_add(1, SeqCst) >= MAX_IN_FLIGHT {
            counter.fetch_sub(1, SeqCst);
            return Err(Error::Upstream(
                "too many requests to linked servers".into(),
            ));
        }
        Ok(Self(counter))
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Service {
    /// Schaltet die Verbindung zu fremden Instanzen ein. Ohne Aufruf ist sie aus.
    pub fn with_remote(mut self, config: RemoteConfig) -> Self {
        self.remote = Some(config);
        self
    }

    pub(crate) fn remote_config(&self) -> Result<&RemoteConfig> {
        self.remote.as_ref().ok_or(Error::ReadOnly)
    }

    pub(crate) fn remote_row(&self, actor: &Actor, id: Id) -> Result<RemoteInstanceRow> {
        self.store
            .read(|repo| repo.remote_instance(actor.owner_id, id))?
            .ok_or(Error::NotFound)
    }

    /// Trägt eine fremde Instanz ein. Prüft Adresse (nur https, nur öffentliche Adressen) und
    /// Token mit einem ersten Aufruf; der Token wird verschlüsselt gespeichert.
    pub fn add_remote_instance(
        &self,
        actor: &Actor,
        name: &str,
        url: &str,
        token: &str,
    ) -> Result<RemoteLinked> {
        require_user(actor)?;
        // Verbinden lässt den Server beliebige öffentliche Hosts anfragen: nur Instanz-Admins.
        if !actor.has(blossom_domain::Scope::Admin) {
            return Err(Error::Forbidden(blossom_domain::Scope::Admin));
        }
        let cfg = self.remote_config()?;
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME {
            return Err(invalid("name", "Name fehlt oder ist zu lang"));
        }
        let token = token.trim();
        if token.is_empty() || token.len() > MAX_TOKEN || token.chars().any(char::is_whitespace) {
            return Err(invalid("token", "Token fehlt oder ist ungültig"));
        }
        let base = blossom_ingest::normalize_base_url(url, cfg.allow_local)
            .map_err(|e| invalid("url", &e.0))?;
        let user = actor.owner_id;
        let existing = self.store.read(|repo| repo.remote_instances(user))?;
        if existing.len() >= MAX_PER_USER {
            return Err(Error::conflict("too many linked instances", None));
        }
        if existing.iter().any(|r| r.base_url == base) {
            return Err(Error::conflict("this server is already linked", None));
        }
        let _slot = Slot::take(&self.remote_in_flight)?;
        let teams = self.probe_remote(&base, token, cfg.allow_local)?;
        let (id, ts) = (Id::new(), now());
        let row = RemoteInstanceRow {
            id,
            user_id: user,
            name: name.to_owned(),
            base_url: base,
            token_enc: seal(&cfg.key, &aad(user, id), token)?,
            created_at: ts,
            last_ok_at: Some(ts),
        };
        self.store.write(|repo| {
            repo.insert_remote_instance(&row)?;
            repo.touch_remote_instance(id, ts)?;
            repo.insert_audit(
                user,
                actor.client_id,
                "remote.link",
                &format!("remote:{id}"),
                ts,
            )?;
            Ok::<_, Error>(())
        })?;
        Ok(RemoteLinked {
            instance: (&row).into(),
            teams,
        })
    }

    /// Fragt die Teams ab, die der Token auf der fremden Instanz sieht.
    pub(crate) fn probe_remote(
        &self,
        base: &str,
        token: &str,
        allow_local: bool,
    ) -> Result<Vec<RemoteTeam>> {
        let res = blossom_ingest::forward(
            base,
            token,
            ForwardRequest {
                method: "GET",
                path_and_query: "/workspaces",
                workspace: None,
                content_type: None,
                body: Vec::new(),
            },
            allow_local,
        )
        .map_err(upstream)?;
        match res.status {
            200 => {}
            401 | 403 => return Err(invalid("token", "Die andere Instanz lehnt den Token ab")),
            _ => return Err(Error::Upstream("the server answered with an error".into())),
        }
        #[derive(serde::Deserialize)]
        struct W {
            id: String,
            kind: String,
            name: String,
            slug: String,
            role: String,
        }
        let list: Vec<W> = serde_json::from_slice(&res.body)
            .map_err(|_| Error::Upstream("this does not look like a Blossom server".into()))?;
        Ok(list
            .into_iter()
            .filter(|w| w.kind == "team")
            .map(|w| RemoteTeam {
                id: w.id,
                name: w.name,
                slug: w.slug,
                role: w.role,
            })
            .collect())
    }

    pub fn list_remote_instances(&self, actor: &Actor) -> Result<Vec<RemoteInstanceInfo>> {
        require_user(actor)?;
        let rows = self
            .store
            .read(|repo| repo.remote_instances(actor.owner_id))?;
        Ok(rows.iter().map(Into::into).collect())
    }

    /// Löscht die Verbindung samt gespeichertem Token. Den Token auf der anderen Seite
    /// widerruft man dort; wir können ihn nicht für den Nutzer löschen.
    pub fn delete_remote_instance(&self, actor: &Actor, id: Id) -> Result<()> {
        require_user(actor)?;
        let ts = now();
        self.store.write(|repo| {
            // Freigaben für Agenten verfallen mit der Verbindung.
            if repo.remote_instance(actor.owner_id, id)?.is_none() {
                return Err(Error::NotFound);
            }
            repo.delete_remote_agent_grants_for_remote(id)?;
            if !repo.delete_remote_instance(actor.owner_id, id)? {
                return Err(Error::NotFound);
            }
            repo.insert_audit(
                actor.owner_id,
                actor.client_id,
                "remote.unlink",
                &format!("remote:{id}"),
                ts,
            )?;
            Ok(())
        })
    }

    /// Die Teams der Verbindung, frisch von der anderen Instanz.
    pub fn remote_teams(&self, actor: &Actor, id: Id) -> Result<Vec<RemoteTeam>> {
        require_user(actor)?;
        let cfg = self.remote_config()?;
        let row = self.remote_row(actor, id)?;
        let token = open(&cfg.key, &aad(row.user_id, row.id), &row.token_enc)?;
        self.probe_remote(&row.base_url, &token, cfg.allow_local)
    }

    /// Reicht eine Inhalts-Anfrage an das Team `workspace` der fremden Instanz weiter.
    /// Nichts wird gespeichert. Ein abgelehnter Token (401) wird nicht als 401 an den Client
    /// gegeben, sonst hielte er die eigene Sitzung für abgelaufen.
    pub fn remote_request(
        &self,
        actor: &Actor,
        id: Id,
        call: RemoteCall,
    ) -> Result<ForwardResponse> {
        let RemoteCall {
            workspace,
            method,
            path_and_query,
            content_type,
            body,
        } = call;
        let (workspace, method, path_and_query) = (&*workspace, &*method, &*path_and_query);
        require_user(actor)?;
        let cfg = self.remote_config()?;
        check_slug(workspace)?;
        check_path(path_and_query)?;
        if !matches!(method, "GET" | "POST" | "PUT" | "PATCH" | "DELETE") {
            return Err(Error::NotFound);
        }
        if body.len() > MAX_FORWARD_BODY {
            return Err(Error::TooLarge {
                max_bytes: MAX_FORWARD_BODY as u64,
            });
        }
        let row = self.remote_row(actor, id)?;
        let token = open(&cfg.key, &aad(row.user_id, row.id), &row.token_enc)?;
        let _slot = Slot::take(&self.remote_in_flight)?;
        let res = blossom_ingest::forward(
            &row.base_url,
            &token,
            ForwardRequest {
                method,
                path_and_query,
                workspace: Some(workspace),
                content_type: content_type.as_deref(),
                body,
            },
            cfg.allow_local,
        )
        .map_err(upstream)?;
        if res.status == 401 {
            return Err(Error::Upstream(
                "the other server rejected the token, link it again".into(),
            ));
        }
        let ts = now();
        if res.status < 500 && row.last_ok_at.is_none_or(|t| ts - t > TOUCH_AFTER_MS) {
            // Nur ein Lebenszeichen; ein Fehler hier darf die Anfrage nicht kippen.
            let _ = self.store.write(|repo| repo.touch_remote_instance(id, ts));
        }
        Ok(res)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_roundtrip_and_binding() {
        let key = [7u8; 32];
        let (u, i) = (Id::new(), Id::new());
        let blob = seal(&key, &aad(u, i), "blsm_secret").unwrap();
        assert!(!blob.windows(11).any(|w| w == b"blsm_secret"));
        assert_eq!(open(&key, &aad(u, i), &blob).unwrap(), "blsm_secret");
        // Andere Zeile, anderer Nutzer, anderer Schlüssel: nie lesbar.
        assert!(open(&key, &aad(u, Id::new()), &blob).is_err());
        assert!(open(&key, &aad(Id::new(), i), &blob).is_err());
        assert!(open(&[8u8; 32], &aad(u, i), &blob).is_err());
        // Zwei Aufrufe ergeben verschiedene Nonces.
        assert_ne!(blob, seal(&key, &aad(u, i), "blsm_secret").unwrap());
    }

    #[test]
    fn only_content_paths_pass() {
        for ok in [
            "/notes",
            "/notes?limit=10&offset=0",
            "/notes/by-path?path=a%2Fb",
            "/entries/lock",
            "/search?q=x",
        ] {
            assert!(check_path(ok).is_ok(), "{ok}");
        }
        for bad in [
            "/settings",
            "/clients",
            "/import/blossom",
            "/workspaces",
            "/session/token",
            "/notes/../settings",
            "/notes/%2e%2e/settings",
            "/notes//x",
            "notes",
            "/notes?a=b c",
            "/notes?a=1#x",
            "//evil.com/notes",
            "/notes\\x",
            "",
        ] {
            assert!(check_path(bad).is_err(), "{bad}");
        }
    }
}
