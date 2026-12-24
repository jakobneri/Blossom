use blossom_domain::{Entity, Id, Scope, ValidationError};
use blossom_store::StoreError;
use serde::Serialize;
use utoipa::ToSchema;

/// Eine von mehreren Entitäten, die auf denselben Namen passen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct EntityCandidate {
    pub id: Id,
    pub name: String,
    #[serde(rename = "type")]
    pub entity_type: String,
    /// Bei Themen: das Feld, in dem sie liegen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
}

impl From<Entity> for EntityCandidate {
    fn from(e: Entity) -> Self {
        Self {
            id: e.id,
            name: e.name,
            entity_type: e.entity_type,
            field: None,
        }
    }
}

/// Ein Eintrag mit veralteter Version in einer Sammel-Anfrage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ConflictItem {
    pub kind: String,
    pub id: Id,
    pub current_version: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not found")]
    NotFound,
    #[error("missing or invalid credentials")]
    Unauthorized,
    #[error("this account is not allowed to sign in")]
    AccountNotAllowed,
    /// Versionskonflikt oder belegter Pfad. `current_version` hilft dem Client beim Neuladen.
    #[error("conflict: {message}")]
    Conflict {
        message: String,
        current_version: Option<i64>,
    },
    /// Sammel-Anfrage: einzelne Einträge haben eine neuere Version; nichts wurde geändert.
    #[error("{} entries changed since they were read", .0.len())]
    Conflicts(Vec<ConflictItem>),
    /// Zurücknehmen einer Einstellungs-Änderung, deren Schlüssel sich seitdem geändert haben.
    #[error("conflict: {message}")]
    UndoConflict {
        message: String,
        current_version: i64,
        conflicting_keys: Vec<String>,
    },
    /// Ein Name passt auf mehrere Entitäten. Der Server rät nicht, der Aufrufer nennt eine ID.
    #[error("name matches {} entities, use an id", .candidates.len())]
    Ambiguous { candidates: Vec<EntityCandidate> },
    /// Im Zielfeld gibt es schon ein Thema mit diesem Namen; die Oberfläche bietet Zusammenlegen an.
    #[error("a topic with this name already exists in that field")]
    TopicExists { existing: Id },
    /// Nur der Nutzer darf das, kein Agent (z. B. Felder anlegen).
    #[error("only the user may do this, not an agent")]
    UserOnly,
    /// Ein Feld, das verschwinden soll, enthält noch Themen oder Einträge.
    #[error("field still contains topics or entries")]
    FieldNotEmpty {
        field: String,
        topics: i64,
        entries: i64,
    },
    #[error("invalid input: {0}")]
    Validation(#[from] ValidationError),
    #[error("missing scope {}", .0.as_str())]
    Forbidden(Scope),
    /// Dem Client fehlt ein Recht (S1b), unabhängig von seinen Scopes.
    #[error("client has no right to {0}")]
    RightMissing(&'static str),
    /// Vom Nutzer gesperrte Einträge (S1b): Agenten dürfen sie nicht ändern.
    #[error("locked by the user, ask before changing")]
    Locked { entries: Vec<LockedEntry> },
    /// Hochgeladene Datei über dem Limit.
    #[error("file exceeds the limit of {max_bytes} bytes")]
    TooLarge { max_bytes: u64 },
    /// Der Inhalt einer Datei ist keine erlaubte Art.
    #[error("content is not a woff2, woff, ttf or otf font")]
    UnsupportedType,
    /// Die `config.toml` ist nicht beschreibbar (z. B. im Container).
    #[error("the config file is read-only")]
    ReadOnly,
    /// Die verknüpfte Instanz ist nicht erreichbar oder antwortet unbrauchbar.
    #[error("linked server: {0}")]
    Upstream(String),
    #[error(transparent)]
    Store(StoreError),
}

impl From<StoreError> for Error {
    fn from(e: StoreError) -> Self {
        match e {
            StoreError::NotFound => Error::NotFound,
            other => Error::Store(other),
        }
    }
}

impl Error {
    pub(crate) fn conflict(message: impl Into<String>, current_version: Option<i64>) -> Self {
        Self::Conflict {
            message: message.into(),
            current_version,
        }
    }

    /// Für Aufrufer außerhalb des Service (z. B. abgebrochene Tasks).
    pub fn internal_task(message: impl std::fmt::Display) -> Self {
        Self::internal(message)
    }

    pub(crate) fn internal(message: impl std::fmt::Display) -> Self {
        Self::Store(StoreError::Internal(message.to_string()))
    }
}

/// Ein gesperrter Eintrag in `Error::Locked`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
pub struct LockedEntry {
    /// `note` oder `knowledge`.
    pub kind: String,
    #[schema(value_type = String)]
    pub id: blossom_domain::Id,
}

pub type Result<T> = std::result::Result<T, Error>;

/// Optimistic Locking: eine angegebene Version muss der aktuellen entsprechen.
pub(crate) fn check_version(expected: Option<i64>, current: i64) -> Result<()> {
    match expected {
        Some(v) if v != current => Err(Error::conflict(
            format!("version {v} is stale, current version is {current}"),
            Some(current),
        )),
        _ => Ok(()),
    }
}
