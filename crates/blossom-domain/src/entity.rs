//! Entitäten und Kanten (Spec §7, §8).

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{Id, Timestamp, ValidationError};

pub const MAX_ENTITY_NAME_LEN: usize = 200;
pub const MAX_ENTITIES: usize = 64;
pub const MAX_RELATION_LEN: usize = 64;
/// Typ, wenn ein Agent keinen nennt.
pub const DEFAULT_ENTITY_TYPE: &str = "concept";

/// Eine Person, ein Ort, ein Projekt, ein Konzept … Notizen und Wissen verweisen darauf.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Entity {
    pub id: Id,
    pub name: String,
    #[serde(rename = "type")]
    pub entity_type: String,
    pub aliases: Vec<String>,
    pub summary: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub version: i64,
}

/// Verweis auf eine Entität beim Schreiben: Name (+ Typ). Existiert sie, wird sie
/// wiederverwendet (exakter normalisierter Name oder Alias), sonst angelegt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct EntityRef {
    pub name: String,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub entity_type: Option<String>,
}

/// Knotenarten im Graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    Note,
    Knowledge,
    Entity,
    Tag,
    Code,
}

impl NodeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Knowledge => "knowledge",
            Self::Entity => "entity",
            Self::Tag => "tag",
            Self::Code => "code",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [
            Self::Note,
            Self::Knowledge,
            Self::Entity,
            Self::Tag,
            Self::Code,
        ]
        .into_iter()
        .find(|k| k.as_str() == s)
    }
}

/// Wer eine Kante gesetzt hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum EdgeOrigin {
    User,
    Agent,
    System,
    Llm,
}

impl EdgeOrigin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Agent => "agent",
            Self::System => "system",
            Self::Llm => "llm",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [Self::User, Self::Agent, Self::System, Self::Llm]
            .into_iter()
            .find(|k| k.as_str() == s)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Edge {
    pub id: Id,
    pub src_kind: NodeKind,
    pub src_id: Id,
    pub dst_kind: NodeKind,
    pub dst_id: Id,
    pub relation: String,
    pub weight: f64,
    pub origin: EdgeOrigin,
    pub created_at: Timestamp,
}

/// Kantentypen mit fester Bedeutung (Spec §8).
pub const REL_MENTIONS: &str = "mentions";
/// Oberthema: Entität `part_of` Entität (ADR 0017).
pub const REL_PART_OF: &str = "part_of";
pub const REL_LINKS_TO: &str = "links_to";
pub const REL_SIMILAR: &str = "similar";
pub const REL_ABOUT: &str = "about";
pub const REL_SUPERSEDES: &str = "supersedes";

/// Für Entity-Resolution ohne LLM: klein, Leerraum zusammengefasst.
pub fn normalize_entity_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn validate_entity_name(name: &str) -> Result<String, ValidationError> {
    let n = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() {
        return Err(ValidationError::new("entities", "name must not be empty"));
    }
    if n.chars().count() > MAX_ENTITY_NAME_LEN || n.chars().any(char::is_control) {
        return Err(ValidationError::new(
            "entities",
            format!("invalid name {name:?}"),
        ));
    }
    Ok(n)
}

/// Entitätstyp: kleingeschrieben, Buchstaben/Ziffern/`_`/`-`, Default `concept`.
pub fn normalize_entity_type(t: Option<&str>) -> Result<String, ValidationError> {
    let t = t.map(str::trim).filter(|t| !t.is_empty());
    let Some(t) = t else {
        return Ok(DEFAULT_ENTITY_TYPE.to_owned());
    };
    let t = t.to_lowercase();
    if t.chars().count() > 40
        || !t
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
    {
        return Err(ValidationError::new(
            "entities",
            format!("invalid type {t:?}"),
        ));
    }
    Ok(t)
}

/// Relation einer Kante: snake_case, `similar` und `tagged` setzt nur das System.
pub fn validate_relation(rel: &str) -> Result<String, ValidationError> {
    let r = rel.trim().to_lowercase().replace([' ', '-'], "_");
    let ok = !r.is_empty()
        && r.len() <= MAX_RELATION_LEN
        && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !ok {
        return Err(ValidationError::new(
            "relation",
            "use 1-64 characters a-z, 0-9, _ (e.g. works_on)",
        ));
    }
    if r == "similar" || r == "tagged" {
        return Err(ValidationError::new("relation", "reserved for the system"));
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_names() {
        assert_eq!(normalize_entity_name("  Alex   Muster "), "alex muster");
        assert_eq!(
            validate_entity_name(" Raspberry  Pi ").unwrap(),
            "Raspberry Pi"
        );
        assert!(validate_entity_name("  ").is_err());
    }

    #[test]
    fn relations() {
        assert_eq!(validate_relation("Works On").unwrap(), "works_on");
        assert!(validate_relation("similar").is_err());
        assert!(validate_relation("a;b").is_err());
        assert_eq!(normalize_entity_type(None).unwrap(), "concept");
        assert_eq!(normalize_entity_type(Some("Person")).unwrap(), "person");
    }
}
