//! Betriebswerte im Betrieb ändern (S1b). Die Änderungen stehen in einer eigenen Datei im
//! Datenverzeichnis (`live-config.toml`), nie in der `config.toml`: `/etc/blossom` bleibt
//! schreibgeschützt. Beim Start überstimmen die Werte aus dieser Datei die `config.toml`;
//! gelesen werden nur die Schlüssel der festen Whitelist, eine kaputte Datei verhindert den
//! Start nicht. Änderungen werden atomar geschrieben und sofort übernommen, ohne Neustart
//! und ohne Polling. Whitelist und Wertebereiche prüft der Service
//! ([`blossom_service::SERVER_CONFIG_SPECS`]).

use std::{
    collections::{BTreeMap, BTreeSet},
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

/// Name der Datei im Datenverzeichnis.
pub const FILE_NAME: &str = "live-config.toml";

pub struct LiveConfig {
    /// `<data_dir>/live-config.toml`.
    path: PathBuf,
    state: Mutex<State>,
    harden: Harden,
    service: Arc<OnceLock<Weak<Service>>>,
    /// Weckt den Embedding-Worker, damit er die neue Leerlauf-Frist übernimmt.
    worker: Arc<tokio::sync::Notify>,
}

struct State {
    /// Werte aus `config.toml` oder Standard, ohne Überstimmung.
    base: BTreeMap<&'static str, f64>,
    /// Werte aus der Datei der Oberfläche.
    overrides: BTreeMap<&'static str, f64>,
}

impl State {
    fn current(&self) -> BTreeMap<&'static str, f64> {
        let mut v = self.base.clone();
        v.extend(self.overrides.iter().map(|(k, x)| (*k, *x)));
        v
    }
}

/// Werte der Whitelist aus einer geladenen Config.
fn values_of(config: &Config) -> BTreeMap<&'static str, f64> {
    BTreeMap::from([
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
    ])
}

fn set_in(config: &mut Config, key: &str, v: f64) {
    match key {
        "embed.similar_threshold" => config.embed.similar_threshold = v,
        "embed.related_threshold" => config.embed.related_threshold = v,
        "embed.duplicate_threshold" => config.embed.duplicate_threshold = v,
        "embed.unload_after_idle_secs" => config.embed.unload_after_idle_secs = v as u64,
        "limits.requests_per_minute" => config.limits.requests_per_minute = v as u32,
        "limits.auth_requests_per_minute" => config.limits.auth_requests_per_minute = v as u32,
        _ => {}
    }
}

/// Liest die Überstimmungen. Nur Schlüssel der Whitelist mit Werten im erlaubten Bereich
/// zählen; alles andere wird mit einer Warnung übergangen. Eine fehlende oder kaputte Datei
/// ergibt keine Überstimmungen und verhindert den Start nicht.
fn read_overrides(path: &std::path::Path) -> BTreeMap<&'static str, f64> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return BTreeMap::new(),
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e, "live config could not be read, ignored");
            return BTreeMap::new();
        }
    };
    let doc: toml_edit::DocumentMut = match text.parse() {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e, "live config is invalid, ignored");
            return BTreeMap::new();
        }
    };
    let mut out = BTreeMap::new();
    for spec in SERVER_CONFIG_SPECS {
        let (section, name) = spec.key.split_once('.').expect("keys have a section");
        let Some(item) = doc.get(section).and_then(|t| t.get(name)) else {
            continue;
        };
        let v = item
            .as_float()
            .or_else(|| item.as_integer().map(|i| i as f64));
        match v {
            Some(v)
                if v.is_finite()
                    && v >= spec.min
                    && v <= spec.max
                    && (!spec.integer || v.fract() == 0.0) =>
            {
                out.insert(spec.key, v);
            }
            _ => tracing::warn!(key = spec.key, "live config value is invalid, ignored"),
        }
    }
    out
}

impl LiveConfig {
    /// Liest `<data_dir>/live-config.toml` und legt die Werte über `config`. Gibt die
    /// Verwaltung für den Betrieb zurück.
    pub fn load(
        config: &mut Config,
        harden: Harden,
        service: Arc<OnceLock<Weak<Service>>>,
        worker: Arc<tokio::sync::Notify>,
    ) -> Self {
        let path = config.storage.data_dir.join(FILE_NAME);
        let base = values_of(config);
        let mut overrides = read_overrides(&path);
        let mut merged = base.clone();
        merged.extend(overrides.iter().map(|(k, v)| (*k, *v)));
        if merged["embed.similar_threshold"] > merged["embed.related_threshold"]
            || merged["embed.related_threshold"] > merged["embed.duplicate_threshold"]
        {
            tracing::warn!("live config thresholds are out of order, ignored");
            overrides
                .retain(|k, _| !k.starts_with("embed.") || *k == "embed.unload_after_idle_secs");
        }
        for (k, v) in &overrides {
            set_in(config, k, *v);
        }
        Self::with_state(path, base, overrides, harden, service, worker)
    }

    fn with_state(
        path: PathBuf,
        base: BTreeMap<&'static str, f64>,
        overrides: BTreeMap<&'static str, f64>,
        harden: Harden,
        service: Arc<OnceLock<Weak<Service>>>,
        worker: Arc<tokio::sync::Notify>,
    ) -> Self {
        Self {
            path,
            state: Mutex::new(State { base, overrides }),
            harden,
            service,
            worker,
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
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
        self.state().current()
    }

    fn base(&self) -> BTreeMap<&'static str, f64> {
        self.state().base.clone()
    }

    fn overridden(&self) -> BTreeSet<&'static str> {
        self.state().overrides.keys().copied().collect()
    }

    fn apply(&self, changes: &BTreeMap<&'static str, Option<f64>>) -> Result<()> {
        let mut state = self.state();
        let text = match std::fs::read_to_string(&self.path) {
            Ok(t) => t,
            // Eine kaputte Datei wird beim Schreiben ersetzt, sie war beim Start schon ignoriert.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(io_error(&e)),
        };
        let mut overrides = state.overrides.clone();
        let edited = edit(&text, changes, &mut overrides)?;
        // Die Reihenfolge der Schwellen unter der Sperre noch einmal prüfen: zwei gleichzeitige
        // Anfragen haben sie getrennt gegen den alten Stand geprüft.
        let mut next = state.base.clone();
        next.extend(overrides.iter().map(|(k, v)| (*k, *v)));
        if next["embed.similar_threshold"] > next["embed.related_threshold"]
            || next["embed.related_threshold"] > next["embed.duplicate_threshold"]
        {
            return Err(Error::Validation(ValidationError::new(
                "server_config",
                "thresholds must satisfy similar <= related <= duplicate",
            )));
        }
        write_atomic(&self.path, &edited).map_err(|e| io_error(&e))?;
        state.overrides = overrides;
        // Unter der Sperre übernehmen, damit Datei und laufende Werte dieselbe Reihenfolge haben.
        self.publish(&state.current());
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
/// Die Datei gehört der Oberfläche: ist sie nicht lesbar als TOML, beginnt sie neu.
fn edit(
    text: &str,
    changes: &BTreeMap<&'static str, Option<f64>>,
    overrides: &mut BTreeMap<&'static str, f64>,
) -> Result<String> {
    let mut doc: DocumentMut = text.parse().unwrap_or_default();
    for (key, change) in changes {
        let spec = SERVER_CONFIG_SPECS
            .iter()
            .find(|s| s.key == *key)
            .expect("keys are checked by the service");
        let (section, name) = key.split_once('.').expect("keys have a section");
        match change {
            Some(v) => {
                if !doc.get(section).is_some_and(Item::is_table) {
                    doc.insert(section, Item::Table(Table::new()));
                }
                doc[section][name] = if spec.integer {
                    value(*v as i64)
                } else {
                    value(*v)
                };
                overrides.insert(spec.key, *v);
            }
            None => {
                if let Some(t) = doc.get_mut(section).and_then(Item::as_table_mut) {
                    t.remove(name);
                }
                overrides.remove(spec.key);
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
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        let mut f = opts.open(&tmp)?;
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

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("blossom-live-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn live(config: &mut Config) -> LiveConfig {
        LiveConfig::load(
            config,
            Harden::new(blossom_api::harden::HardenConfig::default()),
            Arc::new(OnceLock::new()),
            Arc::new(tokio::sync::Notify::new()),
        )
    }

    #[test]
    fn edit_keeps_comments_and_other_keys() {
        let text = "# mine\n[limits]\nrequests_per_minute = 600 # busy\nother = 1\n";
        let mut o = BTreeMap::new();
        let changes = BTreeMap::from([
            ("limits.requests_per_minute", Some(900.0)),
            ("embed.similar_threshold", Some(0.6)),
        ]);
        let out = edit(text, &changes, &mut o).unwrap();
        assert!(out.contains("# mine"));
        assert!(out.contains("other = 1"));
        assert!(out.contains("requests_per_minute = 900"));
        assert!(out.contains("[embed]") && out.contains("similar_threshold = 0.6"));
        assert_eq!(o["limits.requests_per_minute"], 900.0);
    }

    #[test]
    fn reset_removes_the_override() {
        let mut o = BTreeMap::from([("embed.similar_threshold", 0.6)]);
        let out = edit(
            "[embed]\nsimilar_threshold = 0.6\nthreads = 2\n",
            &BTreeMap::from([("embed.similar_threshold", None)]),
            &mut o,
        )
        .unwrap();
        assert!(!out.contains("similar_threshold") && out.contains("threads = 2"));
        assert!(o.is_empty());
    }

    #[test]
    fn broken_file_does_not_stop_the_start_and_is_replaced_on_write() {
        let dir = tmp("broken");
        let mut config = Config::default();
        config.storage.data_dir = dir.clone();
        std::fs::write(dir.join(FILE_NAME), "[embed\n= broken").unwrap();
        let l = live(&mut config);
        assert!(l.overridden().is_empty());
        assert_eq!(config.limits.requests_per_minute, 600);
        l.apply(&BTreeMap::from([(
            "limits.requests_per_minute",
            Some(900.0),
        )]))
        .unwrap();
        let text = std::fs::read_to_string(dir.join(FILE_NAME)).unwrap();
        assert!(text.contains("requests_per_minute = 900"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn start_reads_only_whitelisted_valid_keys_and_overrides_config_toml() {
        let dir = tmp("start");
        let mut config =
            Config::parse("[limits]\nrequests_per_minute = 700\nauth_requests_per_minute = 20\n")
                .unwrap();
        config.storage.data_dir = dir.clone();
        std::fs::write(
            dir.join(FILE_NAME),
            "[limits]\nrequests_per_minute = 900\nauth_requests_per_minute = 0\n\n[server]\nlisten = \"0.0.0.0:1\"\n\n[storage]\ndata_dir = \"/tmp/x\"\n\n[embed]\nunload_after_idle_secs = 5\n",
        )
        .unwrap();
        let l = live(&mut config);
        // Überstimmt die config.toml.
        assert_eq!(config.limits.requests_per_minute, 900);
        // Außerhalb des Bereichs: ignoriert, es gilt die config.toml.
        assert_eq!(config.limits.auth_requests_per_minute, 20);
        assert_eq!(config.embed.unload_after_idle_secs, 600);
        // Nicht auf der Whitelist: ignoriert.
        assert_eq!(config.server.listen.port(), 8081);
        assert_eq!(config.storage.data_dir, dir);
        assert_eq!(
            l.overridden(),
            BTreeSet::from(["limits.requests_per_minute"])
        );
        assert_eq!(l.base()["limits.requests_per_minute"], 700.0);
        // Reset geht auf den Wert der config.toml zurück, nicht auf den eingebauten Standard.
        l.apply(&BTreeMap::from([("limits.requests_per_minute", None)]))
            .unwrap();
        assert_eq!(l.current()["limits.requests_per_minute"], 700.0);
        assert!(l.overridden().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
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
        let dir = tmp("race");
        let mut config = Config::default();
        config.storage.data_dir = dir.clone();
        let l = live(&mut config);
        let first = BTreeMap::from([
            ("embed.similar_threshold", Some(0.9)),
            ("embed.related_threshold", Some(0.9)),
        ]);
        assert!(l.apply(&first).is_ok());
        // Gegen den alten Stand geprüft wäre das gültig, auf dem neuen bricht es die Reihenfolge.
        let r = l.apply(&BTreeMap::from([("embed.related_threshold", Some(0.85))]));
        assert!(r.is_err());
        assert_eq!(l.current()["embed.related_threshold"], 0.9);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unwritable_directory_is_read_only() {
        let mut config = Config::default();
        config.storage.data_dir = PathBuf::from("/proc/blossom-does-not-exist");
        let l = live(&mut config);
        let r = l.apply(&BTreeMap::from([(
            "limits.requests_per_minute",
            Some(900.0),
        )]));
        assert!(matches!(r, Err(Error::ReadOnly)), "{r:?}");
        let _ = defaults();
    }

    #[test]
    fn atomic_write_replaces_file_and_cleans_up() {
        let dir = tmp("atomic");
        let file = dir.join("c.toml");
        std::fs::write(&file, "a = 1\n").unwrap();
        write_atomic(&file, "a = 2\n").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "a = 2\n");
        assert!(!dir.join(".c.toml.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn new_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tmp("mode");
        let file = dir.join("c.toml");
        write_atomic(&file, "a = 1\n").unwrap();
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
