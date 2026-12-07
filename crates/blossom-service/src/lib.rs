//! Use-Cases, Autorisierung, Audit. Gemeinsame Schicht für REST und MCP.
//!
//! Alle Methoden sind synchron (SQLite); async-Aufrufer nutzen `spawn_blocking`.
//! Jede Änderung schreibt eine `revision` und einen `audit`-Eintrag in derselben
//! Transaktion. Löschen ist Soft-Delete.

mod audit;
mod error;
mod folders;
mod graph;
mod health;
mod knowledge;
mod notes;
pub mod oauth;
mod session;
mod tokens;
mod users;

pub use audit::AuditEntry;
pub use blossom_domain as domain;
pub use blossom_store::{Store, StoreError};
pub use error::{Error, Result};
pub use folders::{FolderEntry, FolderListing};
pub use graph::{EntityDetail, NodeRef, Relation, SearchHit, SearchQuery, SearchScope};
pub use health::{DatabaseHealth, EmbedModelState, HealthReport, HealthStatus};
pub use knowledge::KnowledgeQuery;
pub use notes::{NoteQuery, Revision};
pub use session::{
    GoogleIdentity, NewSession, SESSION_COOKIE, SESSION_TTL_MS, SessionAuth, SessionInfo,
};
pub use tokens::{Client, ClientKind};

use std::time::Instant;

use blossom_domain::{Actor, Scope};

pub(crate) const DEFAULT_LIMIT: u32 = 100;
pub(crate) const MAX_LIMIT: u32 = 1000;

/// Einstiegspunkt der Service-Schicht. REST (`blossom-api`) und MCP (`blossom-mcp`)
/// halten eine geteilte Instanz und rufen nur hierüber Logik auf.
#[derive(Debug)]
pub struct Service {
    store: Store,
    started: Instant,
}

impl Service {
    pub fn new(store: Store) -> Self {
        Self {
            store,
            started: Instant::now(),
        }
    }
}

impl Service {
    /// Snapshot der Datenbank für Backup und Deploy (Spec §16).
    pub fn snapshot(&self, dest: &std::path::Path) -> Result<()> {
        Ok(self.store.snapshot(dest)?)
    }
}

pub(crate) fn require(actor: &Actor, scope: Scope) -> Result<()> {
    if actor.has(scope) {
        Ok(())
    } else {
        Err(Error::Forbidden(scope))
    }
}

pub(crate) fn clamp_limit(limit: Option<u32>) -> u32 {
    limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
}
