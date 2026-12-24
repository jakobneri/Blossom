//! Workspace-Zugriff (ADR 0021): jede Fachlogik geht über einen geprüften `WorkspaceCtx`.

use blossom_domain::{Actor, Id, Scope, Source, ValidationError, WorkspaceCtx, WorkspaceRole, now};
use blossom_store::{MemberRow, WorkspaceRow};

use crate::{Error, Result, Service};

/// Workspace samt eigener Rolle.
#[derive(Debug, Clone)]
pub struct WorkspaceInfo {
    pub id: Id,
    pub kind: String,
    pub name: String,
    pub slug: String,
    pub role: WorkspaceRole,
    /// Team-Richtlinie für Agenten: `on` (Standard) oder `off` (nur lesen).
    pub agent_write: String,
}

impl Service {
    /// Prüft, dass der Actor im Workspace aktives Mitglied ist (Standard: persönlicher
    /// Workspace). Ein fremder oder unbekannter Workspace ist `NotFound`, damit seine
    /// Existenz nicht verraten wird.
    pub fn workspace_ctx(&self, actor: &Actor, workspace: Option<Id>) -> Result<WorkspaceCtx> {
        let workspace_id = workspace.unwrap_or_else(|| actor.workspace_id());
        let m = self
            .store
            .read(|repo| repo.membership(workspace_id, actor.owner_id))?
            .ok_or(Error::NotFound)?;
        Ok(WorkspaceCtx {
            workspace_id,
            user_id: actor.owner_id,
            role: WorkspaceRole::parse(&m.role).ok_or_else(|| Error::internal("invalid role"))?,
        })
    }

    /// Alle Workspaces, in denen der Nutzer Mitglied ist.
    pub fn list_workspaces(&self, actor: &Actor) -> Result<Vec<WorkspaceInfo>> {
        let lock = self.agent_call_lock(actor)?;
        self.store.read(|repo| {
            let mut out = Vec::new();
            for m in repo.memberships_of_user(actor.owner_id)? {
                let Some(WorkspaceRow {
                    id,
                    kind,
                    name,
                    slug,
                    ..
                }) = repo.workspace_by_id(m.workspace_id)?
                else {
                    continue;
                };
                let role = WorkspaceRole::parse(&m.role).ok_or(Error::NotFound)?;
                // Eine Agent-Verbindung sieht nur freigegebene Teams.
                if kind == "team" && !agent_allowed(repo, actor, id)? {
                    continue;
                }
                // Mit offenem Ruf nur das Team dieses Rufs.
                if lock.as_ref().is_some_and(|set| !set.contains(&id)) {
                    continue;
                }
                out.push(WorkspaceInfo {
                    id,
                    kind,
                    name,
                    slug,
                    role,
                    agent_write: repo.agent_write_policy(id)?,
                });
            }
            Ok(out)
        })
    }
}

/// Mitglied eines Workspaces.
#[derive(Debug, Clone)]
pub struct Member {
    pub user_id: Id,
    pub email: String,
    pub name: Option<String>,
    pub role: WorkspaceRole,
}

fn member(m: MemberRow) -> Option<Member> {
    Some(Member {
        user_id: m.user_id,
        email: m.email,
        name: m.name,
        role: WorkspaceRole::parse(&m.role)?,
    })
}

/// Kleinbuchstaben und Ziffern, Rest wird zu `-` (für URLs und den Header `X-Workspace`).
fn url_slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let slug: String = out.trim_end_matches('-').chars().take(40).collect();
    if slug.is_empty() { "team".into() } else { slug }
}

const MAX_WORKSPACE_NAME_LEN: usize = 80;

/// Scopes eines Actors im Workspace: Gäste lesen nur, Mitglieder schreiben Inhalte,
/// nur Admins und Owner behalten `admin`.
fn scopes_for(actor: &Actor, role: WorkspaceRole) -> Vec<Scope> {
    const READ: [Scope; 3] = [Scope::NotesRead, Scope::KnowledgeRead, Scope::StatsRead];
    const MEMBER: [Scope; 5] = [
        Scope::NotesRead,
        Scope::NotesWrite,
        Scope::KnowledgeRead,
        Scope::KnowledgeWrite,
        Scope::StatsRead,
    ];
    let allowed: &[Scope] = match role {
        WorkspaceRole::Guest => &READ,
        WorkspaceRole::Member => &MEMBER,
        WorkspaceRole::Admin | WorkspaceRole::Owner => return actor.scopes.clone(),
    };
    allowed.iter().copied().filter(|s| actor.has(*s)).collect()
}

impl Service {
    /// Wechselt in einen Workspace (ID oder Slug): derselbe Actor, aber `owner_id` ist der
    /// Workspace und die Scopes folgen der Rolle. Alle Fachlogik arbeitet danach in diesem
    /// Workspace. Fremde Workspaces sind `NotFound`.
    pub fn scoped_actor(&self, actor: &Actor, workspace: Option<&str>) -> Result<Actor> {
        // Ein Agent mit offenem Ruf arbeitet nur im Team dieses Rufs (ADR 0031).
        let lock = self.agent_call_lock(actor)?;
        let Some(key) = workspace.map(str::trim).filter(|k| !k.is_empty()) else {
            // Ein verknüpftes Konto hat hier keinen persönlichen Workspace (ADR 0030): ohne
            // Team-Angabe gibt es nichts zu zeigen.
            if lock.is_some() || self.needs_workspace(actor)? {
                return Err(Error::NotFound);
            }
            return Ok(actor.clone());
        };
        let id = match key.parse::<Id>() {
            Ok(id) => id,
            Err(_) => {
                self.store
                    .read(|repo| repo.workspace_by_slug(key))?
                    .ok_or(Error::NotFound)?
                    .id
            }
        };
        if lock.as_ref().is_some_and(|set| !set.contains(&id)) {
            return Err(Error::NotFound);
        }
        let ctx = self.workspace_ctx(actor, Some(id))?;
        let mut scopes = scopes_for(actor, ctx.role);
        if actor.source == Source::Agent && id != actor.owner_id {
            // Agenten brauchen eine Freigabe je Verbindung; das Team kann ihnen das Schreiben nehmen.
            let (allowed, write) = self.store.read(|repo| {
                Ok::<_, Error>((
                    agent_allowed(repo, actor, id)?,
                    repo.agent_write_policy(id)? == "on",
                ))
            })?;
            if !allowed {
                return Err(Error::NotFound);
            }
            // Team-Verwaltung bleibt Nutzern vorbehalten, auch bei Admin-Scope des Agenten.
            scopes.retain(|s| *s != Scope::Admin);
            if !write {
                scopes.retain(|s| {
                    matches!(
                        s,
                        Scope::NotesRead | Scope::KnowledgeRead | Scope::StatsRead
                    )
                });
            }
        }
        Ok(Actor {
            owner_id: ctx.workspace_id,
            scopes,
            ..actor.clone()
        })
    }

    /// Ob der Aufrufer ein verknüpftes Konto ist und ohne Team-Angabe nichts sieht. Kostet nur
    /// etwas, solange es auf dieser Instanz überhaupt verknüpfte Konten gibt.
    pub fn needs_workspace(&self, actor: &Actor) -> Result<bool> {
        if !self.linked_possible() {
            return Ok(false);
        }
        Ok(self
            .store
            .read(|repo| repo.is_linked_user(actor.owner_id))?)
    }

    /// Gibt es verknüpfte Konten? Billige Vorprüfung für den Aufrufer.
    pub fn linked_possible(&self) -> bool {
        self.linked_possible
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Legt einen Team-Workspace an. Nur Instanz-Admins; der Ersteller wird Owner.
    pub fn create_team(&self, actor: &Actor, name: &str) -> Result<WorkspaceInfo> {
        require_user(actor)?;
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_WORKSPACE_NAME_LEN {
            return Err(ValidationError::new("name", "must be 1-80 characters").into());
        }
        let ts = now();
        let id = Id::new();
        self.store.write(|repo| {
            let user = repo
                .user_by_id(actor.owner_id)?
                .ok_or(Error::Unauthorized)?;
            if user.role != "admin" {
                return Err(Error::Forbidden(Scope::Admin));
            }
            let base = url_slug(name);
            let mut slug = base.clone();
            let mut n = 1;
            while repo.workspace_by_slug(&slug)?.is_some() {
                n += 1;
                slug = format!("{base}-{n}");
            }
            repo.insert_team_workspace(id, name, &slug, user.id, ts)?;
            repo.insert_audit(
                id,
                actor.client_id,
                "workspace.create",
                &format!("workspace:{id}"),
                ts,
            )?;
            Ok::<_, Error>(WorkspaceInfo {
                id,
                kind: "team".into(),
                name: name.into(),
                slug,
                role: WorkspaceRole::Owner,
                agent_write: "on".into(),
            })
        })
    }

    fn require_workspace_admin(&self, actor: &Actor, workspace: Id) -> Result<WorkspaceCtx> {
        require_user(actor)?;
        let ctx = self.workspace_ctx(actor, Some(workspace))?;
        if ctx.role < WorkspaceRole::Admin {
            return Err(Error::Forbidden(Scope::Admin));
        }
        Ok(ctx)
    }

    pub(crate) fn team_only(&self, workspace: Id) -> Result<()> {
        let ws = self
            .store
            .read(|repo| repo.workspace_by_id(workspace))?
            .ok_or(Error::NotFound)?;
        if ws.kind != "team" {
            return Err(Error::conflict("only team workspaces have members", None));
        }
        Ok(())
    }

    pub fn list_members(&self, actor: &Actor, workspace: Id) -> Result<Vec<Member>> {
        require_user(actor)?;
        self.workspace_ctx(actor, Some(workspace))?;
        let rows = self.store.read(|repo| repo.members_of(workspace))?;
        Ok(rows.into_iter().filter_map(member).collect())
    }

    /// Fügt ein bestehendes Konto (E-Mail) hinzu oder ändert dessen Rolle. Admins dürfen
    /// bis `admin` vergeben, `owner` nur Owner.
    pub fn set_member(
        &self,
        actor: &Actor,
        workspace: Id,
        email: &str,
        role: WorkspaceRole,
    ) -> Result<()> {
        let ctx = self.require_workspace_admin(actor, workspace)?;
        self.team_only(workspace)?;
        if role == WorkspaceRole::Owner && ctx.role != WorkspaceRole::Owner {
            return Err(Error::Forbidden(Scope::Admin));
        }
        let email = email.trim().to_lowercase();
        let ts = now();
        self.store.write(|repo| {
            let user = repo.user_by_email(&email)?.ok_or(Error::NotFound)?;
            if let Some(current) = repo.membership(workspace, user.id)? {
                let current = WorkspaceRole::parse(&current.role);
                if current == Some(WorkspaceRole::Owner) && ctx.role != WorkspaceRole::Owner {
                    return Err(Error::Forbidden(Scope::Admin));
                }
                if current == Some(WorkspaceRole::Owner)
                    && role != WorkspaceRole::Owner
                    && repo.count_owners(workspace)? <= 1
                {
                    return Err(Error::conflict(
                        "a workspace needs at least one owner",
                        None,
                    ));
                }
            }
            repo.upsert_membership(workspace, user.id, role.as_str(), ts)?;
            repo.insert_audit(
                workspace,
                actor.client_id,
                "workspace.member.set",
                &format!("user:{}:{}", user.id, role.as_str()),
                ts,
            )?;
            Ok(())
        })
    }

    /// Entfernt ein Mitglied; man darf sich selbst verlassen, solange ein Owner bleibt.
    pub fn remove_member(&self, actor: &Actor, workspace: Id, user: Id) -> Result<()> {
        require_user(actor)?;
        self.team_only(workspace)?;
        let ctx = self.workspace_ctx(actor, Some(workspace))?;
        if user != ctx.user_id && ctx.role < WorkspaceRole::Admin {
            return Err(Error::Forbidden(Scope::Admin));
        }
        let ts = now();
        self.store.write(|repo| {
            let target = repo.membership(workspace, user)?.ok_or(Error::NotFound)?;
            let is_owner = target.role == "owner";
            if is_owner && ctx.role != WorkspaceRole::Owner {
                return Err(Error::Forbidden(Scope::Admin));
            }
            if is_owner && repo.count_owners(workspace)? <= 1 {
                return Err(Error::conflict(
                    "a workspace needs at least one owner",
                    None,
                ));
            }
            repo.delete_membership(workspace, user)?;
            repo.insert_audit(
                workspace,
                actor.client_id,
                "workspace.member.remove",
                &format!("user:{user}"),
                ts,
            )?;
            Ok(())
        })
    }
}

/// Darf die Verbindung des Actors in diesem Team arbeiten? Nutzer immer, Agenten nur mit Freigabe.
fn agent_allowed(repo: &blossom_store::Repo<'_>, actor: &Actor, workspace: Id) -> Result<bool> {
    if actor.source != Source::Agent {
        return Ok(true);
    }
    match actor.client_id {
        Some(client) => Ok(repo.agent_granted(client, workspace)?),
        None => Ok(false),
    }
}

impl Service {
    /// Team-Workspaces, in denen die Agent-Verbindung arbeiten darf. Nur der Nutzer.
    pub fn client_workspaces(&self, actor: &Actor, client: Id) -> Result<Vec<Id>> {
        require_user(actor)?;
        self.store.read(|repo| {
            repo.get_client(actor.owner_id, client)?
                .ok_or(Error::NotFound)?;
            Ok(repo.agent_grants(client)?)
        })
    }

    /// Ersetzt die Freigaben einer Agent-Verbindung. Nur Teams, in denen der Nutzer Mitglied ist.
    /// Nur der Nutzer, nie ein Agent.
    pub fn set_client_workspaces(
        &self,
        actor: &Actor,
        client: Id,
        workspaces: &[Id],
    ) -> Result<Vec<Id>> {
        require_user(actor)?;
        let mut unique = workspaces.to_vec();
        unique.sort();
        unique.dedup();
        let ts = now();
        self.store.write(|repo| {
            repo.get_client(actor.owner_id, client)?
                .ok_or(Error::NotFound)?;
            for ws in &unique {
                let team = repo.workspace_by_id(*ws)?.is_some_and(|w| w.kind == "team");
                if !team || repo.membership(*ws, actor.owner_id)?.is_none() {
                    return Err(Error::NotFound);
                }
            }
            repo.set_agent_grants(client, &unique, ts)?;
            repo.insert_audit(
                actor.owner_id,
                actor.client_id,
                "client.workspaces",
                &format!("client:{client}:{}", unique.len()),
                ts,
            )?;
            Ok(unique)
        })
    }

    /// Team-Richtlinie für Agenten setzen (`on` oder `off`). Admin oder Owner des Teams.
    pub fn set_agent_write(&self, actor: &Actor, workspace: Id, value: &str) -> Result<()> {
        require_user(actor)?;
        if !matches!(value, "on" | "off") {
            return Err(ValidationError::new("agent_write", "must be on or off").into());
        }
        self.require_workspace_admin(actor, workspace)?;
        self.team_only(workspace)?;
        let ts = now();
        self.store.write(|repo| {
            repo.set_agent_write_policy(workspace, value, ts)?;
            repo.insert_audit(
                workspace,
                actor.client_id,
                "workspace.agent_write",
                &format!("policy:{value}"),
                ts,
            )?;
            Ok(())
        })
    }
}

pub(crate) fn require_user(actor: &Actor) -> Result<()> {
    if crate::server_config::is_user(actor) {
        Ok(())
    } else {
        Err(Error::UserOnly)
    }
}
