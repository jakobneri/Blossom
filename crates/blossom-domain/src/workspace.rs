use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::Id;

/// Rolle eines Nutzers in einem Workspace (business-spec §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceRole {
    Guest,
    Member,
    Admin,
    Owner,
}

impl WorkspaceRole {
    pub fn as_str(self) -> &'static str {
        match self {
            WorkspaceRole::Guest => "guest",
            WorkspaceRole::Member => "member",
            WorkspaceRole::Admin => "admin",
            WorkspaceRole::Owner => "owner",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [Self::Guest, Self::Member, Self::Admin, Self::Owner]
            .into_iter()
            .find(|r| r.as_str() == s)
    }

    /// Darf Inhalte schreiben (guest liest nur).
    pub fn can_write(self) -> bool {
        self >= WorkspaceRole::Member
    }
}

/// Geprüfter Zugriff auf genau einen Workspace. Nur der Service erzeugt ihn
/// (`Service::workspace_ctx`) nach Membership-Prüfung; Fachlogik liest `workspace_id` nur von hier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkspaceCtx {
    pub workspace_id: Id,
    pub user_id: Id,
    pub role: WorkspaceRole,
}
