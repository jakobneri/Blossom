//! Betriebswerte im Betrieb ändern (S1b): schreibt die `config.toml` atomar und übernimmt
//! die Werte sofort, ohne Neustart und ohne Polling. Die Whitelist der Schlüssel und die
//! Wertebereiche prüft der Service ([`blossom_service::SERVER_CONFIG_SPECS`]).

use std::{
    collections::BTreeMap,
    io::Write,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock, Weak},
    time::Duration,
};

use blossom_api::harden::Harden;
use blossom_service::{
    Error, Result, SERVER_CONFIG_SPECS, ServerConfigBackend, Service, domain::ValidationError,
};
use toml_edit::{DocumentMut, Item, Table, value};

use crate::config::Config;

pub struct LiveConfig {
    /// `None` = Start ohne Datei: nichts lässt sich speichern (`read_only`).
    path: Option<PathBuf>,
    values: Mutex<BTreeMap<&'static str, f64>>,
    harden: Harden,
    service: Arc<OnceLock<Weak<Service>>>,
    /// Weckt den Embedding-Worker, damit er die neue Leerlauf-Frist übernimmt.
    worker: Arc<tokio::sync::Notify>,
}

impl LiveConfig {
    pub fn new(
        config: &Config,
        path: Option<PathBuf>,
        harden: Harden,
        service: Arc<OnceLock<Weak<Service>>>,
        worker: Arc<tokio::sync::Notify>,
    ) -> Self {
        let values = BTreeMap::from([
            ("embed.similar_threshold", config.embed.similar_threshold),
            ("embed.related_threshold", config.embed.related_threshold),
            (
                "embed.duplicate_threshold",
                config.embed.duplicate_threshold,
            ),
            (
                "embed.unload_after_idle_secs",
                config.embed.unload_after_idle_secs as f64,
            ),
            (
                "limits.requests_per_minute",
                f64::from(config.limits.requests_per_minute),
            ),
            (
                "limits.auth_requests_per_minute",
                f64::from(config.limits.auth_requests_per_minute),
            ),
        ]);
        Self {
            path,
            values: Mutex::new(values),
            harden,
            service,
            worker,
        }
    }

    fn values(&self) -> std::sync::MutexGuard<'_, BTreeMap<&'static str, f64>> {
        self.values.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Schiebt die Werte in die laufenden Teile.
    fn publish(&self, v: &BTreeMap<&'static str, f64>) {
        self.harden.set_limits(
            v["limits.requests_per_minute"] as u32,
            v["limits.auth_requests_per_minute"] as u32,
        );
        if let Some(svc) = self.service.get().and_then(Weak::upgrade) {
            svc.set_thresholds(
                v["embed.similar_threshold"],
                v["embed.related_threshold"],
                v["embed.duplicate_threshold"],
            );
            if let Some(model) = svc.embed_model() {
                model.set_idle(Duration::from_secs(
                    v["embed.unload_after_idle_secs"] as u64,
                ));
                self.worker.notify_one();
            }
        }
    }
}

impl ServerConfigBackend for LiveConfig {
    fn current(&self) -> BTreeMap<&'static str, f64> {
        self.values().clone()
    }

    fn apply(&self, changes: &BTreeMap<&'static str, Option<f64>>) -> Result<()> {
        let path = self.path.as_ref().ok_or(Error::ReadOnly)?;
        let mut guard = self.values();
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(io_error(&e)),
        };
        let mut next = guard.clone();
        let edited = edit(&text, changes, &mut next)?;
        // Die Reihenfolge der Schwellen unter der Sperre noch einmal prüfen: zwei gleichzeitige
        // Anfragen haben sie getrennt gegen den alten Stand geprüft.
        if next["embed.similar_threshold"] > next["embed.related_threshold"]
            || next["embed.related_threshold"] > next["embed.duplicate_threshold"]
        {
            return Err(Error::Validation(ValidationError::new(
                "server_config",
                "thresholds must satisfy similar <= related <= duplicate",
            )));
        }
        write_atomic(path, &edited).map_err(|e| io_error(&e))?;
        *guard = next;
        // Unter der Sperre übernehmen, damit Datei und laufende Werte dieselbe Reihenfolge haben.
        self.publish(&guard);
        Ok(())
    }
}

fn io_error(e: &std::io::Error) -> Error {
    use std::io::ErrorKind::{
        CrossesDevices, NotFound, PermissionDenied, ReadOnlyFilesystem, ResourceBusy,
    };
    match e.kind() {
        // Auch ein einzeln eingehängte Datei im Container (Umbenennen scheitert mit EBUSY
        // oder EXDEV) ist für uns nicht beschreibbar.
        PermissionDenied | ReadOnlyFilesystem | NotFound | ResourceBusy | CrossesDevices => {
            Error::ReadOnly
        }
        _ => {
            tracing::error!(error = %e, "writing config failed");
            Error::internal_task(e)
        }
    }
}

/// Setzt oder entfernt die Schlüssel im TOML-Text; Kommentare und andere Schlüssel bleiben.
fn edit(
    text: &str,
    changes: &BTreeMap<&'static str, Option<f64>>,
    next: &mut BTreeMap<&'static str, f64>,
) -> Result<String> {
    let mut doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| {
        Error::Validation(ValidationError::new(
            "server_config",
            format!("config.toml: {e}"),
        ))
    })?;
    for (key, change) in changes {
        let spec = SERVER_CONFIG_SPECS
            .iter()
            .find(|s| s.key == *key)
            .expect("keys are checked by the service");
        let (section, name) = key.split_once('.').expect("keys have a section");
        match change {
            Some(v) => {
                let table = doc
                    .entry(section)
                    .or_insert_with(|| Item::Table(Table::new()))
                    .as_table_mut()
                    .ok_or_else(|| {
                        Error::Validation(ValidationError::new(
                            "server_config",
                            format!("config.toml: [{section}] is not a table"),
                        ))
                    })?;
                table[name] = if spec.integer {
                    value(*v as i64)
                } else {
                    value(*v)
                };
                next.insert(spec.key, *v);
            }
            None => {
                if let Some(t) = doc.get_mut(section).and_then(Item::as_table_mut) {
                    t.remove(name);
                }
                next.insert(spec.key, spec.default);
            }
        }
    }
    Ok(doc.to_string())
}

/// Temp-Datei im selben Ordner, dann Umbenennen; Rechte der alten Datei bleiben.
fn write_atomic(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let tmp = dir.join(format!(
        ".{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config.toml")
    ));
    let result = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        #[cfg(unix)]
        if let Ok(meta) = std::fs::metadata(path) {
            f.set_permissions(meta.permissions())?;
        }
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> BTreeMap<&'static str, f64> {
        SERVER_CONFIG_SPECS
            .iter()
            .map(|s| (s.key, s.default))
            .collect()
    }

    #[test]
    fn edit_keeps_comments_and_other_keys() {
        let text = "# my server\n[server]\nlisten = \"127.0.0.1:8081\" # local\n\n[limits]\nrequests_per_minute = 600 # busy\n";
        let mut next = defaults();
        let changes = BTreeMap::from([
            ("limits.requests_per_minute", Some(900.0)),
            ("embed.similar_threshold", Some(0.6)),
        ]);
        let out = edit(text, &changes, &mut next).unwrap();
        assert!(out.contains("# my server"));
        assert!(out.contains("listen = \"127.0.0.1:8081\" # local"));
        assert!(out.contains("requests_per_minute = 900"));
        assert!(out.contains("[embed]"));
        assert!(out.contains("similar_threshold = 0.6"));
        assert!(
            Config::parse(&out).is_ok(),
            "result must stay a valid config"
        );
        assert_eq!(next["limits.requests_per_minute"], 900.0);
    }

    #[test]
    fn reset_removes_the_key() {
        let text = "[embed]\nsimilar_threshold = 0.6\nthreads = 2\n";
        let mut next = defaults();
        let out = edit(
            text,
            &BTreeMap::from([("embed.similar_threshold", None)]),
            &mut next,
        )
        .unwrap();
        assert!(!out.contains("similar_threshold"));
        assert!(out.contains("threads = 2"));
        assert_eq!(next["embed.similar_threshold"], 0.75);
    }

    #[test]
    fn busy_and_cross_device_count_as_read_only() {
        for kind in [
            std::io::ErrorKind::ResourceBusy,
            std::io::ErrorKind::CrossesDevices,
            std::io::ErrorKind::PermissionDenied,
        ] {
            assert!(matches!(
                io_error(&std::io::Error::from(kind)),
                Error::ReadOnly
            ));
        }
    }

    #[test]
    fn concurrent_threshold_changes_cannot_break_the_order() {
        let dir = std::env::temp_dir().join(format!("blossom-live-race-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        std::fs::write(&file, "").unwrap();
        let live = LiveConfig::new(
            &Config::default(),
            Some(file.clone()),
            Harden::new(blossom_api::harden::HardenConfig::default()),
            Arc::new(OnceLock::new()),
            Arc::new(tokio::sync::Notify::new()),
        );
        // Jede Änderung wäre gegen den Stand 0,75 / 0,8 / 0,95 für sich gültig.
        let first = BTreeMap::from([
            ("embed.similar_threshold", Some(0.9)),
            ("embed.related_threshold", Some(0.9)),
        ]);
        assert!(live.apply(&first).is_ok());
        let r = live.apply(&BTreeMap::from([("embed.related_threshold", Some(0.85))]));
        assert!(r.is_err(), "similar 0.9 > related 0.85 must be refused");
        assert_eq!(live.current()["embed.related_threshold"], 0.9);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn broken_file_is_not_overwritten() {
        let mut next = defaults();
        assert!(
            edit(
                "[embed\n",
                &BTreeMap::from([("embed.similar_threshold", Some(0.6))]),
                &mut next
            )
            .is_err()
        );
    }

    #[test]
    fn atomic_write_replaces_file_and_cleans_up() {
        let dir = std::env::temp_dir().join(format!("blossom-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        std::fs::write(&file, "a = 1\n").unwrap();
        write_atomic(&file, "a = 2\n").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "a = 2\n");
        assert!(!dir.join(".config.toml.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn read_only_without_a_file() {
        let harden = Harden::new(blossom_api::harden::HardenConfig::default());
        let live = LiveConfig::new(
            &Config::default(),
            None,
            harden,
            Arc::new(OnceLock::new()),
            Arc::new(tokio::sync::Notify::new()),
        );
        let r = live.apply(&BTreeMap::from([(
            "limits.requests_per_minute",
            Some(900.0),
        )]));
        assert!(matches!(r, Err(Error::ReadOnly)));
    }
}
