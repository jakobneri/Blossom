//! Workspaces, Memberships und Identitäten (ADR 0021, Business B0).

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceRow {
    pub id: Id,
    pub kind: String,
    pub name: String,
    pub slug: String,
    pub owner_user_id: Option<Id>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipRow {
    pub workspace_id: Id,
    pub user_id: Id,
    pub role: String,
    pub status: String,
}

impl Repo<'_> {
    /// Legt den persönlichen Workspace eines Nutzers an. Er trägt die ID des Nutzers,
    /// damit `owner_id` der Inhaltstabellen direkt die `workspace_id` ist.
    pub(super) fn insert_personal_workspace(
        &self,
        user: Id,
        name: &str,
        now: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO workspace (id, kind, name, slug, owner_user_id, created_at)
             VALUES (?1, 'personal', ?2, lower(hex(?1)), ?1, ?3)",
            params![blob(&user), name, now],
        )?;
        self.conn.execute(
            "INSERT INTO membership (workspace_id, user_id, role, status, joined_at)
             VALUES (?1, ?1, 'owner', 'active', ?2)",
            params![blob(&user), now],
        )?;
        Ok(())
    }

    pub fn workspace_by_id(&self, id: Id) -> Result<Option<WorkspaceRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, kind, name, slug, owner_user_id FROM workspace WHERE id = ?1",
                [blob(&id)],
                |r| {
                    let owner: Option<Vec<u8>> = r.get(4)?;
                    Ok(WorkspaceRow {
                        id: id_at(r, 0)?,
                        kind: r.get(1)?,
                        name: r.get(2)?,
                        slug: r.get(3)?,
                        owner_user_id: owner.as_deref().and_then(Id::from_slice),
                    })
                },
            )
            .optional()?)
    }

    /// Aktive Membership eines Nutzers in einem Workspace.
    pub fn membership(&self, workspace: Id, user: Id) -> Result<Option<MembershipRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT workspace_id, user_id, role, status FROM membership
                 WHERE workspace_id = ?1 AND user_id = ?2 AND status = 'active'",
                params![blob(&workspace), blob(&user)],
                |r| {
                    Ok(MembershipRow {
                        workspace_id: id_at(r, 0)?,
                        user_id: id_at(r, 1)?,
                        role: r.get(2)?,
                        status: r.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn memberships_of_user(&self, user: Id) -> Result<Vec<MembershipRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT workspace_id, user_id, role, status FROM membership
             WHERE user_id = ?1 AND status = 'active' ORDER BY joined_at, workspace_id",
        )?;
        let rows = stmt.query_map([blob(&user)], |r| {
            Ok(MembershipRow {
                workspace_id: id_at(r, 0)?,
                user_id: id_at(r, 1)?,
                role: r.get(2)?,
                status: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn user_by_identity(&self, provider: &str, subject: &str) -> Result<Option<UserRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT u.id, u.email, u.name, u.role FROM identity i
                 JOIN user u ON u.id = i.user_id
                 WHERE i.provider = ?1 AND i.subject = ?2",
                params![provider, subject],
                |r| {
                    Ok(UserRow {
                        id: id_at(r, 0)?,
                        email: r.get(1)?,
                        name: r.get(2)?,
                        role: r.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    /// Verknüpft eine Identität mit einem Nutzer (idempotent je Provider und Subject).
    pub fn link_identity(
        &self,
        user: Id,
        provider: &str,
        subject: &str,
        email: Option<&str>,
        email_verified: bool,
        now: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO identity (id, user_id, provider, subject, email, email_verified, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (provider, subject) DO UPDATE SET email = excluded.email,
                 email_verified = excluded.email_verified
             WHERE identity.user_id = excluded.user_id",
            params![
                blob(&Id::new()),
                blob(&user),
                provider,
                subject,
                email,
                email_verified,
                now
            ],
        )?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberRow {
    pub user_id: Id,
    pub email: String,
    pub name: Option<String>,
    pub role: String,
    pub status: String,
}

impl Repo<'_> {
    pub fn workspace_by_slug(&self, slug: &str) -> Result<Option<WorkspaceRow>> {
        let id: Option<Vec<u8>> = self
            .conn
            .query_row("SELECT id FROM workspace WHERE slug = ?1", [slug], |r| {
                r.get(0)
            })
            .optional()?;
        match id.as_deref().and_then(Id::from_slice) {
            Some(id) => self.workspace_by_id(id),
            None => Ok(None),
        }
    }

    pub fn insert_team_workspace(
        &self,
        id: Id,
        name: &str,
        slug: &str,
        creator: Id,
        now: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO workspace (id, kind, name, slug, owner_user_id, created_at)
             VALUES (?1, 'team', ?2, ?3, NULL, ?4)",
            params![blob(&id), name, slug, now],
        )?;
        self.upsert_membership(id, creator, "owner", now)
    }

    pub fn upsert_membership(
        &self,
        workspace: Id,
        user: Id,
        role: &str,
        now: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO membership (workspace_id, user_id, role, status, joined_at)
             VALUES (?1, ?2, ?3, 'active', ?4)
             ON CONFLICT (workspace_id, user_id) DO UPDATE SET role = excluded.role,
                 status = 'active'",
            params![blob(&workspace), blob(&user), role, now],
        )?;
        Ok(())
    }

    pub fn delete_membership(&self, workspace: Id, user: Id) -> Result<bool> {
        let n = self.conn.execute(
            "DELETE FROM membership WHERE workspace_id = ?1 AND user_id = ?2",
            params![blob(&workspace), blob(&user)],
        )?;
        Ok(n > 0)
    }

    pub fn count_owners(&self, workspace: Id) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT count(*) FROM membership
             WHERE workspace_id = ?1 AND role = 'owner' AND status = 'active'",
            [blob(&workspace)],
            |r| r.get(0),
        )?)
    }

    pub fn members_of(&self, workspace: Id) -> Result<Vec<MemberRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT u.id, u.email, u.name, m.role, m.status FROM membership m
             JOIN user u ON u.id = m.user_id
             WHERE m.workspace_id = ?1 ORDER BY m.joined_at, u.email",
        )?;
        let rows = stmt.query_map([blob(&workspace)], |r| {
            Ok(MemberRow {
                user_id: id_at(r, 0)?,
                email: r.get(1)?,
                name: r.get(2)?,
                role: r.get(3)?,
                status: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteRow {
    pub id: Id,
    pub workspace_id: Id,
    pub email: Option<String>,
    pub role: String,
    pub created_by: Id,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
    pub used_at: Option<Timestamp>,
}

fn invite_row(r: &Row<'_>) -> rusqlite::Result<InviteRow> {
    Ok(InviteRow {
        id: id_at(r, 0)?,
        workspace_id: id_at(r, 1)?,
        email: r.get(2)?,
        role: r.get(3)?,
        created_by: id_at(r, 4)?,
        created_at: r.get(5)?,
        expires_at: r.get(6)?,
        used_at: r.get(7)?,
    })
}

const INVITE_COLS: &str =
    "id, workspace_id, email, role, created_by, created_at, expires_at, used_at";

impl Repo<'_> {
    #[allow(clippy::too_many_arguments)]
    pub fn insert_invite(
        &self,
        id: Id,
        workspace: Id,
        email: Option<&str>,
        role: &str,
        token_hash: &[u8],
        created_by: Id,
        now: Timestamp,
        expires_at: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO invite (id, workspace_id, email, role, token_hash, created_by, created_at, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                blob(&id),
                blob(&workspace),
                email,
                role,
                token_hash,
                blob(&created_by),
                now,
                expires_at
            ],
        )?;
        Ok(())
    }

    /// Offene (nicht benutzte, nicht abgelaufene) Einladung zu einem Token-Hash.
    pub fn open_invite_by_hash(
        &self,
        token_hash: &[u8],
        now: Timestamp,
    ) -> Result<Option<InviteRow>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {INVITE_COLS} FROM invite
                     WHERE token_hash = ?1 AND used_at IS NULL AND expires_at > ?2"
                ),
                params![token_hash, now],
                invite_row,
            )
            .optional()?)
    }

    pub fn open_invites(&self, workspace: Id, now: Timestamp) -> Result<Vec<InviteRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {INVITE_COLS} FROM invite
             WHERE workspace_id = ?1 AND used_at IS NULL AND expires_at > ?2
             ORDER BY created_at DESC"
        ))?;
        let rows = stmt.query_map(params![blob(&workspace), now], invite_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Markiert die Einladung als benutzt. `false`, wenn sie inzwischen benutzt oder abgelaufen ist.
    pub fn use_invite(&self, id: Id, user: Id, now: Timestamp) -> Result<bool> {
        let n = self.conn.execute(
            "UPDATE invite SET used_by = ?2, used_at = ?3
             WHERE id = ?1 AND used_at IS NULL AND expires_at > ?3",
            params![blob(&id), blob(&user), now],
        )?;
        Ok(n == 1)
    }

    pub fn delete_invite(&self, workspace: Id, id: Id) -> Result<bool> {
        let n = self.conn.execute(
            "DELETE FROM invite WHERE id = ?1 AND workspace_id = ?2 AND used_at IS NULL",
            params![blob(&id), blob(&workspace)],
        )?;
        Ok(n > 0)
    }
}

impl Repo<'_> {
    pub fn set_user_name(&self, user: Id, name: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE user SET name = ?2 WHERE id = ?1",
            params![blob(&user), name],
        )?;
        Ok(())
    }
}

impl Repo<'_> {
    pub fn agent_granted(&self, client: Id, workspace: Id) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM agent_grant WHERE client_id = ?1 AND workspace_id = ?2)",
            params![blob(&client), blob(&workspace)],
            |r| r.get(0),
        )?)
    }

    pub fn agent_grants(&self, client: Id) -> Result<Vec<Id>> {
        let mut stmt = self
            .conn
            .prepare("SELECT workspace_id FROM agent_grant WHERE client_id = ?1 ORDER BY granted_at, workspace_id")?;
        let rows = stmt.query_map([blob(&client)], |r| id_at(r, 0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Ersetzt die Freigaben einer Verbindung.
    pub fn set_agent_grants(&self, client: Id, workspaces: &[Id], now: Timestamp) -> Result<()> {
        self.conn.execute(
            "DELETE FROM agent_grant WHERE client_id = ?1",
            [blob(&client)],
        )?;
        for ws in workspaces {
            self.conn.execute(
                "INSERT INTO agent_grant (client_id, workspace_id, granted_at) VALUES (?1, ?2, ?3)",
                params![blob(&client), blob(ws), now],
            )?;
        }
        Ok(())
    }

    /// `on` (Standard) oder `off`.
    pub fn agent_write_policy(&self, workspace: Id) -> Result<String> {
        Ok(self
            .conn
            .query_row(
                "SELECT agent_write FROM workspace_policy WHERE workspace_id = ?1",
                [blob(&workspace)],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_else(|| "on".to_owned()))
    }

    pub fn set_agent_write_policy(&self, workspace: Id, value: &str, now: Timestamp) -> Result<()> {
        self.conn.execute(
            "INSERT INTO workspace_policy (workspace_id, agent_write, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (workspace_id) DO UPDATE SET agent_write = excluded.agent_write,
                 updated_at = excluded.updated_at",
            params![blob(&workspace), value, now],
        )?;
        Ok(())
    }
}

impl Repo<'_> {
    #[allow(clippy::too_many_arguments)]
    pub fn insert_share_link(
        &self,
        src_workspace: Id,
        src_kind: &str,
        src_id: Id,
        dst_workspace: Id,
        dst_id: Id,
        mode: &str,
        by_user: Id,
        now: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO share_link (id, src_workspace, src_kind, src_id, dst_workspace, dst_id, mode, by_user, ts)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                blob(&Id::new()),
                blob(&src_workspace),
                src_kind,
                blob(&src_id),
                blob(&dst_workspace),
                blob(&dst_id),
                mode,
                blob(&by_user),
                now
            ],
        )?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasskeyRow {
    pub id: Id,
    pub user_id: Id,
    pub credential_id: Vec<u8>,
    pub public_key: Vec<u8>,
    pub sign_count: u32,
    pub name: String,
    pub created_at: Timestamp,
    pub last_used: Option<Timestamp>,
}

const PASSKEY_COLS: &str =
    "id, user_id, credential_id, public_key, sign_count, name, created_at, last_used";

fn passkey_row(r: &Row<'_>) -> rusqlite::Result<PasskeyRow> {
    Ok(PasskeyRow {
        id: id_at(r, 0)?,
        user_id: id_at(r, 1)?,
        credential_id: r.get(2)?,
        public_key: r.get(3)?,
        sign_count: r.get(4)?,
        name: r.get(5)?,
        created_at: r.get(6)?,
        last_used: r.get(7)?,
    })
}

impl Repo<'_> {
    #[allow(clippy::too_many_arguments)]
    pub fn insert_passkey(
        &self,
        id: Id,
        user: Id,
        credential_id: &[u8],
        public_key: &[u8],
        sign_count: u32,
        name: &str,
        now: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO passkey (id, user_id, credential_id, public_key, sign_count, name, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![blob(&id), blob(&user), credential_id, public_key, sign_count, name, now],
        )?;
        Ok(())
    }

    pub fn passkey_by_credential(&self, credential_id: &[u8]) -> Result<Option<PasskeyRow>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {PASSKEY_COLS} FROM passkey WHERE credential_id = ?1"),
                [credential_id],
                passkey_row,
            )
            .optional()?)
    }

    pub fn passkeys_of(&self, user: Id) -> Result<Vec<PasskeyRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {PASSKEY_COLS} FROM passkey WHERE user_id = ?1 ORDER BY created_at"
        ))?;
        let rows = stmt.query_map([blob(&user)], passkey_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn touch_passkey(&self, id: Id, sign_count: u32, now: Timestamp) -> Result<()> {
        self.conn.execute(
            "UPDATE passkey SET sign_count = ?2, last_used = ?3 WHERE id = ?1",
            params![blob(&id), sign_count, now],
        )?;
        Ok(())
    }

    pub fn delete_passkey(&self, user: Id, id: Id) -> Result<bool> {
        let n = self.conn.execute(
            "DELETE FROM passkey WHERE id = ?1 AND user_id = ?2",
            params![blob(&id), blob(&user)],
        )?;
        Ok(n > 0)
    }
}

/// Verbindung eines Nutzers zu einer fremden Instanz (ADR 0030). `token_enc` ist
/// verschlüsselt; Entschlüsseln macht nur die Service-Schicht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteInstanceRow {
    pub id: Id,
    pub user_id: Id,
    pub name: String,
    pub base_url: String,
    pub token_enc: Vec<u8>,
    pub created_at: Timestamp,
    pub last_ok_at: Option<Timestamp>,
}

fn remote_row(r: &Row<'_>) -> rusqlite::Result<RemoteInstanceRow> {
    Ok(RemoteInstanceRow {
        id: id_at(r, 0)?,
        user_id: id_at(r, 1)?,
        name: r.get(2)?,
        base_url: r.get(3)?,
        token_enc: r.get(4)?,
        created_at: r.get(5)?,
        last_ok_at: r.get(6)?,
    })
}

const REMOTE_COLS: &str = "id, user_id, name, base_url, token_enc, created_at, last_ok_at";

impl Repo<'_> {
    pub fn insert_remote_instance(&self, row: &RemoteInstanceRow) -> Result<()> {
        self.conn.execute(
            "INSERT INTO remote_instance (id, user_id, name, base_url, token_enc, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                blob(&row.id),
                blob(&row.user_id),
                row.name,
                row.base_url,
                row.token_enc,
                row.created_at
            ],
        )?;
        Ok(())
    }

    pub fn remote_instances(&self, user: Id) -> Result<Vec<RemoteInstanceRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {REMOTE_COLS} FROM remote_instance WHERE user_id = ?1 ORDER BY created_at"
        ))?;
        let rows = stmt.query_map(params![blob(&user)], remote_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Nur die Verbindung des Nutzers selbst; fremde IDs liefern `None`.
    pub fn remote_instance(&self, user: Id, id: Id) -> Result<Option<RemoteInstanceRow>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {REMOTE_COLS} FROM remote_instance WHERE id = ?1 AND user_id = ?2"
                ),
                params![blob(&id), blob(&user)],
                remote_row,
            )
            .optional()?)
    }

    pub fn delete_remote_instance(&self, user: Id, id: Id) -> Result<bool> {
        Ok(self.conn.execute(
            "DELETE FROM remote_instance WHERE id = ?1 AND user_id = ?2",
            params![blob(&id), blob(&user)],
        )? > 0)
    }

    pub fn touch_remote_instance(&self, id: Id, now: Timestamp) -> Result<()> {
        self.conn.execute(
            "UPDATE remote_instance SET last_ok_at = ?2 WHERE id = ?1",
            params![blob(&id), now],
        )?;
        Ok(())
    }
}

/// Vorschlag eines Agenten, einen Eintrag in einen anderen Workspace zu übertragen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalRow {
    pub id: Id,
    pub user_id: Id,
    pub client_id: Option<Id>,
    pub agent_name: String,
    pub src_workspace: Id,
    pub src_name: String,
    pub dst_workspace: Id,
    pub dst_name: String,
    pub kind: String,
    pub entry_id: Id,
    pub mode: String,
    pub title: String,
    /// Anfang des Inhalts zum Zeitpunkt des Vorschlags.
    pub excerpt: String,
    /// Version des Eintrags beim Vorschlag; beim Übernehmen muss sie noch gelten.
    pub entry_version: i64,
    pub status: String,
    pub created_at: Timestamp,
}

const PROPOSAL_COLS: &str = "id, user_id, client_id, agent_name, src_workspace, src_name, dst_workspace, dst_name, kind, entry_id, mode, title, excerpt, entry_version, status, created_at";

fn proposal_row(r: &Row<'_>) -> rusqlite::Result<ProposalRow> {
    Ok(ProposalRow {
        id: id_at(r, 0)?,
        user_id: id_at(r, 1)?,
        client_id: opt_id_at(r, 2)?,
        agent_name: r.get(3)?,
        src_workspace: id_at(r, 4)?,
        src_name: r.get(5)?,
        dst_workspace: id_at(r, 6)?,
        dst_name: r.get(7)?,
        kind: r.get(8)?,
        entry_id: id_at(r, 9)?,
        mode: r.get(10)?,
        title: r.get(11)?,
        excerpt: r.get(12)?,
        entry_version: r.get(13)?,
        status: r.get(14)?,
        created_at: r.get(15)?,
    })
}

impl Repo<'_> {
    pub fn insert_proposal(&self, p: &ProposalRow) -> Result<()> {
        self.conn.execute(
            &format!("INSERT INTO share_proposal ({PROPOSAL_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)"),
            params![
                blob(&p.id),
                blob(&p.user_id),
                p.client_id.as_ref().map(blob),
                p.agent_name,
                blob(&p.src_workspace),
                p.src_name,
                blob(&p.dst_workspace),
                p.dst_name,
                p.kind,
                blob(&p.entry_id),
                p.mode,
                p.title,
                p.excerpt,
                p.entry_version,
                p.status,
                p.created_at
            ],
        )?;
        Ok(())
    }

    pub fn open_proposals(&self, user: Id) -> Result<Vec<ProposalRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {PROPOSAL_COLS} FROM share_proposal WHERE user_id = ?1 AND status = 'open' ORDER BY created_at DESC"
        ))?;
        let rows = stmt.query_map([blob(&user)], proposal_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn proposal(&self, user: Id, id: Id) -> Result<Option<ProposalRow>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {PROPOSAL_COLS} FROM share_proposal WHERE id = ?1 AND user_id = ?2"
                ),
                params![blob(&id), blob(&user)],
                proposal_row,
            )
            .optional()?)
    }

    /// Gibt es schon einen offenen Vorschlag für diesen Eintrag und dieses Ziel?
    pub fn has_open_proposal(
        &self,
        user: Id,
        src: Id,
        dst: Id,
        kind: &str,
        entry: Id,
    ) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM share_proposal WHERE user_id = ?1 AND src_workspace = ?2
               AND dst_workspace = ?3 AND kind = ?4 AND entry_id = ?5 AND status = 'open')",
            params![blob(&user), blob(&src), blob(&dst), kind, blob(&entry)],
            |r| r.get(0),
        )?)
    }

    /// Entscheidet atomar: nur ein offener Vorschlag wird angenommen oder abgelehnt.
    pub fn claim_proposal(&self, id: Id, status: &str, now: Timestamp) -> Result<bool> {
        let n = self.conn.execute(
            "UPDATE share_proposal SET status = ?2, decided_at = ?3 WHERE id = ?1 AND status = 'open'",
            params![blob(&id), status, now],
        )?;
        Ok(n > 0)
    }

    /// Macht eine Entscheidung rückgängig, wenn das Übertragen danach scheiterte.
    pub fn reopen_proposal(&self, id: Id) -> Result<()> {
        self.conn.execute(
            "UPDATE share_proposal SET status = 'open', decided_at = NULL WHERE id = ?1",
            [blob(&id)],
        )?;
        Ok(())
    }
}

impl Repo<'_> {
    /// Verknüpftes Konto (ADR 0030): Nutzer ohne persönlichen Workspace.
    pub fn insert_linked_user(
        &self,
        id: Id,
        email: &str,
        role: &str,
        now: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO user (id, email, role, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![blob(&id), email, role, now],
        )?;
        self.conn.execute(
            "INSERT INTO linked_user (user_id, created_at) VALUES (?1, ?2)",
            params![blob(&id), now],
        )?;
        Ok(())
    }

    pub fn is_linked_user(&self, id: Id) -> Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM linked_user WHERE user_id = ?1",
                params![blob(&id)],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    pub fn any_linked_user(&self) -> Result<bool> {
        Ok(self
            .conn
            .query_row("SELECT 1 FROM linked_user LIMIT 1", [], |_| Ok(()))
            .optional()?
            .is_some())
    }

    pub fn mark_invite_linked(&self, invite: Id) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO invite_linked (invite_id) VALUES (?1)",
            params![blob(&invite)],
        )?;
        Ok(())
    }

    pub fn invite_is_linked(&self, invite: Id) -> Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM invite_linked WHERE invite_id = ?1",
                params![blob(&invite)],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }
}

/// Freigabe eines Agenten für ein Team einer verbundenen Instanz (ADR 0030).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteAgentGrantRow {
    pub client_id: Id,
    pub remote_id: Id,
    pub workspace_slug: String,
    pub token_enc: Vec<u8>,
    pub created_at: Timestamp,
}

fn grant_row(r: &Row<'_>) -> rusqlite::Result<RemoteAgentGrantRow> {
    Ok(RemoteAgentGrantRow {
        client_id: id_at(r, 0)?,
        remote_id: id_at(r, 1)?,
        workspace_slug: r.get(2)?,
        token_enc: r.get(3)?,
        created_at: r.get(4)?,
    })
}

const GRANT_COLS: &str = "client_id, remote_id, workspace_slug, token_enc, created_at";

impl Repo<'_> {
    pub fn upsert_remote_agent_grant(&self, row: &RemoteAgentGrantRow) -> Result<()> {
        self.conn.execute(
            "INSERT INTO remote_agent_grant (client_id, remote_id, workspace_slug, token_enc, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (client_id, remote_id) DO UPDATE SET
                workspace_slug = excluded.workspace_slug,
                token_enc = excluded.token_enc,
                created_at = excluded.created_at",
            params![
                blob(&row.client_id),
                blob(&row.remote_id),
                row.workspace_slug,
                row.token_enc,
                row.created_at
            ],
        )?;
        Ok(())
    }

    pub fn remote_agent_grant(
        &self,
        client: Id,
        remote: Id,
    ) -> Result<Option<RemoteAgentGrantRow>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {GRANT_COLS} FROM remote_agent_grant WHERE client_id = ?1 AND remote_id = ?2"
                ),
                params![blob(&client), blob(&remote)],
                grant_row,
            )
            .optional()?)
    }

    pub fn remote_agent_grants_of(&self, client: Id) -> Result<Vec<RemoteAgentGrantRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {GRANT_COLS} FROM remote_agent_grant WHERE client_id = ?1 ORDER BY created_at"
        ))?;
        let rows = stmt.query_map(params![blob(&client)], grant_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_remote_agent_grant(&self, client: Id, remote: Id) -> Result<bool> {
        Ok(self.conn.execute(
            "DELETE FROM remote_agent_grant WHERE client_id = ?1 AND remote_id = ?2",
            params![blob(&client), blob(&remote)],
        )? > 0)
    }

    pub fn delete_remote_agent_grants_for_remote(&self, remote: Id) -> Result<()> {
        self.conn.execute(
            "DELETE FROM remote_agent_grant WHERE remote_id = ?1",
            params![blob(&remote)],
        )?;
        Ok(())
    }

    pub fn delete_remote_agent_grants_for_client(&self, client: Id) -> Result<()> {
        self.conn.execute(
            "DELETE FROM remote_agent_grant WHERE client_id = ?1",
            params![blob(&client)],
        )?;
        Ok(())
    }
}
