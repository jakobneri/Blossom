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
    pub code: Code,
    pub backup: Backup,
    pub update: Update,
    pub limits: Limits,
    pub metrics: Metrics,
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Server {
    pub listen: SocketAddr,
    pub public_url: Option<String>,
    /// tokio-Worker-Threads. Klein halten: Blossom ist I/O-lastig, nicht CPU-lastig.
    pub worker_threads: usize,
    /// Header mit der echten Client-IP hinter Tunnel/Proxy (z. B. `CF-Connecting-IP`).
    /// Nur setzen, wenn `listen` nicht direkt erreichbar ist.
    pub client_ip_header: Option<String>,
    /// Kontaktadresse für die öffentlichen Seiten `/privacy` und `/terms`.
    /// Default: erstes Konto aus `auth.allowed_google_accounts`.
    pub contact_email: Option<String>,
}

impl Default for Server {
    fn default() -> Self {
        Self {
            listen: SocketAddr::from(([127, 0, 0, 1], 8081)),
            public_url: None,
            worker_threads: 2,
            client_ip_header: None,
            contact_email: None,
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

/// Embeddings (Spec §6, ADR 0004). Ohne `model_dir` gibt es nur Volltextsuche.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Embed {
    pub model: String,
    /// Verzeichnis mit `model.onnx` und `tokenizer.json` (deploy/embed/fetch-model.sh).
    pub model_dir: Option<PathBuf>,
    /// `libonnxruntime.so`; Default: `<model_dir>/libonnxruntime.so`.
    pub onnxruntime: Option<PathBuf>,
    /// Entladen nach so vielen Sekunden Leerlauf; 0 = nie entladen.
    pub unload_after_idle_secs: u64,
    /// Modell beim Start laden statt beim ersten Bedarf.
    pub preload: bool,
    /// Threads pro Inferenz.
    pub threads: usize,
    /// `similar`-Kanten: Anzahl Nachbarn und Mindest-Ähnlichkeit (Kosinus).
    pub similar_k: usize,
    pub similar_threshold: f64,
    /// Dubletten-Schutz für Agent-Wissen: ab dieser Ähnlichkeit gilt ein Eintrag als
    /// schon vorhanden (ADR 0005).
    pub duplicate_threshold: f64,
    /// Verwandte Fakten bei `add_knowledge`: ab dieser Ähnlichkeit melden (ADR 0013).
    pub related_threshold: f64,
}

impl Default for Embed {
    fn default() -> Self {
        Self {
            model: "multilingual-e5-small-int8".into(),
            model_dir: None,
            onnxruntime: None,
            unload_after_idle_secs: 600,
            preload: false,
            threads: 2,
            similar_k: 5,
            similar_threshold: 0.75,
            duplicate_threshold: 0.95,
            related_threshold: 0.8,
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

/// Code-Graphen direkt aus GitHub-Repositories bauen (ADR 0019). Ohne `git` oder Graphify
/// meldet der Import einen klaren Fehler; im Leerlauf kostet die Funktion nichts.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Code {
    pub enabled: bool,
    pub git_bin: String,
    pub graphify_bin: String,
    /// Höchstdauer je Programm (Klon, Graphify).
    pub timeout_secs: u64,
}

impl Default for Code {
    fn default() -> Self {
        Self {
            enabled: true,
            git_bin: "git".into(),
            graphify_bin: "/opt/blossom/graphify/bin/graphify".into(),
            timeout_secs: 900,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Backup {
    pub snapshot_dir: Option<PathBuf>,
}

/// Update-Prüfung in Einstellungen → Update (ADR 0024). Fragt nur auf Klick und höchstens alle
/// paar Stunden die GitHub-Releases ab; es gibt keinen Hintergrund-Job.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Update {
    /// `false` schaltet die Abfrage bei GitHub ab (kein ausgehender Aufruf).
    pub check: bool,
    /// GitHub-Repository mit den Releases `server-v<Version>`.
    pub repo: String,
    /// Anforderungsdatei für die systemd-Unit `blossom-update.path` (deploy/README.md). Ohne
    /// sie (und ohne Updater-Container) zeigt die Webapp nur den Befehl.
    pub trigger_file: Option<PathBuf>,
}

impl Default for Update {
    fn default() -> Self {
        Self {
            check: true,
            repo: "jakobneri/Blossom".into(),
            trigger_file: None,
        }
    }
}

/// Rate-Limits in Anfragen pro Minute; 0 schaltet ein Limit ab.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    /// Pro Client (Token) bzw. IP, alle Routen außer Anmeldung.
    pub requests_per_minute: u32,
    /// Pro IP für `/oauth/*` und Session-Routen.
    pub auth_requests_per_minute: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            requests_per_minute: 600,
            auth_requests_per_minute: 30,
        }
    }
}

/// Statistik (ADR 0005): lokal gespeicherte Messwerte.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Metrics {
    pub enabled: bool,
    /// Rohdaten so viele Tage, danach nur Tageswerte.
    pub retention_days: u32,
    /// Suchtexte speichern (sonst nur Länge und Trefferzahl).
    pub store_queries: bool,
}

impl Default for Metrics {
    fn default() -> Self {
        Self {
            enabled: true,
            retention_days: 30,
            store_queries: true,
        }
    }
}

/// Inhalt von `secrets.toml` (Rechte 0600, nie im Repo oder in der DB).
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Secrets {
    pub google_client_id: String,
    pub google_client_secret: String,
    pub signing_key: String,
    pub llm_api_key: String,
    /// GitHub-Token (nur Lesezugriff auf Inhalte) für private Repos beim Code-Import.
    pub github_token: String,
}

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Secrets")
            .field("google_client_id", &self.google_client_id)
            .finish_non_exhaustive()
    }
}

impl Secrets {
    /// Fehlt die Datei, gibt es leere Secrets (Google-Login bleibt dann aus).
    pub fn load(path: Option<&std::path::Path>) -> anyhow::Result<Self> {
        let Some(path) = path else {
            return Ok(Self::default());
        };
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                tracing::warn!(path = %path.display(), "secrets file not found");
                return Ok(Self::default());
            }
            Err(e) => return Err(e).with_context(|| format!("reading secrets {}", path.display())),
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = std::fs::metadata(path)
                && meta.permissions().mode() & 0o077 != 0
            {
                tracing::warn!(path = %path.display(), "secrets file is readable by others, use chmod 600");
            }
        }
        toml::from_str(&text).with_context(|| format!("parsing secrets {}", path.display()))
    }

    pub fn google(&self) -> Option<(&str, &str)> {
        let id = self.google_client_id.trim();
        let secret = self.google_client_secret.trim();
        (!id.is_empty() && !secret.is_empty()).then_some((id, secret))
    }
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
        assert_eq!(config.server.listen.to_string(), "127.0.0.1:8081");
        assert_eq!(
            config.storage.database_path(),
            PathBuf::from("/var/lib/blossom/blossom.db")
        );
        assert!(!config.llm.enabled);
    }

    #[test]
    fn example_secrets_parse_and_hide() {
        let s: Secrets =
            toml::from_str(include_str!("../../../deploy/secrets.example.toml")).unwrap();
        assert!(s.google().is_none());
        let s = Secrets {
            google_client_id: "id".into(),
            google_client_secret: "very-secret".into(),
            ..Secrets::default()
        };
        assert_eq!(s.google(), Some(("id", "very-secret")));
        assert!(!format!("{s:?}").contains("very-secret"));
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
