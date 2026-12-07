//! Typen, IDs (UUIDv7), Validierung, Fehler. Kein I/O.

mod actor;
mod error;
mod id;
mod knowledge;
mod note;
mod path;
mod serde_util;
mod time;

pub use actor::{Actor, Scope};
pub use error::ValidationError;
pub use id::Id;
pub use knowledge::{Knowledge, KnowledgeKind, KnowledgePatch, NewKnowledge};
pub use note::{
    NewNote, Note, NotePatch, NoteSummary, Source, normalize_tags, validate_body, validate_title,
};
pub use path::{FolderPath, INBOX, NotePath, slugify};
pub use time::{Timestamp, now};
