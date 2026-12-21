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
