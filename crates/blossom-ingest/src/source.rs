//! Neutrales Format zwischen Quellen und Service (ADR 0022).
//!
//! Eine Quelle listet ihre Einträge billig (Schlüssel, Pfad, Hash) und liefert Texte erst
//! auf Anfrage. So kann der Service Unverändertes überspringen, ohne es zu laden.

use blossom_domain::{EntityRef, Id, KnowledgeKind, Timestamp};

use crate::vault::ParsedVault;

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct SourceError(pub String);

#[derive(Debug, Clone, PartialEq)]
pub struct SourceNote {
    /// Stabile Kennung in der Quelle (Vault-Pfad, ID auf dem anderen Server).
    pub key: String,
    /// Relativer Pfad mit `.md`.
    pub path: String,
    pub title: String,
    pub tags: Vec<String>,
    /// Ändert sich genau dann, wenn sich der Eintrag in der Quelle ändert.
    pub hash: String,
    /// Text, falls schon geladen; sonst über [`ImportSource::load_body`].
    pub body: Option<String>,
    pub entities: Vec<EntityRef>,
    /// ID, unter der das Objekt neu angelegt werden soll (Backup: ursprüngliche ID).
    pub preferred_id: Option<Id>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SourceKnowledge {
    pub key: String,
    pub hash: String,
    pub content: String,
    pub kind: KnowledgeKind,
    pub scope: Option<String>,
    pub confidence: Option<f64>,
    pub source_ref: Option<String>,
    pub valid_from: Option<Timestamp>,
    pub valid_to: Option<Timestamp>,
    pub entities: Vec<EntityRef>,
    pub preferred_id: Option<Id>,
}

pub trait ImportSource: Send {
    /// Quellart für `import_map` (`vault`, `blossom:<host>`).
    fn kind(&self) -> String;
    fn notes(&self) -> Result<Vec<SourceNote>, SourceError>;
    fn load_body(&self, note: &SourceNote) -> Result<String, SourceError>;
    fn knowledge(&self) -> Result<Vec<SourceKnowledge>, SourceError> {
        Ok(Vec::new())
    }
    /// Zählwerte für den Bericht (übersprungene Anhänge usw.).
    fn skipped(&self) -> Skipped {
        Skipped::default()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Skipped {
    pub attachments: usize,
    pub hidden: usize,
    pub unreadable: usize,
}

/// Obsidian-Vault oder Markdown-ZIP.
pub struct VaultSource(pub ParsedVault);

impl ImportSource for VaultSource {
    fn kind(&self) -> String {
        crate::vault::SOURCE_KIND.to_owned()
    }

    fn notes(&self) -> Result<Vec<SourceNote>, SourceError> {
        Ok(self
            .0
            .notes
            .iter()
            .map(|n| SourceNote {
                key: n.key.clone(),
                path: n.path.clone(),
                title: n.title.clone(),
                tags: n.tags.clone(),
                hash: n.hash.clone(),
                body: Some(n.body.clone()),
                entities: Vec::new(),
                preferred_id: None,
            })
            .collect())
    }

    fn load_body(&self, note: &SourceNote) -> Result<String, SourceError> {
        note.body
            .clone()
            .ok_or_else(|| SourceError("note has no body".into()))
    }

    fn skipped(&self) -> Skipped {
        Skipped {
            attachments: self.0.skipped.attachments,
            hidden: self.0.skipped.hidden,
            unreadable: self.0.skipped.unreadable,
        }
    }
}
