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
    /// ID eines alten Wissenseintrags, der durch diesen neuen Fakt abgelöst wird (ADR 0013).
    pub supersedes: Option<Id>,
}

/// Kurzer Verweis auf einen vorangehenden oder ablösenden Wissenseintrag (ADR 0013).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct KnowledgeRef {
    pub id: Id,
    pub preview: String,
}

/// Wissenseintrag mit optionalen Ablöse-Verweisen (`supersedes` / `superseded_by`).
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct KnowledgeDetail {
    #[serde(flatten)]
    pub knowledge: Knowledge,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supersedes: Option<KnowledgeRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<KnowledgeRef>,
}

impl std::ops::Deref for KnowledgeDetail {
    type Target = Knowledge;

    fn deref(&self) -> &Self::Target {
        &self.knowledge
    }
}

/// Verwandter gültiger Wissenseintrag, der beim Anlegen gefunden wurde (ADR 0013).
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct RelatedKnowledge {
    pub id: Id,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub similarity: Option<f64>,
    pub shared_entities: Vec<String>,
}

/// Ergebnis von `add_knowledge`: der neue Eintrag oder, beim Dubletten-Schutz,
/// der vorhandene fast gleiche Eintrag mit `duplicate`.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct AddedKnowledge {
    #[serde(flatten)]
    pub knowledge: Knowledge,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duplicate: Option<Duplicate>,
    pub related: Vec<RelatedKnowledge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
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
    /// Gültig zum Zeitpunkt `ts`: nicht gelöscht und innerhalb `[valid_from, valid_to)`.
    pub fn is_valid_at(&self, ts: Timestamp) -> bool {
        self.deleted_at.is_none()
            && self.valid_from.is_none_or(|f| f <= ts)
            && self.valid_to.is_none_or(|t| t > ts)
    }

    /// Abgelaufen zum Zeitpunkt `ts` (`valid_to <= ts`).
    pub fn is_expired_at(&self, ts: Timestamp) -> bool {
        self.valid_to.is_some_and(|t| t <= ts)
    }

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
