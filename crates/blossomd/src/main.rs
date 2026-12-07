//! `blossomd`: ein Prozess für API, MCP, OAuth, Worker und Web-Assets (Spec §5).

mod config;

use std::{path::PathBuf, sync::Arc, time::Instant};

use anyhow::Context;
use blossom_service::{Service, Store};
use config::Config;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

const USAGE: &str = "\
Usage: blossomd [--config <PATH>]

Options:
  -c, --config <PATH>  TOML config file (default: built-in defaults)
  -V, --version        Print version
  -h, --help           Print help";

fn main() -> anyhow::Result<()> {
    let started = Instant::now();
    let Some(args) = Args::parse(std::env::args().skip(1))? else {
        return Ok(());
    };

    init_tracing();
    let config = Config::load(args.config.as_deref())?;

    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(config.server.worker_threads)
        .enable_io()
        .build()
        .context("building tokio runtime")?
        .block_on(run(config, started))
}

async fn run(config: Config, started: Instant) -> anyhow::Result<()> {
    let store = open_store(&config)?;
    let service = Arc::new(Service::new(store));
    let app = blossom_api::router(service);

    let listener = TcpListener::bind(config.server.listen)
        .await
        .with_context(|| format!("binding {}", config.server.listen))?;
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        listen = %listener.local_addr()?,
        startup_ms = started.elapsed().as_millis() as u64,
        "blossomd ready"
    );

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("serving HTTP")?;
    tracing::info!("blossomd stopped");
    Ok(())
}

/// Legt das Datenverzeichnis an (nur für den Dienstnutzer lesbar) und öffnet die
/// Datenbank. Migrationen laufen dabei; ein zu neues Schema bricht den Start ab.
fn open_store(config: &Config) -> anyhow::Result<Store> {
    let data_dir = &config.storage.data_dir;
    let mut dir = std::fs::DirBuilder::new();
    dir.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut dir, 0o750);
    dir.create(data_dir)
        .with_context(|| format!("creating data dir {}", data_dir.display()))?;

    let path = config.storage.database_path();
    let store =
        Store::open(&path).with_context(|| format!("opening database {}", path.display()))?;
    tracing::info!(
        database = %path.display(),
        schema_version = store.schema_version()?,
        "database ready"
    );
    Ok(store)
}

/// Wartet auf SIGINT oder SIGTERM (systemd stop).
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = term => {},
    }
    tracing::info!("shutdown signal received");
}

/// Log-Level über `RUST_LOG` (Default `info`). Unter systemd (`JOURNAL_STREAM` gesetzt)
/// ohne Zeitstempel und Farben, weil journald beides selbst ergänzt.
fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let builder = tracing_subscriber::fmt().with_env_filter(filter);
    if std::env::var_os("JOURNAL_STREAM").is_some() {
        builder.without_time().with_ansi(false).init();
    } else {
        builder.init();
    }
}

#[derive(Debug, Default, PartialEq)]
struct Args {
    config: Option<PathBuf>,
}

impl Args {
    /// Bewusst ohne CLI-Crate: zwei Optionen rechtfertigen keine Abhängigkeit.
    /// `Ok(None)` heißt: Hilfe oder Version wurde ausgegeben, beenden.
    fn parse(mut args: impl Iterator<Item = String>) -> anyhow::Result<Option<Self>> {
        let mut parsed = Self::default();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "-c" | "--config" => {
                    let path = args.next().context("--config needs a path")?;
                    parsed.config = Some(path.into());
                }
                "-V" | "--version" => {
                    println!("blossomd {}", env!("CARGO_PKG_VERSION"));
                    return Ok(None);
                }
                "-h" | "--help" => {
                    println!("{USAGE}");
                    return Ok(None);
                }
                other => match other.strip_prefix("--config=") {
                    Some(path) => parsed.config = Some(path.into()),
                    None => anyhow::bail!("unknown argument: {other}\n\n{USAGE}"),
                },
            }
        }
        Ok(Some(parsed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> anyhow::Result<Option<Args>> {
        Args::parse(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn parses_config_flag() {
        let expected = Args {
            config: Some("/etc/blossom/config.toml".into()),
        };
        assert_eq!(
            parse(&["--config", "/etc/blossom/config.toml"]).unwrap(),
            Some(expected)
        );
        assert_eq!(
            parse(&["--config=/x.toml"]).unwrap().unwrap().config,
            Some("/x.toml".into())
        );
    }

    #[test]
    fn no_args_is_default() {
        assert_eq!(parse(&[]).unwrap(), Some(Args::default()));
    }

    #[test]
    fn rejects_unknown_and_missing_value() {
        assert!(parse(&["--bogus"]).is_err());
        assert!(parse(&["--config"]).is_err());
    }
}
