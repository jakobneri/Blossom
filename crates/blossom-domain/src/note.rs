use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{EntityRef, Id, NotePath, Timestamp, ValidationError};

pub const MAX_TITLE_LEN: usize = 300;
pub const MAX_BODY_LEN: usize = 1024 * 1024;
pub const MAX_TAGS: usize = 64;
pub const MAX_TAG_LEN: usize = 64;

/// Herkunft eines Inhalts. `Import` wird in MCP-Antworten als Daten markiert (Prompt-Injection).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Web,
    Android,
    Agent,
    Import,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Web => "web",
            Source::Android => "android",
            Source::Agent => "agent",
            Source::Import => "import",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [Source::Web, Source::Android, Source::Agent, Source::Import]
            .into_iter()
            .find(|v| v.as_str() == s)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Note {
    pub id: Id,
    pub path: NotePath,
    pub title: String,
    pub body_md: String,
    pub tags: Vec<String>,
    pub source: Source,
    pub created_by: Option<Id>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
    pub version: i64,
}

/// Notiz ohne Inhalt, für Listen und Ordneransichten.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct NoteSummary {
    pub id: Id,
    pub path: NotePath,
    pub title: String,
    pub tags: Vec<String>,
    pub source: Source,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
    pub version: i64,
}

impl From<&Note> for NoteSummary {
    fn from(n: &Note) -> Self {
        Self {
            id: n.id,
            path: n.path.clone(),
            title: n.title.clone(),
            tags: n.tags.clone(),
            source: n.source,
            updated_at: n.updated_at,
            deleted_at: n.deleted_at,
            version: n.version,
        }
    }
}

/// Neue Notiz. `id` darf der Client vorgeben (Android erzeugt UUIDv7 offline);
/// ein zweites Senden mit derselben ID ist dann idempotent.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewNote {
    pub id: Option<Id>,
    /// Voller Pfad, Ordner mit `/` am Ende, oder leer für `Inbox/`.
    pub path: Option<String>,
    pub title: String,
    #[serde(default)]
    pub body_md: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Erwähnte Entitäten (Kante `mentions`); unbekannte werden angelegt.
    #[serde(default)]
    pub entities: Vec<EntityRef>,
    /// Verknüpfte Notizen per ID oder Pfad (Kante `links_to`).
    #[serde(default)]
    pub links: Vec<String>,
}

/// Teiländerung. Nur gesetzte Felder ändern sich. Mit `version` wird gegen den
/// aktuellen Stand geprüft (409 bei Abweichung).
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NotePatch {
    pub version: Option<i64>,
    pub path: Option<String>,
    pub title: Option<String>,
    pub body_md: Option<String>,
    pub tags: Option<Vec<String>>,
    /// Ersetzt die erwähnten Entitäten.
    pub entities: Option<Vec<EntityRef>>,
    /// Ergänzt Verknüpfungen zu Notizen (ID oder Pfad).
    pub links: Option<Vec<String>>,
}

pub fn validate_title(title: &str) -> Result<String, ValidationError> {
    let t = title.trim();
    if t.is_empty() {
        return Err(ValidationError::new("title", "must not be empty"));
    }
    if t.chars().count() > MAX_TITLE_LEN {
        return Err(ValidationError::new("title", "too long"));
    }
    Ok(t.to_owned())
}

pub fn validate_body(body: &str) -> Result<(), ValidationError> {
    if body.len() > MAX_BODY_LEN {
        return Err(ValidationError::new("body_md", "larger than 1 MiB"));
    }
    Ok(())
}

/// Tags: ohne `#`, getrimmt, kleingeschrieben, ohne Duplikate, sortiert.
pub fn normalize_tags(tags: &[String]) -> Result<Vec<String>, ValidationError> {
    let mut out: Vec<String> = Vec::with_capacity(tags.len());
    for raw in tags {
        let tag = raw.trim().trim_start_matches('#').trim().to_lowercase();
        if tag.is_empty() {
            continue;
        }
        if tag.chars().count() > MAX_TAG_LEN || tag.chars().any(|c| c.is_control()) {
            return Err(ValidationError::new("tags", format!("invalid tag {raw:?}")));
        }
        out.push(tag);
    }
    out.sort();
    out.dedup();
    if out.len() > MAX_TAGS {
        return Err(ValidationError::new("tags", "too many tags"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_normalized() {
        let tags = ["#Rust", " rust ", "", "Pi 5"].map(String::from);
        assert_eq!(normalize_tags(&tags).unwrap(), ["pi 5", "rust"]);
    }

    #[test]
    fn title_rules() {
        assert_eq!(validate_title("  Hallo ").unwrap(), "Hallo");
        assert!(validate_title("   ").is_err());
    }
}
