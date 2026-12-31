//! Typisierte Abfragen. Die Service-Schicht entscheidet *was* passiert
//! (Autorisierung, Versionen, Revisionen, Audit), hier steht nur *wie* es in SQL aussieht.
//! Jede Abfrage ist auf `owner_id` beschränkt.

use blossom_domain::{
    FolderPath, Id, Knowledge, KnowledgeKind, Note, NotePath, NoteSummary, Source, Timestamp,
};
use rusqlite::{Connection, OptionalExtension, Row, params, types::Type};

use crate::{Result, StoreError};

#[path = "repo_graph.rs"]
mod graph;
pub use graph::{ChunkHit, GraphNodeRow, PendingChunk, VecHit};

#[path = "repo_metrics.rs"]
mod metrics;
pub use metrics::{MetricDailyRow, MetricRow};

#[path = "repo_import.rs"]
mod import;
pub use import::{ImportJobRow, ImportMapRow};

#[path = "repo_neu.rs"]
mod neu;
pub use neu::{
    EntityBrief, EntryFilter, EntryRow, FullPlacement, NewestRow, PlacementCount, ReshapeRow,
    RuleRow, TextRow, TopicRow, Visible,
};
#[path = "repo_font.rs"]
mod font;
pub use font::FontRow;

#[path = "repo_workspace.rs"]
mod workspace;
pub use workspace::{
    InviteRow, MemberRow, MembershipRow, PasskeyRow, ProposalRow, RemoteAgentGrantRow,
    RemoteInstanceRow, WorkspaceRow,
};

#[path = "repo_threads.rs"]
mod threads;
pub use threads::{CallRow, MessageRow, ThreadAgentRow, ThreadRow, WakeHookRow};

#[path = "repo_code_graph.rs"]
mod code_graph;
pub use code_graph::CodeSymbolSearchRow;

pub struct Repo<'c> {
    pub(crate) conn: &'c Connection,
}

/// Art eines versionierten Objekts (für `revision` und `audit`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityKind {
    Note,
    Knowledge,
    Folder,
    CodeGraph,
    Settings,
    Entity,
}

impl EntityKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Knowledge => "knowledge",
            Self::Folder => "folder",
            Self::CodeGraph => "code_graph",
            Self::Settings => "settings",
            Self::Entity => "entity",
        }
    }
}

#[derive(Debug, Clone)]
pub struct RevisionRow {
    pub version: i64,
    pub snapshot: String,
    pub client_id: Option<Id>,
    pub ts: Timestamp,
}

#[derive(Debug, Clone)]
pub struct AuditRow {
    pub seq: i64,
    pub client_id: Option<Id>,
    pub action: String,
    pub target: String,
    pub ts: Timestamp,
}

#[derive(Debug, Clone)]
pub struct UserRow {
    pub id: Id,
    pub email: String,
    pub name: Option<String>,
    pub role: String,
}

#[derive(Debug, Clone)]
pub struct SessionRow {
    pub owner_id: Id,
    pub csrf: String,
    pub expires_at: Timestamp,
    pub last_seen: Option<Timestamp>,
}

#[derive(Debug, Clone)]
pub struct ClientRow {
    pub id: Id,
    pub name: String,
    pub kind: String,
    pub scopes: String,
    pub oauth_client_id: Option<String>,
    pub created_at: Timestamp,
    pub last_seen: Option<Timestamp>,
}

/// Gültigkeit wird vom Aufrufer geprüft (Ablauf, Widerruf, Art).
#[derive(Debug, Clone)]
pub struct TokenRow {
    pub owner_id: Id,
    pub oauth_client_id: String,
    pub kind: String,
    pub scopes: String,
    pub family_id: Id,
    pub expires_at: Timestamp,
    pub revoked_at: Option<Timestamp>,
    pub client: Option<ClientRow>,
}

#[derive(Debug, Clone)]
pub struct OAuthClientRow {
    pub client_id: String,
    pub registration: String,
    pub name: String,
    pub redirect_uris: String,
    pub metadata: String,
    pub secret_hash: Option<Vec<u8>>,
    pub created_at: Timestamp,
    pub updated_at: Option<Timestamp>,
}

#[derive(Debug, Clone)]
pub struct CodeRow {
    pub owner_id: Id,
    pub client_id: String,
    pub redirect_uri: String,
    pub scopes: String,
    pub code_challenge: String,
    pub resource: Option<String>,
    pub family_id: Option<Id>,
    pub expires_at: Timestamp,
    pub used_at: Option<Timestamp>,
}

#[derive(Debug, Clone)]
pub struct NewToken<'a> {
    pub hash: &'a [u8],
    pub owner_id: Id,
    pub oauth_client_id: &'a str,
    pub kind: &'a str,
    pub scopes: &'a str,
    pub family_id: Id,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
    pub resource: Option<&'a str>,
}

#[derive(Debug, Clone, Default)]
pub struct NoteFilter {
    /// Nur Notizen in diesem Ordner (mit `recursive` auch in Unterordnern).
    pub folder: Option<FolderPath>,
    pub recursive: bool,
    pub tag: Option<String>,
    pub include_deleted: bool,
    pub limit: u32,
    pub offset: u32,
}

#[derive(Debug, Clone, Default)]
pub struct KnowledgeFilter {
    pub kind: Option<KnowledgeKind>,
    pub scope: Option<String>,
    pub include_deleted: bool,
    pub limit: u32,
    pub offset: u32,
}

fn id_at(row: &Row<'_>, idx: usize) -> rusqlite::Result<Id> {
    let bytes: Vec<u8> = row.get(idx)?;
    Id::from_slice(&bytes).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(idx, Type::Blob, "invalid uuid length".into())
    })
}

fn opt_id_at(row: &Row<'_>, idx: usize) -> rusqlite::Result<Option<Id>> {
    let bytes: Option<Vec<u8>> = row.get(idx)?;
    bytes.map(|_| id_at(row, idx)).transpose()
}

fn conv_err(idx: usize, msg: String) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(idx, Type::Text, msg.into())
}

fn blob(id: &Id) -> &[u8] {
    id.as_bytes()
}

fn opt_blob(id: &Option<Id>) -> Option<&[u8]> {
    id.as_ref().map(|i| &i.as_bytes()[..])
}

fn client_from_row(r: &Row<'_>) -> rusqlite::Result<ClientRow> {
    Ok(ClientRow {
        id: id_at(r, 0)?,
        name: r.get(1)?,
        kind: r.get(2)?,
        scopes: r.get(3)?,
        oauth_client_id: r.get(4)?,
        created_at: r.get(5)?,
        last_seen: r.get(6)?,
    })
}

const NOTE_COLS: &str =
    "id, path, title, body_md, source, created_by, created_at, updated_at, deleted_at, version";

fn note_from_row(row: &Row<'_>) -> rusqlite::Result<Note> {
    let path: String = row.get(1)?;
    let source: String = row.get(4)?;
    Ok(Note {
        id: id_at(row, 0)?,
        path: NotePath::parse(&path).map_err(|e| conv_err(1, e.to_string()))?,
        title: row.get(2)?,
        body_md: row.get(3)?,
        tags: Vec::new(),
        source: Source::parse(&source).ok_or_else(|| conv_err(4, source))?,
        created_by: opt_id_at(row, 5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
        deleted_at: row.get(8)?,
        version: row.get(9)?,
    })
}

const KNOWLEDGE_COLS: &str = "id, content, kind, scope, confidence, source_ref, created_by, \
     created_at, updated_at, valid_from, valid_to, deleted_at, version";

fn knowledge_from_row(row: &Row<'_>) -> rusqlite::Result<Knowledge> {
    let kind: String = row.get(2)?;
    Ok(Knowledge {
        id: id_at(row, 0)?,
        content: row.get(1)?,
        kind: KnowledgeKind::parse(&kind).ok_or_else(|| conv_err(2, kind))?,
        scope: row.get(3)?,
        confidence: row.get(4)?,
        source_ref: row.get(5)?,
        created_by: opt_id_at(row, 6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
        valid_from: row.get(9)?,
        valid_to: row.get(10)?,
        deleted_at: row.get(11)?,
        version: row.get(12)?,
    })
}

/// Escaped `%`, `_` und `\` für `LIKE … ESCAPE '\'`.
fn like_prefix(prefix: &str) -> String {
    let mut out = String::with_capacity(prefix.len() + 1);
    for c in prefix.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    out
}

impl Repo<'_> {
    // ---- user ---------------------------------------------------------------

    pub fn user_by_email(&self, email: &str) -> Result<Option<UserRow>> {
        self.user_where("email = ?1", email)
    }

    pub fn user_by_google_sub(&self, sub: &str) -> Result<Option<UserRow>> {
        self.user_by_identity("google", sub)
    }

    pub fn user_by_id(&self, id: Id) -> Result<Option<UserRow>> {
        self.user_where("id = ?1", &id.as_bytes()[..])
    }

    fn user_where(&self, cond: &str, arg: impl rusqlite::ToSql) -> Result<Option<UserRow>> {
        let sql = format!("SELECT id, email, name, role FROM user WHERE {cond}");
        Ok(self
            .conn
            .query_row(&sql, [arg], |r| {
                Ok(UserRow {
                    id: id_at(r, 0)?,
                    email: r.get(1)?,
                    name: r.get(2)?,
                    role: r.get(3)?,
                })
            })
            .optional()?)
    }

    pub fn set_user_google(&self, id: Id, sub: &str, name: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE user SET name = COALESCE(?2, name) WHERE id = ?1",
            params![blob(&id), name],
        )?;
        let email: String =
            self.conn
                .query_row("SELECT email FROM user WHERE id = ?1", [blob(&id)], |r| {
                    r.get(0)
                })?;
        self.link_identity(id, "google", sub, Some(&email), true, blossom_domain::now())?;
        Ok(())
    }

    // ---- web session --------------------------------------------------------

    pub fn insert_session(
        &self,
        hash: &[u8],
        owner: Id,
        csrf: &str,
        now: Timestamp,
        expires_at: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO web_session (token_hash, owner_id, csrf, created_at, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![hash, blob(&owner), csrf, now, expires_at],
        )?;
        // Abgelaufene Sessions bei Gelegenheit entfernen (kein Hintergrund-Job nötig).
        self.conn
            .execute("DELETE FROM web_session WHERE expires_at < ?1", [now])?;
        Ok(())
    }

    pub fn session_by_hash(&self, hash: &[u8]) -> Result<Option<SessionRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT owner_id, csrf, expires_at, last_seen FROM web_session WHERE token_hash = ?1",
                [hash],
                |r| {
                    Ok(SessionRow {
                        owner_id: id_at(r, 0)?,
                        csrf: r.get(1)?,
                        expires_at: r.get(2)?,
                        last_seen: r.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn touch_session(&self, hash: &[u8], now: Timestamp) -> Result<()> {
        self.conn.execute(
            "UPDATE web_session SET last_seen = ?2 WHERE token_hash = ?1",
            params![hash, now],
        )?;
        Ok(())
    }

    pub fn delete_session(&self, hash: &[u8]) -> Result<bool> {
        Ok(self
            .conn
            .execute("DELETE FROM web_session WHERE token_hash = ?1", [hash])?
            == 1)
    }

    pub fn oauth_client_exists(&self, client_id: &str) -> Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM oauth_client WHERE client_id = ?1",
                [client_id],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    pub fn client_by_oauth(&self, owner: Id, oauth_client_id: &str) -> Result<Option<ClientRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, name, kind, scopes, oauth_client_id, created_at, last_seen
                 FROM client WHERE owner_id = ?1 AND oauth_client_id = ?2",
                params![blob(&owner), oauth_client_id],
                client_from_row,
            )
            .optional()?)
    }

    pub fn user_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM user", [], |r| r.get(0))?)
    }

    pub fn credential_hash(&self, user: Id, kind: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT hash FROM credential WHERE user_id = ?1 AND kind = ?2",
                params![blob(&user), kind],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn credential_exists(&self, kind: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM credential WHERE kind = ?1)",
            [kind],
            |r| r.get(0),
        )?)
    }

    pub fn set_credential(&self, user: Id, kind: &str, hash: &str, now: Timestamp) -> Result<()> {
        self.conn.execute(
            "INSERT INTO credential (user_id, kind, hash, created_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (user_id, kind) DO UPDATE SET hash = excluded.hash, created_at = excluded.created_at",
            params![blob(&user), kind, hash, now],
        )?;
        Ok(())
    }

    pub fn instance_setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM instance_setting WHERE key = ?1",
                [key],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn set_instance_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO instance_setting (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn insert_user(&self, id: Id, email: &str, role: &str, now: Timestamp) -> Result<()> {
        // Doppelte Einträge verhindert der UNIQUE-Index auf email.
        self.conn.execute(
            "INSERT INTO user (id, email, role, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![blob(&id), email, role, now],
        )?;
        // Jeder Nutzer bekommt seinen persönlichen Workspace (ADR 0021).
        self.insert_personal_workspace(id, email, now)
    }

    // ---- client / oauth -----------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    pub fn insert_oauth_client(
        &self,
        client_id: &str,
        owner: Option<Id>,
        registration: &str,
        name: &str,
        redirect_uris: &str,
        metadata: &str,
        now: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO oauth_client (client_id, owner_id, registration, name, redirect_uris, metadata, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![client_id, opt_blob(&owner), registration, name, redirect_uris, metadata, now],
        )?;
        Ok(())
    }

    /// Gespeicherte Rechte als JSON mit Version und Zeit; `None` = nie gesetzt (offen).
    pub fn get_client_rights(&self, client: Id) -> Result<Option<(String, i64, Timestamp)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT rights, version, updated_at FROM client_right WHERE client_id = ?1",
                [blob(&client)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?)
    }

    pub fn put_client_rights(
        &self,
        owner: Id,
        client: Id,
        rights: &str,
        version: i64,
        ts: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO client_right (client_id, owner_id, rights, version, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (client_id) DO UPDATE
             SET rights = ?3, version = ?4, updated_at = ?5",
            params![blob(&client), blob(&owner), rights, version, ts],
        )?;
        Ok(())
    }

    pub fn get_default_rights(&self, owner: Id) -> Result<Option<(String, i64, Timestamp)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT rights, version, updated_at FROM default_right WHERE owner_id = ?1",
                [blob(&owner)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?)
    }

    pub fn put_default_rights(
        &self,
        owner: Id,
        rights: &str,
        version: i64,
        ts: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO default_right (owner_id, rights, version, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (owner_id) DO UPDATE
             SET rights = ?2, version = ?3, updated_at = ?4",
            params![blob(&owner), rights, version, ts],
        )?;
        Ok(())
    }

    /// Sperre setzen (`true`) oder aufheben; liefert, ob sich etwas geändert hat.
    pub fn set_entry_lock(
        &self,
        owner: Id,
        kind: &str,
        entry: Id,
        locked: bool,
        ts: Timestamp,
    ) -> Result<bool> {
        let n = if locked {
            self.conn.execute(
                "INSERT OR IGNORE INTO entry_lock (kind, entry_id, owner_id, locked_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![kind, blob(&entry), blob(&owner), ts],
            )?
        } else {
            self.conn.execute(
                "DELETE FROM entry_lock WHERE kind = ?1 AND entry_id = ?2 AND owner_id = ?3",
                params![kind, blob(&entry), blob(&owner)],
            )?
        };
        Ok(n > 0)
    }

    pub fn is_entry_locked(&self, owner: Id, kind: &str, entry: Id) -> Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM entry_lock WHERE kind = ?1 AND entry_id = ?2 AND owner_id = ?3",
                params![kind, blob(&entry), blob(&owner)],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// Welche der Einträge (Art, ID) gesperrt sind.
    pub fn locked_among(&self, owner: Id, entries: &[(&str, Id)]) -> Result<Vec<(String, Id)>> {
        let mut out = Vec::new();
        for (kind, id) in entries {
            if self.is_entry_locked(owner, kind, *id)? {
                out.push(((*kind).to_owned(), *id));
            }
        }
        Ok(out)
    }

    pub fn insert_client(&self, owner: Id, c: &ClientRow) -> Result<()> {
        self.conn.execute(
            "INSERT INTO client (id, owner_id, name, kind, scopes, created_at, last_seen, oauth_client_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                blob(&c.id),
                blob(&owner),
                c.name,
                c.kind,
                c.scopes,
                c.created_at,
                c.last_seen,
                c.oauth_client_id
            ],
        )?;
        if c.kind == "agent" {
            // Ein neuer Agent startet mit einer Kopie der Vorlage (S1b).
            self.conn.execute(
                "INSERT OR IGNORE INTO client_right (client_id, owner_id, rights, version, updated_at)
                 SELECT ?1, owner_id, rights, 1, ?3 FROM default_right WHERE owner_id = ?2",
                params![blob(&c.id), blob(&owner), c.created_at],
            )?;
        }
        Ok(())
    }

    pub fn list_clients(&self, owner: Id) -> Result<Vec<ClientRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, kind, scopes, oauth_client_id, created_at, last_seen
             FROM client WHERE owner_id = ?1 ORDER BY created_at",
        )?;
        let rows = stmt.query_map([blob(&owner)], client_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_client(&self, owner: Id, id: Id) -> Result<Option<ClientRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, name, kind, scopes, oauth_client_id, created_at, last_seen
                 FROM client WHERE owner_id = ?1 AND id = ?2",
                params![blob(&owner), blob(&id)],
                client_from_row,
            )
            .optional()?)
    }

    /// Setzt `last_seen`, aber höchstens einmal pro `min_interval` ms (spart Schreibzugriffe).
    pub fn touch_client(&self, id: Id, now: Timestamp, min_interval: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE client SET last_seen = ?2
             WHERE id = ?1 AND (last_seen IS NULL OR last_seen < ?3)",
            params![blob(&id), now, now - min_interval],
        )?;
        Ok(())
    }

    pub fn insert_token(&self, t: &NewToken<'_>) -> Result<()> {
        self.conn.execute(
            "INSERT INTO oauth_token (token_hash, owner_id, client_id, kind, scopes, family_id,
                                      created_at, expires_at, resource)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                t.hash,
                blob(&t.owner_id),
                t.oauth_client_id,
                t.kind,
                t.scopes,
                blob(&t.family_id),
                t.created_at,
                t.expires_at,
                t.resource
            ],
        )?;
        Ok(())
    }

    pub fn token_by_hash(&self, hash: &[u8]) -> Result<Option<TokenRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT t.owner_id, t.client_id, t.kind, t.scopes, t.family_id, t.expires_at,
                        t.revoked_at,
                        c.id, c.name, c.kind, c.scopes, c.oauth_client_id, c.created_at, c.last_seen
                 FROM oauth_token t
                 LEFT JOIN client c ON c.owner_id = t.owner_id AND c.oauth_client_id = t.client_id
                 WHERE t.token_hash = ?1",
                [hash],
                |r| {
                    let client = match r.get::<_, Option<Vec<u8>>>(7)? {
                        Some(_) => Some(ClientRow {
                            id: id_at(r, 7)?,
                            name: r.get(8)?,
                            kind: r.get(9)?,
                            scopes: r.get(10)?,
                            oauth_client_id: r.get(11)?,
                            created_at: r.get(12)?,
                            last_seen: r.get(13)?,
                        }),
                        None => None,
                    };
                    Ok(TokenRow {
                        owner_id: id_at(r, 0)?,
                        oauth_client_id: r.get(1)?,
                        kind: r.get(2)?,
                        scopes: r.get(3)?,
                        family_id: id_at(r, 4)?,
                        expires_at: r.get(5)?,
                        revoked_at: r.get(6)?,
                        client,
                    })
                },
            )
            .optional()?)
    }

    pub fn get_oauth_client(&self, client_id: &str) -> Result<Option<OAuthClientRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT client_id, registration, name, redirect_uris, metadata, secret_hash,
                        created_at, updated_at
                 FROM oauth_client WHERE client_id = ?1",
                [client_id],
                |r| {
                    Ok(OAuthClientRow {
                        client_id: r.get(0)?,
                        registration: r.get(1)?,
                        name: r.get(2)?,
                        redirect_uris: r.get(3)?,
                        metadata: r.get(4)?,
                        secret_hash: r.get(5)?,
                        created_at: r.get(6)?,
                        updated_at: r.get(7)?,
                    })
                },
            )
            .optional()?)
    }

    /// Legt einen dynamisch registrierten oder per Metadaten-Dokument bekannten Client an
    /// bzw. aktualisiert ihn.
    pub fn upsert_oauth_client(&self, c: &OAuthClientRow) -> Result<()> {
        self.conn.execute(
            "INSERT INTO oauth_client (client_id, registration, name, redirect_uris, metadata,
                                       secret_hash, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (client_id) DO UPDATE SET
                name = excluded.name, redirect_uris = excluded.redirect_uris,
                metadata = excluded.metadata, updated_at = excluded.updated_at",
            params![
                c.client_id,
                c.registration,
                c.name,
                c.redirect_uris,
                c.metadata,
                c.secret_hash,
                c.created_at,
                c.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn count_oauth_clients(&self, registration: &str) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT count(*) FROM oauth_client WHERE registration = ?1",
            [registration],
            |r| r.get(0),
        )?)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_code(
        &self,
        hash: &[u8],
        owner: Id,
        client_id: &str,
        redirect_uri: &str,
        scopes: &str,
        challenge: &str,
        resource: Option<&str>,
        family: Id,
        expires_at: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO oauth_code (code_hash, owner_id, client_id, redirect_uri, scopes,
                                     code_challenge, resource, family_id, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                hash,
                blob(&owner),
                client_id,
                redirect_uri,
                scopes,
                challenge,
                resource,
                blob(&family),
                expires_at
            ],
        )?;
        Ok(())
    }

    /// Liest einen Code und markiert ihn als benutzt (auch wenn er schon benutzt war).
    pub fn take_code(&self, hash: &[u8], now: Timestamp) -> Result<Option<CodeRow>> {
        let row = self
            .conn
            .query_row(
                "SELECT owner_id, client_id, redirect_uri, scopes, code_challenge, resource,
                        family_id, expires_at, used_at
                 FROM oauth_code WHERE code_hash = ?1",
                [hash],
                |r| {
                    Ok(CodeRow {
                        owner_id: id_at(r, 0)?,
                        client_id: r.get(1)?,
                        redirect_uri: r.get(2)?,
                        scopes: r.get(3)?,
                        code_challenge: r.get(4)?,
                        resource: r.get(5)?,
                        family_id: opt_id_at(r, 6)?,
                        expires_at: r.get(7)?,
                        used_at: r.get(8)?,
                    })
                },
            )
            .optional()?;
        if row.as_ref().is_some_and(|r| r.used_at.is_none()) {
            self.conn.execute(
                "UPDATE oauth_code SET used_at = ?2 WHERE code_hash = ?1",
                params![hash, now],
            )?;
        }
        // Abgelaufene Codes bei Gelegenheit entfernen.
        self.conn.execute(
            "DELETE FROM oauth_code WHERE expires_at < ?1",
            [now - 24 * 60 * 60 * 1000],
        )?;
        Ok(row)
    }

    pub fn revoke_token(&self, hash: &[u8], now: Timestamp) -> Result<bool> {
        Ok(self.conn.execute(
            "UPDATE oauth_token SET revoked_at = ?2 WHERE token_hash = ?1 AND revoked_at IS NULL",
            params![hash, now],
        )? == 1)
    }

    pub fn revoke_family(&self, family: Id, now: Timestamp) -> Result<usize> {
        Ok(self.conn.execute(
            "UPDATE oauth_token SET revoked_at = ?2 WHERE family_id = ?1 AND revoked_at IS NULL",
            params![blob(&family), now],
        )?)
    }

    pub fn update_client_scopes(&self, id: Id, scopes: &str, name: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE client SET scopes = ?2, name = ?3 WHERE id = ?1",
            params![blob(&id), scopes, name],
        )?;
        Ok(())
    }

    /// Widerruft alle noch gültigen Tokens eines OAuth-Clients für diesen Nutzer.
    pub fn revoke_client_tokens(
        &self,
        owner: Id,
        oauth_client_id: &str,
        now: Timestamp,
    ) -> Result<usize> {
        Ok(self.conn.execute(
            "UPDATE oauth_token SET revoked_at = ?3
             WHERE owner_id = ?1 AND client_id = ?2 AND revoked_at IS NULL",
            params![blob(&owner), oauth_client_id, now],
        )?)
    }

    // ---- note ---------------------------------------------------------------

    pub fn insert_note(&self, owner: Id, note: &Note) -> Result<()> {
        self.conn.execute(
            "INSERT INTO note (id, owner_id, path, title, body_md, source, created_by,
                               created_at, updated_at, deleted_at, version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                blob(&note.id),
                blob(&owner),
                note.path.as_str(),
                note.title,
                note.body_md,
                note.source.as_str(),
                opt_blob(&note.created_by),
                note.created_at,
                note.updated_at,
                note.deleted_at,
                note.version,
            ],
        )?;
        self.set_note_tags(owner, note.id, &note.tags)
    }

    /// Schreibt alle veränderlichen Felder. Die Versionsprüfung macht der Aufrufer.
    pub fn update_note(&self, owner: Id, note: &Note) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE note SET path = ?3, title = ?4, body_md = ?5, updated_at = ?6,
                             deleted_at = ?7, version = ?8
             WHERE id = ?1 AND owner_id = ?2",
            params![
                blob(&note.id),
                blob(&owner),
                note.path.as_str(),
                note.title,
                note.body_md,
                note.updated_at,
                note.deleted_at,
                note.version,
            ],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound);
        }
        self.set_note_tags(owner, note.id, &note.tags)
    }

    /// Notiz inkl. gelöschter.
    pub fn get_note(&self, owner: Id, id: Id) -> Result<Option<Note>> {
        let sql = format!("SELECT {NOTE_COLS} FROM note WHERE id = ?1 AND owner_id = ?2");
        let note = self
            .conn
            .query_row(&sql, params![blob(&id), blob(&owner)], note_from_row)
            .optional()?;
        note.map(|n| self.with_tags(n)).transpose()
    }

    /// Lebende Notiz unter diesem Pfad.
    pub fn note_by_path(&self, owner: Id, path: &NotePath) -> Result<Option<Note>> {
        let sql = format!(
            "SELECT {NOTE_COLS} FROM note
             WHERE owner_id = ?1 AND path = ?2 AND deleted_at IS NULL"
        );
        let note = self
            .conn
            .query_row(&sql, params![blob(&owner), path.as_str()], note_from_row)
            .optional()?;
        note.map(|n| self.with_tags(n)).transpose()
    }

    pub fn note_path_taken(&self, owner: Id, path: &NotePath, except: Option<Id>) -> Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM note WHERE owner_id = ?1 AND path = ?2 AND deleted_at IS NULL
                   AND (?3 IS NULL OR id <> ?3)",
                params![blob(&owner), path.as_str(), opt_blob(&except)],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    pub fn list_notes(&self, owner: Id, f: &NoteFilter) -> Result<Vec<NoteSummary>> {
        let mut sql = String::from(
            "SELECT n.id, n.path, n.title, n.source, n.updated_at, n.deleted_at, n.version
             FROM note n WHERE n.owner_id = ?1",
        );
        let mut args: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(owner.as_bytes().to_vec())];
        if !f.include_deleted {
            sql.push_str(" AND n.deleted_at IS NULL");
        }
        if let Some(folder) = &f.folder {
            let prefix = folder.prefix();
            if !prefix.is_empty() {
                args.push(Box::new(like_prefix(&prefix)));
                sql.push_str(&format!(" AND n.path LIKE ?{} ESCAPE '\\'", args.len()));
            }
            if !f.recursive {
                // Direkt im Ordner: nach dem Präfix kein weiterer Slash.
                args.push(Box::new(prefix.chars().count() as i64 + 1));
                sql.push_str(&format!(
                    " AND instr(substr(n.path, ?{}), '/') = 0",
                    args.len()
                ));
            }
        }
        if let Some(tag) = &f.tag {
            args.push(Box::new(tag.clone()));
            sql.push_str(&format!(
                " AND EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON t.id = nt.tag_id
                              WHERE nt.note_id = n.id AND t.name = ?{})",
                args.len()
            ));
        }
        args.push(Box::new(f.limit as i64));
        args.push(Box::new(f.offset as i64));
        sql.push_str(&format!(
            " ORDER BY n.path LIMIT ?{} OFFSET ?{}",
            args.len() - 1,
            args.len()
        ));

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), |r| {
            let path: String = r.get(1)?;
            let source: String = r.get(3)?;
            Ok(NoteSummary {
                id: id_at(r, 0)?,
                path: NotePath::parse(&path).map_err(|e| conv_err(1, e.to_string()))?,
                title: r.get(2)?,
                tags: Vec::new(),
                source: Source::parse(&source).ok_or_else(|| conv_err(3, source))?,
                updated_at: r.get(4)?,
                deleted_at: r.get(5)?,
                version: r.get(6)?,
            })
        })?;
        let mut out = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        for s in &mut out {
            s.tags = self.note_tags(s.id)?;
        }
        Ok(out)
    }

    /// Pfade aller lebenden Notizen (für den Ordnerbaum).
    pub fn live_note_paths(&self, owner: Id) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path FROM note WHERE owner_id = ?1 AND deleted_at IS NULL")?;
        let rows = stmt.query_map([blob(&owner)], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn with_tags(&self, mut note: Note) -> Result<Note> {
        note.tags = self.note_tags(note.id)?;
        Ok(note)
    }

    fn note_tags(&self, note: Id) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.name FROM note_tag nt JOIN tag t ON t.id = nt.tag_id
             WHERE nt.note_id = ?1 ORDER BY t.name",
        )?;
        let rows = stmt.query_map([blob(&note)], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn set_note_tags(&self, owner: Id, note: Id, tags: &[String]) -> Result<()> {
        self.conn
            .execute("DELETE FROM note_tag WHERE note_id = ?1", [blob(&note)])?;
        for name in tags {
            self.conn.execute(
                "INSERT INTO tag (id, owner_id, name) VALUES (?1, ?2, ?3)
                 ON CONFLICT (owner_id, name) DO NOTHING",
                params![blob(&Id::new()), blob(&owner), name],
            )?;
            self.conn.execute(
                "INSERT INTO note_tag (owner_id, note_id, tag_id)
                 SELECT ?1, ?2, id FROM tag WHERE owner_id = ?1 AND name = ?3",
                params![blob(&owner), blob(&note), name],
            )?;
        }
        Ok(())
    }

    // ---- folder -------------------------------------------------------------

    pub fn insert_folder(
        &self,
        owner: Id,
        id: Id,
        path: &FolderPath,
        now: Timestamp,
    ) -> Result<bool> {
        let n = self.conn.execute(
            "INSERT INTO folder (id, owner_id, path, created_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (owner_id, path) DO NOTHING",
            params![blob(&id), blob(&owner), path.as_str(), now],
        )?;
        Ok(n == 1)
    }

    pub fn delete_folder(&self, owner: Id, path: &FolderPath) -> Result<bool> {
        let n = self.conn.execute(
            "DELETE FROM folder WHERE owner_id = ?1 AND path = ?2",
            params![blob(&owner), path.as_str()],
        )?;
        Ok(n == 1)
    }

    pub fn folder_paths(&self, owner: Id) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path FROM folder WHERE owner_id = ?1")?;
        let rows = stmt.query_map([blob(&owner)], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- knowledge ----------------------------------------------------------

    pub fn insert_knowledge(&self, owner: Id, k: &Knowledge) -> Result<()> {
        self.conn.execute(
            "INSERT INTO knowledge (id, owner_id, content, kind, scope, confidence, source_ref,
                                    created_by, created_at, updated_at, valid_from, valid_to,
                                    deleted_at, version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                blob(&k.id),
                blob(&owner),
                k.content,
                k.kind.as_str(),
                k.scope,
                k.confidence,
                k.source_ref,
                opt_blob(&k.created_by),
                k.created_at,
                k.updated_at,
                k.valid_from,
                k.valid_to,
                k.deleted_at,
                k.version,
            ],
        )?;
        Ok(())
    }

    pub fn update_knowledge(&self, owner: Id, k: &Knowledge) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE knowledge SET content = ?3, kind = ?4, scope = ?5, confidence = ?6,
                    source_ref = ?7, updated_at = ?8, valid_from = ?9, valid_to = ?10,
                    deleted_at = ?11, version = ?12
             WHERE id = ?1 AND owner_id = ?2",
            params![
                blob(&k.id),
                blob(&owner),
                k.content,
                k.kind.as_str(),
                k.scope,
                k.confidence,
                k.source_ref,
                k.updated_at,
                k.valid_from,
                k.valid_to,
                k.deleted_at,
                k.version,
            ],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    pub fn get_knowledge(&self, owner: Id, id: Id) -> Result<Option<Knowledge>> {
        let sql = format!("SELECT {KNOWLEDGE_COLS} FROM knowledge WHERE id = ?1 AND owner_id = ?2");
        Ok(self
            .conn
            .query_row(&sql, params![blob(&id), blob(&owner)], knowledge_from_row)
            .optional()?)
    }

    pub fn list_knowledge(&self, owner: Id, f: &KnowledgeFilter) -> Result<Vec<Knowledge>> {
        let sql = format!(
            "SELECT {KNOWLEDGE_COLS} FROM knowledge
             WHERE owner_id = ?1
               AND (?2 OR deleted_at IS NULL)
               AND (?3 IS NULL OR kind = ?3)
               AND (?4 IS NULL OR scope = ?4)
             ORDER BY updated_at DESC, id DESC
             LIMIT ?5 OFFSET ?6"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(
            params![
                blob(&owner),
                f.include_deleted,
                f.kind.map(KnowledgeKind::as_str),
                f.scope,
                f.limit,
                f.offset
            ],
            knowledge_from_row,
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Gültige Wissenseinträge, die mindestens eine der angegebenen Entitäten erwähnen,
    /// samt Namen der gemeinsamen Entitäten.
    pub fn valid_knowledge_by_entities(
        &self,
        owner: Id,
        entity_ids: &[Id],
        exclude: &[Id],
        now: Timestamp,
    ) -> Result<Vec<(Knowledge, Vec<String>)>> {
        if entity_ids.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders: Vec<String> =
            (3..3 + entity_ids.len()).map(|i| format!("?{i}")).collect();
        let sql = format!(
            "SELECT k.id, k.content, k.kind, k.scope, k.confidence, k.source_ref, k.created_by,
                    k.created_at, k.updated_at, k.valid_from, k.valid_to, k.deleted_at, k.version,
                    ent.name
             FROM edge e
             JOIN entity ent ON ent.id = e.dst_id AND ent.owner_id = ?1 AND ent.deleted_at IS NULL
             JOIN knowledge k ON k.id = e.src_id AND k.owner_id = ?1
             WHERE e.owner_id = ?1
               AND e.src_kind = 'knowledge'
               AND e.dst_kind = 'entity'
               AND e.relation = 'mentions'
               AND e.dst_id IN ({})
               AND k.deleted_at IS NULL
               AND (k.valid_from IS NULL OR k.valid_from <= ?2)
               AND (k.valid_to IS NULL OR k.valid_to > ?2)
             ORDER BY k.updated_at DESC, k.id DESC",
            placeholders.join(", ")
        );
        let mut args: Vec<Box<dyn rusqlite::ToSql>> = Vec::with_capacity(2 + entity_ids.len());
        args.push(Box::new(owner.as_bytes().to_vec()));
        args.push(Box::new(now));
        for id in entity_ids {
            args.push(Box::new(id.as_bytes().to_vec()));
        }
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), |r| {
            let k = knowledge_from_row(r)?;
            let ent_name: String = r.get(13)?;
            Ok((k, ent_name))
        })?;
        let mut index: std::collections::HashMap<Id, usize> = std::collections::HashMap::new();
        let mut out: Vec<(Knowledge, Vec<String>)> = Vec::new();
        for row in rows {
            let (k, ent_name) = row?;
            if exclude.contains(&k.id) {
                continue;
            }
            if let Some(&pos) = index.get(&k.id) {
                if !out[pos].1.contains(&ent_name) {
                    out[pos].1.push(ent_name);
                }
            } else {
                index.insert(k.id, out.len());
                out.push((k, vec![ent_name]));
            }
        }
        Ok(out)
    }

    /// Abgelaufenes Agent-Wissen im Zeitfenster `[since, now]`, neueste zuerst, samt Gesamtanzahl.
    pub fn expired_knowledge(
        &self,
        owner: Id,
        now: Timestamp,
        since: Timestamp,
        limit: usize,
    ) -> Result<(Vec<Knowledge>, usize)> {
        let total: i64 = self.conn.query_row(
            "SELECT count(*) FROM knowledge
             WHERE owner_id = ?1
               AND deleted_at IS NULL
               AND valid_to IS NOT NULL
               AND valid_to <= ?2
               AND valid_to >= ?3",
            params![blob(&owner), now, since],
            |r| r.get(0),
        )?;
        let sql = format!(
            "SELECT {KNOWLEDGE_COLS} FROM knowledge
             WHERE owner_id = ?1
               AND deleted_at IS NULL
               AND valid_to IS NOT NULL
               AND valid_to <= ?2
               AND valid_to >= ?3
             ORDER BY valid_to DESC, id DESC
             LIMIT ?4"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map(
                params![blob(&owner), now, since, limit as i64],
                knowledge_from_row,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((rows, total.max(0) as usize))
    }

    // ---- revision / audit ---------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    pub fn insert_revision(
        &self,
        owner: Id,
        kind: EntityKind,
        entity: Id,
        version: i64,
        snapshot: &str,
        client: Option<Id>,
        ts: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO revision (id, owner_id, entity_kind, entity_id, version, snapshot, client_id, ts)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                blob(&Id::new()),
                blob(&owner),
                kind.as_str(),
                blob(&entity),
                version,
                snapshot,
                opt_blob(&client),
                ts
            ],
        )?;
        Ok(())
    }

    pub fn list_revisions(
        &self,
        owner: Id,
        kind: EntityKind,
        entity: Id,
    ) -> Result<Vec<RevisionRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT version, snapshot, client_id, ts FROM revision
             WHERE owner_id = ?1 AND entity_kind = ?2 AND entity_id = ?3
             ORDER BY version DESC",
        )?;
        let rows = stmt.query_map(params![blob(&owner), kind.as_str(), blob(&entity)], |r| {
            Ok(RevisionRow {
                version: r.get(0)?,
                snapshot: r.get(1)?,
                client_id: opt_id_at(r, 2)?,
                ts: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_revision(
        &self,
        owner: Id,
        kind: EntityKind,
        entity: Id,
        version: i64,
    ) -> Result<Option<RevisionRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT version, snapshot, client_id, ts FROM revision
                 WHERE owner_id = ?1 AND entity_kind = ?2 AND entity_id = ?3 AND version = ?4",
                params![blob(&owner), kind.as_str(), blob(&entity), version],
                |r| {
                    Ok(RevisionRow {
                        version: r.get(0)?,
                        snapshot: r.get(1)?,
                        client_id: opt_id_at(r, 2)?,
                        ts: r.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn insert_audit(
        &self,
        owner: Id,
        client: Option<Id>,
        action: &str,
        target: &str,
        ts: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO audit (owner_id, client_id, action, target, ts) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![blob(&owner), opt_blob(&client), action, target, ts],
        )?;
        Ok(())
    }

    /// Neueste zuerst; `before` ist die `seq` des letzten Eintrags der vorigen Seite.
    pub fn list_audit(&self, owner: Id, before: Option<i64>, limit: u32) -> Result<Vec<AuditRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT seq, client_id, action, target, ts FROM audit
             WHERE owner_id = ?1 AND (?2 IS NULL OR seq < ?2)
             ORDER BY seq DESC LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![blob(&owner), before, limit], |r| {
            Ok(AuditRow {
                seq: r.get(0)?,
                client_id: opt_id_at(r, 1)?,
                action: r.get(2)?,
                target: r.get(3)?,
                ts: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- user_settings (ADR 0012) --------------------------------------------

    /// Einstellungs-Datei des Besitzers: (TOML, Version, geändert am).
    pub fn get_settings(&self, owner: Id) -> Result<Option<(String, i64, Timestamp)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT body, version, updated_at FROM user_settings WHERE owner_id = ?1",
                params![blob(&owner)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?)
    }

    pub fn put_settings(&self, owner: Id, body: &str, version: i64, ts: Timestamp) -> Result<()> {
        self.conn.execute(
            "INSERT INTO user_settings (owner_id, body, version, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (owner_id) DO UPDATE SET body = ?2, version = ?3, updated_at = ?4",
            params![blob(&owner), body, version, ts],
        )?;
        Ok(())
    }
}
