//! Einladungen in Team-Workspaces (Business B3c, ADR 0021).
//!
//! Ein Admin erzeugt einen Link mit Rolle und optional fester E-Mail. Der Token wird nur
//! einmal angezeigt, in der Datenbank steht sein Hash. Beitreten geht einmal: mit einem
//! bestehenden Konto (eingeloggt) oder indem die eingeladene Person ein lokales Konto anlegt.
//! Ein Konto wird nie automatisch über die E-Mail verknüpft.

use blossom_domain::{Actor, Id, Scope, Timestamp, WorkspaceRole, now};
use blossom_store::InviteRow;
use serde::Serialize;

use crate::{
    Error, Result, Service,
    session::{NewSession, SessionInfo},
    setup::{MAX_PASSWORD, MIN_PASSWORD, hash_password, invalid},
    tokens::{hash_token, random_token},
    workspaces::WorkspaceInfo,
};

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const DEFAULT_DAYS: u32 = 7;
const MAX_DAYS: u32 = 30;
const MAX_OPEN_INVITES: usize = 200;

/// Offene Einladung (ohne Token).
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct InviteInfo {
    #[schema(value_type = String)]
    pub id: Id,
    pub email: Option<String>,
    #[schema(value_type = String)]
    pub role: WorkspaceRole,
    #[schema(value_type = i64)]
    pub created_at: Timestamp,
    #[schema(value_type = i64)]
    pub expires_at: Timestamp,
}

/// Frisch erzeugte Einladung. `token` gibt es nur hier.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct NewInvite {
    #[serde(flatten)]
    pub invite: InviteInfo,
    pub token: String,
}

/// Was die eingeladene Person vor dem Beitritt sieht.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct InvitePreview {
    pub workspace_name: String,
    #[schema(value_type = String)]
    pub role: WorkspaceRole,
    /// Gesetzt, wenn die Einladung an eine E-Mail gebunden ist.
    pub email: Option<String>,
    /// Neue Konten per Einladung sind erlaubt (lokaler Login aktiv).
    pub signup_allowed: bool,
    /// Ein neues Konto wäre ein verknüpftes ohne persönlichen Bereich auf diesem Server.
    pub linked: bool,
}

fn info(r: &InviteRow) -> Option<InviteInfo> {
    Some(InviteInfo {
        id: r.id,
        email: r.email.clone(),
        role: WorkspaceRole::parse(&r.role)?,
        created_at: r.created_at,
        expires_at: r.expires_at,
    })
}

fn normalize_email(email: &str) -> Result<String> {
    let email = email.trim().to_lowercase();
    if email.len() > 254 || !email.contains('@') || email.starts_with('@') || email.ends_with('@') {
        return Err(invalid("email", "ungültige E-Mail-Adresse"));
    }
    Ok(email)
}

impl Service {
    /// Erzeugt eine Einladung (Admin oder Owner des Teams). Rolle `owner` gibt es nicht per
    /// Link. Ein Admin-Link verlangt Owner-Rolle.
    pub fn create_invite(
        &self,
        actor: &Actor,
        workspace: Id,
        role: WorkspaceRole,
        email: Option<&str>,
        days: Option<u32>,
        linked: bool,
    ) -> Result<NewInvite> {
        crate::workspaces::require_user(actor)?;
        let ctx = self.workspace_ctx(actor, Some(workspace))?;
        if ctx.role < WorkspaceRole::Admin
            || role == WorkspaceRole::Owner
            || (role == WorkspaceRole::Admin && ctx.role != WorkspaceRole::Owner)
        {
            return Err(Error::Forbidden(Scope::Admin));
        }
        self.team_only(workspace)?;
        let email = email
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .map(normalize_email)
            .transpose()?;
        let days = days.unwrap_or(DEFAULT_DAYS).clamp(1, MAX_DAYS);
        let (id, token, ts) = (Id::new(), random_token()?, now());
        let hash = hash_token(&token);
        let expires_at = ts + i64::from(days) * DAY_MS;
        self.store.write(|repo| {
            if repo.open_invites(workspace, ts)?.len() >= MAX_OPEN_INVITES {
                return Err(Error::conflict("too many open invites", None));
            }
            repo.insert_invite(
                id,
                workspace,
                email.as_deref(),
                role.as_str(),
                &hash,
                ctx.user_id,
                ts,
                expires_at,
            )?;
            if linked {
                repo.mark_invite_linked(id)?;
            }
            repo.insert_audit(
                workspace,
                actor.client_id,
                "workspace.invite.create",
                &format!("invite:{id}:{}", role.as_str()),
                ts,
            )?;
            Ok::<_, Error>(())
        })?;
        Ok(NewInvite {
            invite: InviteInfo {
                id,
                email,
                role,
                created_at: ts,
                expires_at,
            },
            token,
        })
    }

    pub fn list_invites(&self, actor: &Actor, workspace: Id) -> Result<Vec<InviteInfo>> {
        crate::workspaces::require_user(actor)?;
        let ctx = self.workspace_ctx(actor, Some(workspace))?;
        if ctx.role < WorkspaceRole::Admin {
            return Err(Error::Forbidden(Scope::Admin));
        }
        let rows = self
            .store
            .read(|repo| repo.open_invites(workspace, now()))?;
        Ok(rows.iter().filter_map(info).collect())
    }

    pub fn revoke_invite(&self, actor: &Actor, workspace: Id, invite: Id) -> Result<()> {
        crate::workspaces::require_user(actor)?;
        let ctx = self.workspace_ctx(actor, Some(workspace))?;
        if ctx.role < WorkspaceRole::Admin {
            return Err(Error::Forbidden(Scope::Admin));
        }
        let ts = now();
        self.store.write(|repo| {
            if !repo.delete_invite(workspace, invite)? {
                return Err(Error::NotFound);
            }
            repo.insert_audit(
                workspace,
                actor.client_id,
                "workspace.invite.revoke",
                &format!("invite:{invite}"),
                ts,
            )?;
            Ok(())
        })
    }

    fn open_invite(&self, token: &str) -> Result<InviteRow> {
        let hash = hash_token(token.trim());
        self.store
            .read(|repo| repo.open_invite_by_hash(&hash, now()))?
            .ok_or(Error::NotFound)
    }

    fn local_signup_allowed(&self) -> bool {
        self.login_methods()
            .map(|m| m.iter().any(|x| x == "local"))
            .unwrap_or(false)
    }

    /// Öffentlich: zeigt Team, Rolle und ob eine E-Mail vorgegeben ist. Ungültige, benutzte und
    /// abgelaufene Token sind gleichermaßen `NotFound`.
    pub fn invite_preview(&self, token: &str) -> Result<InvitePreview> {
        let inv = self.open_invite(token)?;
        let ws = self
            .store
            .read(|repo| repo.workspace_by_id(inv.workspace_id))?
            .ok_or(Error::NotFound)?;
        Ok(InvitePreview {
            workspace_name: ws.name,
            role: WorkspaceRole::parse(&inv.role).ok_or(Error::NotFound)?,
            email: inv.email,
            signup_allowed: self.local_signup_allowed(),
            linked: self
                .store
                .read(|repo| repo.invite_is_linked(inv.id))
                .unwrap_or(false),
        })
    }

    /// Beitritt mit einem bestehenden, eingeloggten Konto. Ist die Einladung an eine E-Mail
    /// gebunden, muss das Konto dazu passen.
    pub fn accept_invite(&self, actor: &Actor, token: &str) -> Result<WorkspaceInfo> {
        crate::workspaces::require_user(actor)?;
        let inv = self.open_invite(token)?;
        let role = WorkspaceRole::parse(&inv.role).ok_or(Error::NotFound)?;
        let ts = now();
        self.store.write(|repo| {
            let user = repo
                .user_by_id(actor.owner_id)?
                .ok_or(Error::Unauthorized)?;
            if inv.email.as_deref().is_some_and(|e| e != user.email) {
                return Err(Error::NotFound);
            }
            join(repo, &inv, user.id, role, ts)
        })
    }

    /// Beitritt ohne Konto: legt ein lokales Konto (mit eigenem persönlichen Workspace) an und
    /// meldet es an. Ist die Einladung an eine E-Mail gebunden, gilt genau diese.
    pub fn accept_invite_new_account(
        &self,
        token: &str,
        email: &str,
        password: &str,
        name: Option<&str>,
    ) -> Result<(NewSession, SessionInfo, WorkspaceInfo)> {
        if !self.local_signup_allowed() {
            return Err(Error::Forbidden(Scope::Admin));
        }
        let inv = self.open_invite(token)?;
        let role = WorkspaceRole::parse(&inv.role).ok_or(Error::NotFound)?;
        let email = normalize_email(email)?;
        if inv.email.as_deref().is_some_and(|e| e != email) {
            return Err(invalid(
                "email",
                "diese Einladung gilt für eine andere E-Mail-Adresse",
            ));
        }
        let chars = password.chars().count();
        if !(MIN_PASSWORD..=MAX_PASSWORD).contains(&chars) {
            return Err(invalid("password", "10 bis 256 Zeichen"));
        }
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        if name.is_some_and(|n| n.chars().count() > 80) {
            return Err(invalid("name", "höchstens 80 Zeichen"));
        }
        let hash = hash_password(password)?;
        let (session_token, csrf, ts) = (random_token()?, random_token()?, now());
        let expires_at = ts + crate::SESSION_TTL_MS;
        let session_hash = hash_token(&session_token);
        let user_id = Id::new();
        let ws = self.store.write(|repo| {
            if repo.user_by_email(&email)?.is_some() {
                // Kein stilles Verknüpfen über die E-Mail: bestehende Konten melden sich an.
                return Err(Error::conflict(
                    "an account with this email already exists, sign in and accept the invite",
                    None,
                ));
            }
            // Verknüpfte Konten halten ihr Privates auf der eigenen Instanz: hier nur Mitgliedschaft.
            let linked = repo.invite_is_linked(inv.id)?;
            if linked {
                repo.insert_linked_user(user_id, &email, "user", ts)?;
            } else {
                repo.insert_user(user_id, &email, "user", ts)?;
            }
            if let Some(n) = name {
                repo.set_user_name(user_id, n)?;
            }
            repo.set_credential(user_id, "password", &hash, ts)?;
            repo.insert_audit(
                if linked { inv.workspace_id } else { user_id },
                None,
                "user.create_invite",
                &format!("user:{user_id}"),
                ts,
            )?;
            let ws = join(repo, &inv, user_id, role, ts)?;
            repo.insert_session(&session_hash, user_id, &csrf, ts, expires_at)?;
            Ok::<_, Error>((ws, linked))
        })?;
        let (ws, linked) = ws;
        if linked {
            self.linked_possible
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
        Ok((
            NewSession {
                token: session_token,
                expires_at,
            },
            SessionInfo {
                user_id,
                email,
                name: name.map(str::to_owned),
                role: "user".into(),
                csrf_token: csrf,
                expires_at,
            },
            ws,
        ))
    }
}

/// Nimmt den Nutzer auf und verbraucht die Einladung (in derselben Transaktion).
fn join(
    repo: &blossom_store::Repo<'_>,
    inv: &InviteRow,
    user: Id,
    role: WorkspaceRole,
    ts: Timestamp,
) -> Result<WorkspaceInfo> {
    if !repo.use_invite(inv.id, user, ts)? {
        return Err(Error::NotFound);
    }
    let ws = repo
        .workspace_by_id(inv.workspace_id)?
        .ok_or(Error::NotFound)?;
    // Wer schon Mitglied ist, behält die höhere Rolle.
    let role = match repo.membership(ws.id, user)? {
        Some(m) => WorkspaceRole::parse(&m.role).map_or(role, |cur| cur.max(role)),
        None => role,
    };
    repo.upsert_membership(ws.id, user, role.as_str(), ts)?;
    repo.insert_audit(
        ws.id,
        None,
        "workspace.invite.accept",
        &format!("invite:{}:user:{user}", inv.id),
        ts,
    )?;
    Ok(WorkspaceInfo {
        id: ws.id,
        kind: ws.kind,
        name: ws.name,
        slug: ws.slug,
        role,
        agent_write: repo.agent_write_policy(ws.id)?,
    })
}
