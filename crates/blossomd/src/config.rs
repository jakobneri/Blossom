//! Konfiguration aus TOML (`/etc/blossom/config.toml`, Vorlage: `deploy/config.example.toml`).
//!
//! Jeder Abschnitt hat Defaults, damit `cargo run -p blossomd` ohne Datei startet.
//! Unbekannte Schlüssel sind ein Fehler, damit Tippfehler nicht still ignoriert werden.

use std::{net::SocketAddr, path::PathBuf};

use anyhow::Context;
use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub server: Server,
    pub storage: Storage,
    pub auth: Auth,
    pub embed: Embed,
    pub llm: Llm,
    pub backup: Backup,
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Server {
    pub listen: SocketAddr,
    pub public_url: Option<String>,
    /// tokio-Worker-Threads. Klein halten: Blossom ist I/O-lastig, nicht CPU-lastig.
    pub worker_threads: usize,
}

impl Default for Server {
    fn default() -> Self {
        Self {
            listen: SocketAddr::from(([127, 0, 0, 1], 8080)),
            public_url: None,
            worker_threads: 2,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Storage {
    pub data_dir: PathBuf,
    /// Default: `<data_dir>/blossom.db`.
    pub database: Option<PathBuf>,
}

impl Default for Storage {
    fn default() -> Self {
        Self {
            data_dir: PathBuf::from("./blossom-data"),
            database: None,
        }
    }
}

impl Storage {
    #[allow(dead_code)] // wird mit blossom-store (M0, nächster PR) genutzt
    pub fn database_path(&self) -> PathBuf {
        self.database
            .clone()
            .unwrap_or_else(|| self.data_dir.join("blossom.db"))
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Auth {
    pub secrets_file: Option<PathBuf>,
    pub allowed_google_accounts: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Embed {
    pub model: String,
    pub model_dir: Option<PathBuf>,
    pub unload_after_idle_secs: u64,
}

impl Default for Embed {
    fn default() -> Self {
        Self {
            model: "multilingual-e5-small-int8".into(),
            model_dir: None,
            unload_after_idle_secs: 600,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Llm {
    pub enabled: bool,
    pub provider: String,
    pub monthly_budget_usd: f64,
}

impl Default for Llm {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: "claude".into(),
            monthly_budget_usd: 0.0,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Backup {
    pub snapshot_dir: Option<PathBuf>,
}

impl Config {
    pub fn load(path: Option<&std::path::Path>) -> anyhow::Result<Self> {
        let Some(path) = path else {
            return Ok(Self::default());
        };
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading config {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("parsing config {}", path.display()))
    }

    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let config: Self = toml::from_str(text)?;
        anyhow::ensure!(
            config.server.worker_threads >= 1,
            "server.worker_threads must be at least 1"
        );
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_config_parses() {
        let text = include_str!("../../../deploy/config.example.toml");
        let config = Config::parse(text).unwrap();
        assert_eq!(config.server.listen.to_string(), "127.0.0.1:8080");
        assert_eq!(
            config.storage.database_path(),
            PathBuf::from("/var/lib/blossom/blossom.db")
        );
        assert!(!config.llm.enabled);
    }

    #[test]
    fn empty_config_uses_defaults() {
        let config = Config::parse("").unwrap();
        assert_eq!(config.server.worker_threads, 2);
        assert_eq!(
            config.storage.database_path(),
            PathBuf::from("./blossom-data/blossom.db")
        );
    }

    #[test]
    fn unknown_key_is_rejected() {
        assert!(Config::parse("[server]\nlisten_addr = \"0.0.0.0:1\"\n").is_err());
    }

    #[test]
    fn zero_worker_threads_is_rejected() {
        assert!(Config::parse("[server]\nworker_threads = 0\n").is_err());
    }
}
