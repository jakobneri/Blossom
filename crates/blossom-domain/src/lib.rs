//! Typen, IDs (UUIDv7), Validierung, Fehler. Kein I/O.

mod actor;
mod code_graph;
mod entity;
mod error;
mod id;
mod knowledge;
mod note;
mod path;
mod rights;
mod serde_util;
mod time;
mod weg;
mod workspace;

pub use actor::{Actor, Scope};
pub use code_graph::{
    CodeConfidence, CodeEdge, CodeGraph, CodeNode, MAX_CODE_GRAPH_META_LEN,
    MAX_CODE_GRAPH_NAME_LEN, MAX_CODE_GRAPH_URL_LEN, validate_code_graph_meta,
    validate_code_graph_name,
};
pub use entity::{
    DEFAULT_ENTITY_TYPE, Edge, EdgeOrigin, Entity, EntityRef, MAX_ENTITIES, NodeKind, REL_ABOUT,
    REL_LINKS_TO, REL_MENTIONS, REL_PART_OF, REL_SIMILAR, REL_SUPERSEDES, normalize_entity_name,
    normalize_entity_type, validate_entity_name, validate_relation,
};
pub use error::ValidationError;
pub use id::Id;
pub use knowledge::{
    AddedKnowledge, Duplicate, Knowledge, KnowledgeDetail, KnowledgeKind, KnowledgePatch,
    KnowledgeRef, NewKnowledge, RelatedKnowledge,
};
pub use note::{
    NewNote, Note, NotePatch, NoteSummary, Source, normalize_tags, validate_body, validate_title,
};
pub use path::{FolderPath, INBOX, NotePath, slugify};
pub use rights::{Right, Rights};
pub use time::{Timestamp, now};
pub use weg::{
    MAX_WEG_STEPS, WEG_COLORS, Weg, WegBranch, WegBranchDef, WegDef, WegStep, WegStepDef,
    WegSummary,
};
pub use workspace::{WorkspaceCtx, WorkspaceRole};
