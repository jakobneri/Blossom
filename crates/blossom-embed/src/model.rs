use std::{
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use crate::{EmbedError, Embedder, Kind};

/// Erst nach dieser Zeit wird ein fehlgeschlagenes Laden erneut versucht.
const RETRY_AFTER: Duration = Duration::from_secs(300);

type Loader = Box<dyn Fn() -> Result<Box<dyn Embedder>, EmbedError> + Send + Sync>;
type Listener = Box<dyn Fn(ModelEvent) + Send + Sync>;

/// Für die Statistik (ADR 0005): Laden und Entladen mit Dauer und RSS.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelEvent {
    Loaded {
        duration: Duration,
        rss_bytes: Option<u64>,
    },
    LoadFailed {
        duration: Duration,
    },
    Unloaded {
        rss_bytes: Option<u64>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelState {
    Unloaded,
    Loaded,
    Failed(String),
}

struct Slot {
    model: Option<Box<dyn Embedder>>,
    last_used: Instant,
    failed: Option<(Instant, String)>,
}

/// Lädt das Modell beim ersten Bedarf und entlädt es nach Leerlauf (Spec §6).
/// `idle` = 0 heißt: nie entladen.
/// Entladen passiert nicht von selbst: der Worker ruft [`EmbedModel::unload_if_idle`]
/// zu [`EmbedModel::idle_deadline`] auf, ohne Polling.
pub struct EmbedModel {
    loader: Loader,
    /// Leerlauf in Millisekunden (0 = nie), zur Laufzeit änderbar.
    idle_ms: AtomicU64,
    slot: Mutex<Slot>,
    listener: Option<Listener>,
}

impl std::fmt::Debug for EmbedModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EmbedModel")
            .field("idle", &self.idle())
            .field("state", &self.state())
            .finish()
    }
}

impl EmbedModel {
    pub fn new(
        idle: Duration,
        loader: impl Fn() -> Result<Box<dyn Embedder>, EmbedError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            loader: Box::new(loader),
            idle_ms: AtomicU64::new(idle.as_millis() as u64),
            slot: Mutex::new(Slot {
                model: None,
                last_used: Instant::now(),
                failed: None,
            }),
            listener: None,
        }
    }

    /// Aktuelle Leerlauf-Frist; `Duration::ZERO` = nie entladen.
    pub fn idle(&self) -> Duration {
        Duration::from_millis(self.idle_ms.load(Ordering::Relaxed))
    }

    /// Ändert die Leerlauf-Frist im Betrieb. Der Aufrufer weckt den Worker, damit er die
    /// neue Frist übernimmt.
    pub fn set_idle(&self, idle: Duration) {
        self.idle_ms
            .store(idle.as_millis() as u64, Ordering::Relaxed);
    }

    /// Meldet Laden und Entladen (z. B. an die Statistik).
    pub fn with_listener(mut self, f: impl Fn(ModelEvent) + Send + Sync + 'static) -> Self {
        self.listener = Some(Box::new(f));
        self
    }

    fn emit(&self, e: ModelEvent) {
        if let Some(l) = &self.listener {
            l(e);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Lädt bei Bedarf und berechnet die Vektoren. Ein Aufruf zur Zeit; das Modell nutzt
    /// selbst mehrere Threads.
    pub fn embed(&self, texts: &[&str], kind: Kind) -> Result<Vec<Vec<f32>>, EmbedError> {
        let mut slot = self.lock();
        self.ensure_loaded(&mut slot)?;
        slot.last_used = Instant::now();
        let model = slot.model.as_mut().expect("loaded above");
        model.embed(texts, kind)
    }

    /// Lädt das Modell sofort (z. B. beim Start), statt beim ersten Bedarf.
    pub fn preload(&self) -> Result<(), EmbedError> {
        let mut slot = self.lock();
        self.ensure_loaded(&mut slot)?;
        slot.last_used = Instant::now();
        Ok(())
    }

    fn ensure_loaded(&self, slot: &mut Slot) -> Result<(), EmbedError> {
        if slot.model.is_none() {
            if let Some((at, err)) = &slot.failed
                && at.elapsed() < RETRY_AFTER
            {
                return Err(EmbedError::Unavailable(err.clone()));
            }
            let started = Instant::now();
            match (self.loader)() {
                Ok(m) => {
                    let rss_bytes = crate::rss_bytes();
                    let (rss_anon, rss_file) = crate::rss_split().unzip();
                    tracing::info!(
                        load_ms = started.elapsed().as_millis() as u64,
                        rss_bytes,
                        rss_anon,
                        rss_file,
                        "embedding model loaded"
                    );
                    self.emit(ModelEvent::Loaded {
                        duration: started.elapsed(),
                        rss_bytes,
                    });
                    slot.model = Some(m);
                    slot.failed = None;
                }
                Err(e) => {
                    tracing::warn!(error = %e, "embedding model could not be loaded");
                    self.emit(ModelEvent::LoadFailed {
                        duration: started.elapsed(),
                    });
                    slot.failed = Some((Instant::now(), e.to_string()));
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    /// Wann das Modell spätestens entladen werden soll (nur wenn geladen).
    pub fn idle_deadline(&self) -> Option<Instant> {
        let idle = self.idle();
        if idle.is_zero() {
            return None;
        }
        let slot = self.lock();
        slot.model.as_ref().map(|_| slot.last_used + idle)
    }

    /// Entlädt, wenn das Modell seit `idle` nicht benutzt wurde. `true` = entladen.
    pub fn unload_if_idle(&self) -> bool {
        let idle = self.idle();
        if idle.is_zero() {
            return false;
        }
        let mut slot = self.lock();
        if slot.model.is_some() && slot.last_used.elapsed() >= idle {
            slot.model = None;
            drop(slot);
            crate::release_memory();
            let rss_bytes = crate::rss_bytes();
            let (rss_anon, rss_file) = crate::rss_split().unzip();
            tracing::info!(
                rss_bytes,
                rss_anon,
                rss_file,
                "embedding model unloaded after idle"
            );
            self.emit(ModelEvent::Unloaded { rss_bytes });
            true
        } else {
            false
        }
    }

    pub fn state(&self) -> ModelState {
        let slot = self.lock();
        match (&slot.model, &slot.failed) {
            (Some(_), _) => ModelState::Loaded,
            (None, Some((_, e))) => ModelState::Failed(e.clone()),
            (None, None) => ModelState::Unloaded,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    };

    use super::*;
    use crate::HashEmbedder;

    #[test]
    fn idle_can_change_at_runtime() {
        let m = EmbedModel::new(Duration::from_secs(3600), || Ok(Box::new(HashEmbedder)));
        m.embed(&["a"], Kind::Query).unwrap();
        assert!(!m.unload_if_idle());
        let first = m.idle_deadline().unwrap();
        m.set_idle(Duration::from_millis(10));
        assert!(m.idle_deadline().unwrap() < first);
        std::thread::sleep(Duration::from_millis(15));
        assert!(m.unload_if_idle());
        m.set_idle(Duration::ZERO);
        assert!(m.idle_deadline().is_none());
    }

    #[test]
    fn lazy_load_and_idle_unload() {
        let loads = Arc::new(AtomicU32::new(0));
        let l = Arc::clone(&loads);
        let m = EmbedModel::new(Duration::from_millis(20), move || {
            l.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(HashEmbedder))
        });
        assert_eq!(m.state(), ModelState::Unloaded);
        assert!(m.idle_deadline().is_none());
        m.embed(&["a"], Kind::Query).unwrap();
        m.embed(&["b"], Kind::Query).unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 1);
        assert!(!m.unload_if_idle());
        std::thread::sleep(Duration::from_millis(25));
        assert!(m.unload_if_idle());
        assert_eq!(m.state(), ModelState::Unloaded);
        m.embed(&["c"], Kind::Query).unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn zero_idle_never_unloads_and_preload_loads() {
        let loads = Arc::new(AtomicU32::new(0));
        let l = Arc::clone(&loads);
        let m = EmbedModel::new(Duration::ZERO, move || {
            l.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(HashEmbedder))
        });
        m.preload().unwrap();
        assert_eq!(m.state(), ModelState::Loaded);
        assert!(m.idle_deadline().is_none());
        assert!(!m.unload_if_idle());
        m.embed(&["a"], Kind::Query).unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn failed_load_backs_off() {
        let loads = Arc::new(AtomicU32::new(0));
        let l = Arc::clone(&loads);
        let m = EmbedModel::new(Duration::from_secs(1), move || {
            l.fetch_add(1, Ordering::SeqCst);
            Err(EmbedError::Unavailable("no model".into()))
        });
        assert!(m.embed(&["a"], Kind::Query).is_err());
        assert!(m.embed(&["a"], Kind::Query).is_err());
        assert_eq!(loads.load(Ordering::SeqCst), 1);
        assert!(matches!(m.state(), ModelState::Failed(_)));
    }
}
