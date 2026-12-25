//! Zustellung der Weck-Meldungen (ADR 0031). Ereignisgesteuert: der Service gibt einen Auftrag in
//! den Kanal, hier wird er mit höchstens drei Versuchen gesendet. Im Leerlauf schläft der Task.

use std::{sync::Arc, time::Duration};

use blossom_service::{Service, WakeJob};
use tokio::sync::{Semaphore, mpsc::Receiver};

/// Wartezeit vor Versuch 1, 2 und 3.
const DELAYS: [u64; 3] = [0, 5, 30];
/// Gleichzeitige Zustellungen (Pi-RAM, und eine hängende Gegenstelle blockiert nicht alles).
const MAX_PARALLEL: usize = 8;
/// Wartende Aufträge; ist die Schlange voll, wird ein Auftrag als fehlgeschlagen verbucht.
pub const QUEUE: usize = 256;

pub async fn run(service: Arc<Service>, mut rx: Receiver<WakeJob>) {
    let limit = Arc::new(Semaphore::new(MAX_PARALLEL));
    while let Some(job) = rx.recv().await {
        let Ok(permit) = Arc::clone(&limit).acquire_owned().await else {
            break;
        };
        let service = Arc::clone(&service);
        tokio::spawn(async move {
            deliver(service, job).await;
            drop(permit);
        });
    }
}

async fn deliver(service: Arc<Service>, job: WakeJob) {
    let mut attempts = 0;
    let mut ok = false;
    for delay in DELAYS {
        if delay > 0 {
            tokio::time::sleep(Duration::from_secs(delay)).await;
        }
        attempts += 1;
        let (svc, j) = (Arc::clone(&service), job.clone());
        match tokio::task::spawn_blocking(move || svc.deliver_wake(&j)).await {
            Ok(Ok(())) => {
                ok = true;
                break;
            }
            Ok(Err(e)) => {
                tracing::warn!(call = %job.call_id, attempt = attempts, error = %e, "wake delivery failed")
            }
            Err(e) => tracing::warn!(error = %e, "wake delivery task failed"),
        }
    }
    let call = job.call_id;
    let svc = Arc::clone(&service);
    let _ = tokio::task::spawn_blocking(move || svc.record_wake(call, ok, attempts)).await;
}
