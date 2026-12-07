//! Use-Cases, Autorisierung, Audit. Gemeinsame Schicht für REST und MCP.

mod health;

pub use blossom_store::{Store, StoreError};
pub use health::{DatabaseHealth, EmbedModelState, HealthReport, HealthStatus};

use std::time::Instant;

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
