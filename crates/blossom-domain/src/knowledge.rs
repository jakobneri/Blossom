use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{EntityRef, Id, Timestamp, ValidationError, serde_util::double_option};

pub const MAX_CONTENT_LEN: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum KnowledgeKind {
    #[default]
    Fact,
    Preference,
    Reference,
    Summary,
}

impl KnowledgeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fact => "fact",
            Self::Preference => "preference",
            Self::Reference => "reference",
            Self::Summary => "summary",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [Self::Fact, Self::Preference, Self::Reference, Self::Summary]
            .into_iter()
            .find(|k| k.as_str() == s)
    }
}

/// Agent-Wissen (Spec §7, D8): für Agenten, im Graph sichtbar und korrigierbar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Knowledge {
    pub id: Id,
    pub content: String,
    pub kind: KnowledgeKind,
    pub scope: Option<String>,
    pub confidence: Option<f64>,
    pub source_ref: Option<String>,
    pub created_by: Option<Id>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub valid_from: Option<Timestamp>,
    pub valid_to: Option<Timestamp>,
    pub deleted_at: Option<Timestamp>,
    pub version: i64,
}

#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewKnowledge {
    pub id: Option<Id>,
    pub content: String,
    #[serde(default)]
    pub kind: KnowledgeKind,
    pub scope: Option<String>,
    pub confidence: Option<f64>,
    pub source_ref: Option<String>,
    pub valid_from: Option<Timestamp>,
    pub valid_to: Option<Timestamp>,
    /// Betroffene Entitäten (Kante `mentions`); unbekannte werden angelegt.
    #[serde(default)]
    pub entities: Vec<EntityRef>,
    /// Auch anlegen, wenn es schon einen fast gleichen Eintrag gibt (ADR 0005).
    #[serde(default)]
    pub allow_duplicate: bool,
}

/// Ergebnis von `add_knowledge`: der neue Eintrag oder, beim Dubletten-Schutz,
/// der vorhandene fast gleiche Eintrag mit `duplicate`.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct AddedKnowledge {
    #[serde(flatten)]
    pub knowledge: Knowledge,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duplicate: Option<Duplicate>,
}

/// Hinweis, dass statt eines neuen Eintrags ein vorhandener zurückkommt.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Duplicate {
    /// Kosinus-Ähnlichkeit; 1 bei gleichem Text.
    pub similarity: f64,
    /// `text` (gleicher Text) oder `embedding` (fast gleiche Bedeutung).
    pub reason: String,
    pub hint: String,
}

#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct KnowledgePatch {
    pub version: Option<i64>,
    pub content: Option<String>,
    pub kind: Option<KnowledgeKind>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<String>, nullable)]
    pub scope: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<f64>, nullable)]
    pub confidence: Option<Option<f64>>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<String>, nullable)]
    pub source_ref: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<i64>, nullable)]
    pub valid_from: Option<Option<Timestamp>>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<i64>, nullable)]
    pub valid_to: Option<Option<Timestamp>>,
    /// Ersetzt die betroffenen Entitäten.
    pub entities: Option<Vec<EntityRef>>,
}

impl Knowledge {
    pub fn validate(&self) -> Result<(), ValidationError> {
        let content = self.content.trim();
        if content.is_empty() {
            return Err(ValidationError::new("content", "must not be empty"));
        }
        if content.len() > MAX_CONTENT_LEN {
            return Err(ValidationError::new("content", "larger than 64 KiB"));
        }
        if let Some(c) = self.confidence
            && !(0.0..=1.0).contains(&c)
        {
            return Err(ValidationError::new(
                "confidence",
                "must be between 0 and 1",
            ));
        }
        if let (Some(from), Some(to)) = (self.valid_from, self.valid_to)
            && from > to
        {
            return Err(ValidationError::new(
                "valid_to",
                "must not be before valid_from",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_distinguishes_null_from_missing() {
        let p: KnowledgePatch = serde_json::from_str(r#"{"scope": null}"#).unwrap();
        assert_eq!(p.scope, Some(None));
        assert_eq!(p.source_ref, None);
        let p: KnowledgePatch = serde_json::from_str(r#"{"scope": "work"}"#).unwrap();
        assert_eq!(p.scope, Some(Some("work".into())));
    }
}
