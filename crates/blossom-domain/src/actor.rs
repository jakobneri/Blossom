use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{Id, Right, Rights, Source};

/// Berechtigungen (Spec §11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
pub enum Scope {
    #[serde(rename = "notes:read")]
    NotesRead,
    #[serde(rename = "notes:write")]
    NotesWrite,
    #[serde(rename = "knowledge:read")]
    KnowledgeRead,
    #[serde(rename = "knowledge:write")]
    KnowledgeWrite,
    /// Statistik lesen (`/stats`), ohne die übrigen Verwaltungsrechte (ADR 0007).
    #[serde(rename = "stats:read")]
    StatsRead,
    #[serde(rename = "admin")]
    Admin,
}

impl Scope {
    pub const ALL: [Scope; 6] = [
        Scope::NotesRead,
        Scope::NotesWrite,
        Scope::KnowledgeRead,
        Scope::KnowledgeWrite,
        Scope::StatsRead,
        Scope::Admin,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Scope::NotesRead => "notes:read",
            Scope::NotesWrite => "notes:write",
            Scope::KnowledgeRead => "knowledge:read",
            Scope::KnowledgeWrite => "knowledge:write",
            Scope::StatsRead => "stats:read",
            Scope::Admin => "admin",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scope| scope.as_str() == s)
    }
}

/// Wer handelt: Besitzer der Daten, Client (für Audit/Revision) und gewährte Scopes.
/// Wird von der Auth-Schicht gebaut; die Service-Schicht prüft nur dagegen.
#[derive(Debug, Clone)]
pub struct Actor {
    pub owner_id: Id,
    pub client_id: Option<Id>,
    /// Herkunft neuer Inhalte (web/android/agent).
    pub source: Source,
    pub scopes: Vec<Scope>,
    /// Rechte eines Agenten; für Nutzer immer offen.
    pub rights: Rights,
}

impl Actor {
    /// Workspace, auf dem der Actor arbeitet. Solange es nur persönliche Workspaces gibt (B0),
    /// ist das die ID des Nutzers; `owner_id` der Inhaltstabellen ist die `workspace_id`.
    pub fn workspace_id(&self) -> Id {
        self.owner_id
    }

    /// Scope vorhanden **und** vom Recht des Clients erlaubt.
    pub fn has(&self, scope: Scope) -> bool {
        self.has_scope(scope) && Right::for_scope(scope).is_none_or(|r| self.rights.allows(r))
    }

    /// Nur der Scope, ohne die Rechte des Clients.
    pub fn has_scope(&self, scope: Scope) -> bool {
        self.scopes.contains(&scope) || self.scopes.contains(&Scope::Admin)
    }

    pub fn has_right(&self, right: Right) -> bool {
        self.rights.allows(right)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_implies_all() {
        let actor = Actor {
            owner_id: Id::new(),
            client_id: None,
            source: Source::Web,
            scopes: vec![Scope::Admin],
            rights: Rights::open(),
        };
        assert!(actor.has(Scope::KnowledgeWrite));
    }

    #[test]
    fn scope_strings_roundtrip() {
        for scope in Scope::ALL {
            assert_eq!(Scope::parse(scope.as_str()), Some(scope));
        }
        assert_eq!(Scope::parse("root"), None);
    }
}
