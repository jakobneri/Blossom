use serde::Serialize;

use crate::Service;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HealthStatus {
    Ok,
    Degraded,
}

/// Zustand des Embedding-Modells (Spec §6: lazy laden, nach Leerlauf entladen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EmbedModelState {
    Unloaded,
    Loaded,
}

#[derive(Debug, Clone, Serialize)]
pub struct HealthReport {
    pub status: HealthStatus,
    pub version: &'static str,
    pub uptime_secs: u64,
    /// Resident Set Size des Prozesses; `None`, wenn das System sie nicht liefert.
    pub rss_bytes: Option<u64>,
    pub embed_model: EmbedModelState,
}

impl Service {
    pub fn health(&self) -> HealthReport {
        HealthReport {
            status: HealthStatus::Ok,
            version: env!("CARGO_PKG_VERSION"),
            uptime_secs: self.started.elapsed().as_secs(),
            rss_bytes: rss_bytes(),
            embed_model: EmbedModelState::Unloaded,
        }
    }
}

/// Liest `VmRSS` aus `/proc/self/status`. Bewusst nicht `statm`: dessen Einheit
/// ist die Seitengröße, und die ist je nach Kernel 4 KiB oder 16 KiB (Pi 5).
fn rss_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    parse_vm_rss(&status)
}

fn parse_vm_rss(status: &str) -> Option<u64> {
    let line = status.lines().find(|l| l.starts_with("VmRSS:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vm_rss() {
        let status = "Name:\tblossomd\nVmPeak:\t  20000 kB\nVmRSS:\t    8120 kB\nThreads:\t3\n";
        assert_eq!(parse_vm_rss(status), Some(8120 * 1024));
    }

    #[test]
    fn missing_vm_rss_is_none() {
        assert_eq!(parse_vm_rss("Name:\tx\n"), None);
    }

    #[test]
    fn health_reports_ok() {
        let report = Service::new().health();
        assert_eq!(report.status, HealthStatus::Ok);
        assert_eq!(report.embed_model, EmbedModelState::Unloaded);
        #[cfg(target_os = "linux")]
        assert!(report.rss_bytes.is_some());
    }
}
