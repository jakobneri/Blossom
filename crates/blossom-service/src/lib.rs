//! Use-Cases, Autorisierung, Audit. Gemeinsame Schicht für REST und MCP.

mod health;

pub use health::{EmbedModelState, HealthReport, HealthStatus};

use std::time::Instant;

/// Einstiegspunkt der Service-Schicht. REST (`blossom-api`) und MCP (`blossom-mcp`)
/// halten eine geteilte Instanz und rufen nur hierüber Logik auf.
#[derive(Debug)]
pub struct Service {
    started: Instant,
}

impl Service {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
        }
    }
}

impl Default for Service {
    fn default() -> Self {
        Self::new()
    }
}
