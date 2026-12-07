//! Messwerte sammeln (ADR 0005). Puffer im Speicher, gebündelt in die Datenbank.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicI64, Ordering},
};

use blossom_domain::{Id, Timestamp, now};
pub use blossom_store::MetricRow;

use crate::{Result, Service};

/// Ab dieser Puffergröße wird sofort geschrieben.
pub const FLUSH_AT: usize = 256;
/// Schutz, falls die Datenbank hängt: mehr Ereignisse werden verworfen.
const MAX_BUFFER: usize = 8192;
const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone)]
pub struct MetricsConfig {
    pub enabled: bool,
    pub retention_days: u32,
    pub store_queries: bool,
}

impl Default for MetricsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            retention_days: 30,
            store_queries: true,
        }
    }
}

pub(crate) struct Recorder {
    pub(crate) cfg: MetricsConfig,
    buf: Mutex<Vec<MetricRow>>,
    /// Weckt den Schreiber: beim ersten Ereignis (Schreiben nach kurzer Wartezeit)
    /// und wenn der Puffer voll ist (sofort).
    wake: Arc<dyn Fn(bool) + Send + Sync>,
    last_compact: AtomicI64,
}

/// Wer hinter einer HTTP-Anfrage steckt. Die Middleware legt den Platz an, die
/// Authentifizierung (REST oder MCP) füllt ihn.
#[derive(Debug, Clone, Default)]
pub struct ActorSlot(Arc<Mutex<Option<RequestActor>>>);

/// Owner und (falls Token) Client einer Anfrage.
pub type RequestActor = (Id, Option<Id>);

impl ActorSlot {
    pub fn set(&self, owner: Id, client: Option<Id>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some((owner, client));
    }

    pub fn get(&self) -> Option<RequestActor> {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Service {
    /// Statistik einschalten. `wake(full)` soll den Schreiber anstoßen, der dann
    /// [`Service::flush_metrics`] aufruft (bei `full` sofort, sonst nach kurzer Wartezeit).
    pub fn with_metrics(
        mut self,
        cfg: MetricsConfig,
        wake: impl Fn(bool) + Send + Sync + 'static,
    ) -> Self {
        if cfg.enabled {
            self.metrics = Some(Arc::new(Recorder {
                cfg,
                buf: Mutex::new(Vec::new()),
                wake: Arc::new(wake),
                last_compact: AtomicI64::new(0),
            }));
        }
        self
    }

    pub fn metrics_enabled(&self) -> bool {
        self.metrics.is_some()
    }

    /// Ereignis puffern; ohne Statistik ein No-op.
    pub fn record(&self, row: MetricRow) {
        let Some(m) = &self.metrics else { return };
        let len = {
            let mut buf = m.buf.lock().unwrap_or_else(|e| e.into_inner());
            if buf.len() >= MAX_BUFFER {
                return;
            }
            buf.push(row);
            buf.len()
        };
        if len == 1 || len == FLUSH_AT {
            (m.wake)(len >= FLUSH_AT);
        }
    }

    /// Puffer in die Datenbank schreiben; höchstens stündlich alte Rohwerte verdichten.
    pub fn flush_metrics(&self) -> Result<usize> {
        let Some(m) = &self.metrics else {
            return Ok(0);
        };
        let rows = std::mem::take(&mut *m.buf.lock().unwrap_or_else(|e| e.into_inner()));
        let ts = now();
        let compact = ts - m.last_compact.load(Ordering::Relaxed) >= HOUR_MS;
        if rows.is_empty() && !compact {
            return Ok(0);
        }
        let retention = i64::from(m.cfg.retention_days.max(1)) * DAY_MS;
        self.store.write(|repo| {
            repo.insert_metrics(&rows)?;
            if compact {
                // Nur ganze Tage verdichten, damit Tageswerte nicht doppelt zählen.
                let cutoff = (ts - retention) / DAY_MS * DAY_MS;
                repo.compact_metrics(cutoff)?;
            }
            Ok::<_, crate::Error>(())
        })?;
        if compact {
            m.last_compact.store(ts, Ordering::Relaxed);
        }
        Ok(rows.len())
    }

    pub(crate) fn store_queries(&self) -> bool {
        self.metrics.as_ref().is_some_and(|m| m.cfg.store_queries)
    }

    pub(crate) fn record_since(&self, row: MetricRow, started: std::time::Instant) {
        if self.metrics.is_some() {
            self.record(MetricRow {
                duration_us: started.elapsed().as_micros() as i64,
                ..row
            });
        }
    }
}

/// Tagesbeginn (UTC) eines Zeitstempels.
pub(crate) fn day_of(ts: Timestamp) -> i64 {
    ts / DAY_MS * DAY_MS
}
