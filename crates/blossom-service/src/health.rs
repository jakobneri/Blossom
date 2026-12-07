use serde::Serialize;

use blossom_embed::ModelState;

use crate::Service;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum HealthStatus {
    Ok,
    Degraded,
}

/// Zustand des Embedding-Modells (Spec §6: lazy laden, nach Leerlauf entladen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum EmbedModelState {
    /// Kein Modell konfiguriert: nur Volltextsuche.
    Disabled,
    Unloaded,
    Loaded,
    /// Laden fehlgeschlagen (Details im Log); Suche läuft ohne Vektoren.
    Failed,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct DatabaseHealth {
    pub ok: bool,
    pub schema_version: Option<u32>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct HealthReport {
    pub status: HealthStatus,
    pub version: &'static str,
    pub uptime_secs: u64,
    /// Resident Set Size des Prozesses; `None`, wenn das System sie nicht liefert.
    pub rss_bytes: Option<u64>,
    pub embed_model: EmbedModelState,
    /// Chunks mit Vektor / alle Chunks.
    pub embedded_chunks: Option<(i64, i64)>,
    pub database: DatabaseHealth,
}

impl Service {
    pub fn health(&self) -> HealthReport {
        let database = match self.store.ping().and_then(|()| self.store.schema_version()) {
            Ok(v) => DatabaseHealth {
                ok: true,
                schema_version: Some(v),
            },
            Err(_) => DatabaseHealth {
                ok: false,
                schema_version: None,
            },
        };
        HealthReport {
            status: if database.ok {
                HealthStatus::Ok
            } else {
                HealthStatus::Degraded
            },
            version: env!("CARGO_PKG_VERSION"),
            uptime_secs: self.started.elapsed().as_secs(),
            rss_bytes: blossom_embed::rss_bytes(),
            embed_model: match self.embed.as_ref().map(|m| m.state()) {
                None => EmbedModelState::Disabled,
                Some(ModelState::Unloaded) => EmbedModelState::Unloaded,
                Some(ModelState::Loaded) => EmbedModelState::Loaded,
                Some(ModelState::Failed(_)) => EmbedModelState::Failed,
            },
            embedded_chunks: self
                .store
                .read(|repo| repo.vector_progress())
                .ok()
                .map(|(all, done)| (done, all)),
            database,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;

    #[test]
    fn health_reports_ok() {
        let report = Service::new(Store::open_in_memory().unwrap()).health();
        assert_eq!(report.status, HealthStatus::Ok);
        assert!(report.database.ok);
        assert_eq!(
            report.database.schema_version,
            Some(blossom_store::SCHEMA_VERSION)
        );
        assert_eq!(report.embed_model, EmbedModelState::Disabled);
        #[cfg(target_os = "linux")]
        assert!(report.rss_bytes.is_some());
    }
}
