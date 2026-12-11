//! Laufende Logins (state → nonce, PKCE-Verifier, Ziel). Im Speicher, kurzlebig;
//! aufgeräumt wird beim Einfügen, ohne Hintergrund-Task.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

const TTL: Duration = Duration::from_secs(600);
const MAX_PENDING: usize = 256;

#[derive(Debug, Clone)]
pub(crate) struct PendingLogin {
    pub nonce: String,
    pub verifier: String,
    pub next: String,
    /// Drive-Anbindung fürs Backup statt Login (Zweck des Durchlaufs).
    pub backup: bool,
    created: Instant,
}

#[derive(Debug, Default)]
pub(crate) struct Pending(Mutex<HashMap<String, PendingLogin>>);

impl Pending {
    pub fn insert(
        &self,
        state: String,
        nonce: String,
        verifier: String,
        next: String,
        backup: bool,
    ) {
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        map.retain(|_, p| p.created.elapsed() < TTL);
        if map.len() >= MAX_PENDING {
            // Schutz vor Speicherwachstum durch viele angefangene Logins: ältesten verwerfen.
            if let Some(oldest) = map
                .iter()
                .min_by_key(|(_, p)| p.created)
                .map(|(k, _)| k.clone())
            {
                map.remove(&oldest);
            }
        }
        map.insert(
            state,
            PendingLogin {
                nonce,
                verifier,
                next,
                backup,
                created: Instant::now(),
            },
        );
    }

    /// Einmalig: ein state kann nur einmal eingelöst werden.
    pub fn take(&self, state: &str) -> Option<PendingLogin> {
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        map.remove(state).filter(|p| p.created.elapsed() < TTL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_is_single_use_and_bounded() {
        let p = Pending::default();
        p.insert("s".into(), "n".into(), "v".into(), "/".into(), false);
        assert_eq!(p.take("s").unwrap().nonce, "n");
        assert!(p.take("s").is_none());
        for i in 0..(MAX_PENDING + 10) {
            p.insert(i.to_string(), "n".into(), "v".into(), "/".into(), false);
        }
        assert!(p.0.lock().unwrap().len() <= MAX_PENDING);
    }
}
