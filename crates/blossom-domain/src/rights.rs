//! Rechte eines Agenten (S1b). Sie schränken die OAuth-Scopes nur ein, erweitern sie nie.
//! Nutzer (Web, Android) sind immer offen; Felder und feste Regeln ändert nur der Nutzer.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::Scope;

/// Ein einzelnes Recht, wie es `right_missing` nennt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Right {
    Read,
    Save,
    Delete,
    Settings,
}

impl Right {
    pub fn as_str(self) -> &'static str {
        match self {
            Right::Read => "read",
            Right::Save => "save",
            Right::Delete => "delete",
            Right::Settings => "settings",
        }
    }

    /// Welches Recht ein Scope voraussetzt (`None`: kein Recht, z. B. `admin`).
    pub fn for_scope(scope: Scope) -> Option<Right> {
        match scope {
            Scope::NotesRead | Scope::KnowledgeRead | Scope::StatsRead => Some(Right::Read),
            Scope::NotesWrite | Scope::KnowledgeWrite => Some(Right::Save),
            Scope::Admin => None,
        }
    }
}

fn yes() -> bool {
    true
}

/// Gespeicherte Rechte. Fehlende Schlüssel gelten als Standard (offen).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Rights {
    #[serde(default = "yes")]
    pub read: bool,
    #[serde(default = "yes")]
    pub save: bool,
    #[serde(default = "yes")]
    pub delete: bool,
    #[serde(default = "yes")]
    pub settings: bool,
    /// Je Workspace-ID die sichtbaren Feld-IDs; fehlt ein Workspace, sind alle sichtbar.
    #[serde(default)]
    pub fields: BTreeMap<String, Vec<String>>,
    #[serde(default = "yes")]
    pub unassigned: bool,
}

impl Default for Rights {
    fn default() -> Self {
        Self::open()
    }
}

impl Rights {
    pub fn open() -> Self {
        Self {
            read: true,
            save: true,
            delete: true,
            settings: true,
            fields: BTreeMap::new(),
            unassigned: true,
        }
    }

    pub fn allows(&self, right: Right) -> bool {
        match right {
            Right::Read => self.read,
            Right::Save => self.save,
            Right::Delete => self.delete,
            Right::Settings => self.settings,
        }
    }

    /// Ob ein Feld in einem Workspace sichtbar ist.
    pub fn field_visible(&self, workspace: &str, field: &str) -> bool {
        self.fields
            .get(workspace)
            .is_none_or(|list| list.iter().any(|f| f == field))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_keys_are_open_and_unknown_keys_fail() {
        let r: Rights = serde_json::from_str(r#"{"delete": false}"#).unwrap();
        assert!(r.read && r.save && r.settings && r.unassigned && !r.delete);
        assert!(serde_json::from_str::<Rights>(r#"{"admin": true}"#).is_err());
    }

    #[test]
    fn fields_are_per_workspace() {
        let mut r = Rights::open();
        r.fields.insert("w1".into(), vec!["a".into()]);
        assert!(r.field_visible("w1", "a"));
        assert!(!r.field_visible("w1", "b"));
        assert!(r.field_visible("w2", "b"));
    }
}
