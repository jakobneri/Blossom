//! Workspace-Zugriff (ADR 0021): jede Fachlogik geht über einen geprüften `WorkspaceCtx`.

use blossom_domain::{Actor, Id, WorkspaceCtx, WorkspaceRole};
use blossom_store::WorkspaceRow;

use crate::{Error, Result, Service};

/// Workspace samt eigener Rolle.
#[derive(Debug, Clone)]
pub struct WorkspaceInfo {
    pub id: Id,
    pub kind: String,
    pub name: String,
    pub slug: String,
    pub role: WorkspaceRole,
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
                out.push(WorkspaceInfo {
                    id,
                    kind,
                    name,
                    slug,
                    role,
                });
            }
            Ok(out)
        })
    }
}
