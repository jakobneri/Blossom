//! Code-Graphen aus Graphify-Exports (ADR 0010).

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{Id, Timestamp, ValidationError};

pub const MAX_CODE_GRAPH_NAME_LEN: usize = 200;
pub const MAX_CODE_GRAPH_URL_LEN: usize = 500;
pub const MAX_CODE_GRAPH_META_LEN: usize = 100;

/// Konfidenz einer Kante im Code-Graph (Graphify-Konvention).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ToSchema,
)]
#[serde(rename_all = "UPPERCASE")]
pub enum CodeConfidence {
    Ambiguous,
    Inferred,
    Extracted,
}

impl CodeConfidence {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Extracted => "EXTRACTED",
            Self::Inferred => "INFERRED",
            Self::Ambiguous => "AMBIGUOUS",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "EXTRACTED" => Some(Self::Extracted),
            "INFERRED" => Some(Self::Inferred),
            "AMBIGUOUS" => Some(Self::Ambiguous),
            _ => None,
        }
    }
}

/// Metadaten eines importierten Code-Graphen (ein Repo = eine Node im Hauptgraph).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CodeGraph {
    pub id: Id,
    pub name: String,
    pub repo_url: Option<String>,
    pub built_at_commit: Option<String>,
    pub graphify_version: Option<String>,
    pub entity_id: Option<Id>,
    pub node_count: u32,
    pub edge_count: u32,
    pub version: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
}

/// Ein Symbol- oder Datei-Knoten innerhalb eines Code-Graphen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CodeNode {
    pub key: String,
    pub label: String,
    pub kind: String,
    pub source_file: Option<String>,
    pub source_location: Option<String>,
    pub community: Option<i64>,
    /// Signatur des Symbols (eine Zeile), wenn der Graph sie kennt.
    #[serde(default)]
    pub signature: Option<String>,
    /// Erste Zeile der Dokumentation, wenn der Graph sie kennt.
    #[serde(default)]
    pub doc: Option<String>,
}

/// Eine gerichtete Kante innerhalb eines Code-Graphen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CodeEdge {
    pub src_key: String,
    pub dst_key: String,
    pub relation: String,
    pub confidence: CodeConfidence,
}

/// Validiert den Namen eines Code-Graphen (getrimmt, nicht leer, keine Steuerzeichen).
pub fn validate_code_graph_name(name: &str) -> Result<String, ValidationError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(ValidationError::new("name", "must not be empty"));
    }
    if trimmed.chars().count() > MAX_CODE_GRAPH_NAME_LEN || trimmed.chars().any(char::is_control) {
        return Err(ValidationError::new(
            "name",
            format!("invalid name {name:?}"),
        ));
    }
    Ok(trimmed.to_owned())
}

/// Validiert ein optionales Metadatenfeld (`repo_url`, `built_at_commit`). Leerer Text wird `None`.
pub fn validate_code_graph_meta(
    field: &'static str,
    value: Option<&str>,
    max_len: usize,
) -> Result<Option<String>, ValidationError> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > max_len || trimmed.chars().any(char::is_control) {
        return Err(ValidationError::new(field, format!("invalid {field}")));
    }
    Ok(Some(trimmed.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confidence_roundtrip() {
        for c in [
            CodeConfidence::Extracted,
            CodeConfidence::Inferred,
            CodeConfidence::Ambiguous,
        ] {
            assert_eq!(CodeConfidence::parse(c.as_str()), Some(c));
        }
        assert_eq!(
            CodeConfidence::parse("extracted"),
            Some(CodeConfidence::Extracted)
        );
        assert_eq!(CodeConfidence::parse("unknown"), None);
    }

    #[test]
    fn name_validation() {
        assert_eq!(validate_code_graph_name("  Blossom  ").unwrap(), "Blossom");
        assert!(validate_code_graph_name("   ").is_err());
        assert!(validate_code_graph_name("bad\nname").is_err());
    }
}
