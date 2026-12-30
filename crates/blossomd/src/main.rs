//! `blossomd`: ein Prozess für API, MCP, OAuth, Worker und Web-Assets (Spec §5).

mod backup;
mod cli;
mod config;
mod guard;
mod legal;
mod live_config;
mod remote_key;
mod schedule;
mod setup;
mod update;
mod wake;
mod web;

use std::{
    sync::{Arc, OnceLock, Weak},
    time::{Duration, Instant},
};

use anyhow::Context;
use blossom_embed::{EmbedModel, Embedder, ModelEvent, OnnxConfig, OnnxEmbedder};
use blossom_service::{MetricRow, MetricsConfig, Service, SimilarSettings, Store};
use cli::{Args, Command};
use config::Config;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

fn main() -> anyhow::Result<()> {
    let started = Instant::now();
    // Vor dem Start weiterer Threads (Tokio, ONNX-Runtime).
    blossom_service::embed::tune_allocator();
    let Some(args) = Args::parse(std::env::args().skip(1))? else {
        return Ok(());
    };

    // Nur lesen: weder Konfiguration noch Migration, damit auch Kopien fremder Schemas geprüft werden.
    if let Command::Verify { file } = &args.command {
        Store::verify_file(file).with_context(|| format!("verifying {}", file.display()))?;
        println!(
            "integrity_check ok (blossomd {})",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }

    init_tracing();
    let config = Config::load(args.config.as_deref())?;

    if let Command::Snapshot { dest } = &args.command {
        open_service(&config)?
            .snapshot(dest)
            .with_context(|| format!("writing snapshot {}", dest.display()))?;
        tracing::info!(dest = %dest.display(), "snapshot written");
        return Ok(());
    }

    if let Command::TokenCreate { name, kind, scopes } = args.command {
        let service = open_service(&config)?;
        let owner = service.ensure_owner(&owner_email(&config))?;
        let (client, token) = service.create_api_token(owner, &name, kind, &scopes)?;
        eprintln!(
            "Created client {} ({}). The token is shown only once:",
            client.name, client.id
        );
        println!("{token}");
        return Ok(());
    }

    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(config.server.worker_threads)
        .enable_io()
        .enable_time()
        .build()
        .context("building tokio runtime")?
        .block_on(run(config, args.config.clone(), started))
}

async fn run(
    mut config: Config,
    config_path: Option<std::path::PathBuf>,
    started: Instant,
) -> anyhow::Result<()> {
    let notify = Arc::new(tokio::sync::Notify::new());
    // Der Service entsteht nach dem Modell; Modell-Ereignisse finden ihn hierüber.
    let service_ref: Arc<OnceLock<Weak<Service>>> = Arc::new(OnceLock::new());
    let flush = Arc::new(MetricsWake::default());
    let secrets = config::Secrets::load(config.auth.secrets_file.as_deref())?;
    let harden = blossom_api::harden::Harden::new(harden_config(&config)?);
    let live_config = Arc::new(live_config::LiveConfig::load(
        &mut config,
        harden.clone(),
        Arc::clone(&service_ref),
        Arc::clone(&notify),
    ));
    let mut service = open_service(&config)?
        .with_server_config(live_config)
        .with_metrics(
            MetricsConfig {
                enabled: config.metrics.enabled,
                retention_days: config.metrics.retention_days,
                store_queries: config.metrics.store_queries,
            },
            {
                let flush = Arc::clone(&flush);
                move |full| flush.wake(full)
            },
        );
    if config.code.enabled {
        service = service.with_repo_importer(blossom_service::RepoImporter {
            git_bin: config.code.git_bin.clone(),
            graphify_bin: config.code.graphify_bin.clone(),
            github_token: Some(secrets.github_token.trim().to_owned()).filter(|t| !t.is_empty()),
            timeout: std::time::Duration::from_secs(config.code.timeout_secs.max(10)),
        });
    }
    // Weck-Meldungen an Agenten (ADR 0031): der Service gibt Aufträge in den Kanal, ein Task sendet.
    let (wake_tx, wake_rx) = tokio::sync::mpsc::channel::<blossom_service::WakeJob>(wake::QUEUE);
    service = service.with_wake_worker(move |job| wake_tx.try_send(job).is_ok());
    match remote_key::load_or_create(&config.storage.data_dir) {
        Ok(key) => service = service.with_remote(blossom_service::RemoteConfig::new(key)),
        Err(e) => tracing::error!(error = %e, "linking other servers is off (no usable key file)"),
    }
    if let Some(model) = embed_model(&config, Arc::clone(&service_ref), Arc::clone(&notify)) {
        service = service
            .with_embedder(
                model,
                SimilarSettings {
                    k: config.embed.similar_k,
                    threshold: config.embed.similar_threshold,
                    duplicate_threshold: config.embed.duplicate_threshold,
                    related_threshold: config.embed.related_threshold,
                },
            )
            .with_change_hook({
                let notify = Arc::clone(&notify);
                move || notify.notify_one()
            });
    }
    if let Some(url) = config.server.public_url.as_deref() {
        service.set_public_url(url);
    }
    let service = Arc::new(service);
    let _ = service_ref.set(Arc::downgrade(&service));
    tokio::spawn(wake::run(Arc::clone(&service), wake_rx));
    if service.metrics_enabled() {
        tokio::spawn(metrics_writer(Arc::clone(&service), Arc::clone(&flush)));
    }
    if service.embed_model().is_some() {
        if config.embed.preload
            && let Some(model) = service.embed_model().cloned()
        {
            // Im Hintergrund, damit der Start schnell bleibt.
            tokio::task::spawn_blocking(move || {
                if let Err(e) = model.preload() {
                    tracing::warn!(error = %e, "embedding model preload failed");
                }
            });
        }
        notify.notify_one(); // Bestand ohne Vektoren abarbeiten
        tokio::spawn(embed_worker(Arc::clone(&service), Arc::clone(&notify)));
    }
    if config.auth.allowed_google_accounts.is_empty() {
        // Frische Instanz ohne vorkonfiguriertes Konto: Browser-Setup (ADR 0020).
        if let Some(token) = service.begin_setup()? {
            let base = config
                .server
                .public_url
                .clone()
                .unwrap_or_else(|| format!("http://{}", config.server.listen));
            tracing::warn!(
                "setup required: open {}/setup and enter this one-time token: {token}",
                base.trim_end_matches('/')
            );
        }
    } else {
        service.ensure_owner(&owner_email(&config))?;
    }
    let indexed = service.reindex_missing()?;
    if indexed > 0 {
        tracing::info!(indexed, "search index backfilled");
    }
    let mut app = blossom_api::router(Arc::clone(&service));
    let mcp_hosts: Vec<String> = config
        .server
        .public_url
        .as_deref()
        .and_then(public_host)
        .into_iter()
        .collect();
    app = app.merge(blossom_mcp::router(Arc::clone(&service), &mcp_hosts));
    let public_url = config
        .server
        .public_url
        .as_deref()
        .map(|u| u.trim_end_matches('/').to_owned());
    let google_enabled = secrets.google().is_some() && public_url.is_some();
    let (g_id, g_secret) = secrets
        .google()
        .map(|(i, s)| (i.to_owned(), s.to_owned()))
        .unwrap_or_default();
    let schedule = schedule::ScheduleStore::load(&config.storage.data_dir);
    let backup_ctx = backup::BackupCtx::new(
        Arc::clone(&service),
        &config.storage.data_dir,
        config.backup.snapshot_dir.clone(),
        config_path.clone(),
        g_id,
        g_secret,
        Arc::clone(&schedule),
    );
    backup::spawn_scheduler(Arc::clone(&backup_ctx));
    app = app.merge(backup::router(Arc::clone(&backup_ctx)));
    let update_ctx = update::UpdateCtx::new(
        Arc::clone(&service),
        &config.storage.data_dir,
        config.update.check,
        config.update.repo.clone(),
        std::env::var("BLOSSOM_UPDATER_URL").ok(),
        std::env::var("BLOSSOM_UPDATER_TOKEN").ok(),
        config.update.trigger_file.clone(),
        Arc::clone(&schedule),
        Arc::clone(&backup_ctx),
    );
    update::spawn_scheduler(Arc::clone(&update_ctx));
    app = app.merge(update::router(update_ctx));
    app = app.merge(schedule::router(Arc::clone(&service), schedule));
    match (secrets.google(), config.server.public_url.as_deref()) {
        (Some((id, secret)), Some(public_url)) => {
            let public_url = public_url.trim_end_matches('/');
            let redirect = format!("{public_url}/oauth/google/callback");
            let google = blossom_auth::GoogleLogin {
                oidc: Arc::new(blossom_auth::GoogleOidc::new(
                    id.to_owned(),
                    secret.to_owned(),
                    redirect.clone(),
                )),
                allowed_accounts: Arc::new(config.auth.allowed_google_accounts.clone()),
                secure_cookies: public_url.starts_with("https://"),
                backup: Some(Arc::new(backup::DriveSink(Arc::clone(&backup_ctx)))),
            };
            app = app.merge(blossom_auth::google_router(Arc::clone(&service), google));
            tracing::info!(%redirect, "google login enabled");
        }
        _ => tracing::info!(
            "google login disabled (needs google_client_id/secret in secrets file and server.public_url)"
        ),
    }
    drop(secrets);
    if let Some(issuer) = public_url {
        let oauth = blossom_auth::OAuthServer {
            issuer,
            google_login: google_enabled,
        };
        let metadata = oauth.resource_metadata_url();
        app = app
            .merge(blossom_auth::oauth_router(Arc::clone(&service), oauth))
            .layer(axum::middleware::map_response(
                move |res: axum::response::Response| {
                    let metadata = metadata.clone();
                    async move { with_resource_metadata(res, &metadata) }
                },
            ));
        tracing::info!("oauth authorization server enabled");
    }

    let restart = Arc::new(tokio::sync::Notify::new());
    let restart_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    app = app.merge(setup::router(setup::SetupCtx {
        service: Arc::clone(&service),
        config_path,
        secrets_path: config.auth.secrets_file.clone(),
        restart: Arc::clone(&restart),
        restart_flag: Arc::clone(&restart_flag),
    }));

    let contact = config
        .server
        .contact_email
        .clone()
        .or_else(|| config.auth.allowed_google_accounts.first().cloned());
    app = app.merge(legal::router(contact));
    app = app.merge(web::neu_router(Arc::clone(&service)));
    app = app.fallback(axum::routing::get(web::serve));

    // Außen um alle Router, damit MatchedPath und Status feststehen.
    app = app.layer(axum::middleware::from_fn_with_state(
        Arc::clone(&service),
        blossom_api::metrics::layer,
    ));

    app = app.layer(axum::middleware::from_fn_with_state(
        harden,
        blossom_api::harden::layer,
    ));

    let listener = TcpListener::bind(config.server.listen)
        .await
        .with_context(|| format!("binding {}", config.server.listen))?;
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        listen = %listener.local_addr()?,
        startup_ms = started.elapsed().as_millis() as u64,
        "blossomd ready"
    );

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        tokio::select! {
            () = shutdown_signal() => {}
            () = restart.notified() => {}
        }
    })
    .await
    .context("serving HTTP")?;
    if let Err(e) = tokio::task::spawn_blocking(move || service.flush_metrics()).await? {
        tracing::warn!(error = %e, "metrics not flushed on shutdown");
    }
    tracing::info!("blossomd stopped");
    if restart_flag.load(std::sync::atomic::Ordering::SeqCst) {
        return reexec();
    }
    Ok(())
}

/// Startet denselben Befehl neu (Browser-Setup hat die Konfiguration geändert). `exec`
/// ersetzt den Prozess; PID, systemd-Dienst und Container bleiben bestehen.
#[cfg(unix)]
fn reexec() -> anyhow::Result<()> {
    use std::os::unix::process::CommandExt;
    let exe = std::env::current_exe().context("locating own executable")?;
    tracing::info!("restarting to apply the new configuration");
    let err = std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .exec();
    Err(anyhow::Error::new(err).context("re-executing blossomd"))
}

#[cfg(not(unix))]
fn reexec() -> anyhow::Result<()> {
    anyhow::bail!("restart required: start blossomd again to apply the new configuration")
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

/// 401 nennt das Protected-Resource-Metadata-Dokument (RFC 9728, MCP-Autorisierung).
fn with_resource_metadata(
    mut res: axum::response::Response,
    metadata: &str,
) -> axum::response::Response {
    if res.status() == axum::http::StatusCode::UNAUTHORIZED
        && let Ok(v) =
            axum::http::HeaderValue::from_str(&format!("Bearer resource_metadata=\"{metadata}\""))
    {
        res.headers_mut()
            .insert(axum::http::header::WWW_AUTHENTICATE, v);
    }
    res
}

/// Host (mit Port, falls angegeben) aus der öffentlichen URL.
fn public_host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?;
    (!host.is_empty()).then(|| host.to_owned())
}

fn harden_config(config: &Config) -> anyhow::Result<blossom_api::harden::HardenConfig> {
    let client_ip_header = config
        .server
        .client_ip_header
        .as_deref()
        .map(|h| axum::http::HeaderName::try_from(h.to_ascii_lowercase()))
        .transpose()
        .context("invalid server.client_ip_header")?;
    Ok(blossom_api::harden::HardenConfig {
        requests_per_minute: config.limits.requests_per_minute,
        auth_requests_per_minute: config.limits.auth_requests_per_minute,
        client_ip_header,
        hsts: config
            .server
            .public_url
            .as_deref()
            .is_some_and(|u| u.starts_with("https://")),
    })
}

/// Embedding-Modell aus der Config; geladen wird erst beim ersten Bedarf.
fn embed_model(
    config: &Config,
    service: Arc<OnceLock<Weak<Service>>>,
    worker: Arc<tokio::sync::Notify>,
) -> Option<Arc<EmbedModel>> {
    let Some(model_dir) = config.embed.model_dir.clone() else {
        tracing::info!("embeddings disabled (embed.model_dir not set): full-text search only");
        return None;
    };
    let onnx = OnnxConfig {
        runtime_lib: config
            .embed
            .onnxruntime
            .clone()
            .unwrap_or_else(|| model_dir.join("libonnxruntime.so")),
        model_dir,
        threads: config.embed.threads,
        max_tokens: 512,
    };
    tracing::info!(model = %config.embed.model, dir = %onnx.model_dir.display(), "embeddings enabled (lazy)");
    Some(Arc::new(
        EmbedModel::new(
            Duration::from_secs(config.embed.unload_after_idle_secs),
            move || Ok(Box::new(OnnxEmbedder::load(&onnx)?) as Box<dyn Embedder>),
        )
        .with_listener(move |e| {
            // Lädt eine Suche das Modell, schläft der Worker ohne Frist; wecken, damit er
            // die Leerlauf-Frist zum Entladen setzt.
            if matches!(e, ModelEvent::Loaded { .. }) {
                worker.notify_one();
            }
            if let Some(svc) = service.get().and_then(Weak::upgrade) {
                svc.record(model_metric(e));
            }
        }),
    ))
}

fn model_metric(e: ModelEvent) -> MetricRow {
    let rss = |b: Option<u64>| b.map(|b| b as i64);
    match e {
        ModelEvent::Loaded {
            duration,
            rss_bytes,
        } => MetricRow {
            size: rss(rss_bytes),
            ..MetricRow::new("embed_load", "model", duration.as_micros() as i64, true)
        },
        ModelEvent::LoadFailed { duration } => {
            MetricRow::new("embed_load", "model", duration.as_micros() as i64, false)
        }
        ModelEvent::Unloaded { rss_bytes } => MetricRow {
            size: rss(rss_bytes),
            ..MetricRow::new("embed_unload", "model", 0, true)
        },
    }
}

/// Signal an den Statistik-Schreiber: `full` heißt sofort schreiben.
#[derive(Default)]
struct MetricsWake {
    notify: tokio::sync::Notify,
    full: std::sync::atomic::AtomicBool,
}

impl MetricsWake {
    fn wake(&self, full: bool) {
        if full {
            self.full.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.notify.notify_one();
    }
}

/// Schreibt gepufferte Messwerte gebündelt: nach dem ersten Ereignis höchstens 5 s
/// warten (oder sofort, wenn der Puffer voll ist). Ohne Ereignisse schläft der Task.
async fn metrics_writer(service: Arc<Service>, wake: Arc<MetricsWake>) {
    const DELAY: Duration = Duration::from_secs(5);
    loop {
        wake.notify.notified().await;
        if !wake.full.swap(false, std::sync::atomic::Ordering::Relaxed) {
            tokio::select! {
                () = tokio::time::sleep(DELAY) => {}
                () = wake.notify.notified() => {}
            }
        }
        wake.full.store(false, std::sync::atomic::Ordering::Relaxed);
        let svc = Arc::clone(&service);
        match tokio::task::spawn_blocking(move || svc.flush_metrics()).await {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => tracing::warn!(error = %e, "writing metrics failed"),
            Err(e) => tracing::warn!(error = %e, "metrics task failed"),
        }
    }
}

/// Ereignisgesteuert (kein Polling): wacht bei Änderungen auf, rechnet fehlende Vektoren
/// in Batches und entlädt das Modell zur Leerlauf-Frist.
async fn embed_worker(service: Arc<Service>, notify: Arc<tokio::sync::Notify>) {
    loop {
        loop {
            let svc = Arc::clone(&service);
            match tokio::task::spawn_blocking(move || svc.embed_pending()).await {
                Ok(Ok(0)) => break,
                Ok(Ok(n)) => tracing::debug!(chunks = n, "embedded"),
                Ok(Err(e)) => {
                    tracing::warn!(error = %e, "embedding paused until next change");
                    break;
                }
                Err(e) => {
                    tracing::error!(error = %e, "embedding task failed");
                    break;
                }
            }
        }
        let deadline = service.embed_model().and_then(|m| m.idle_deadline());
        match deadline {
            Some(d) => {
                tokio::select! {
                    () = notify.notified() => {}
                    () = tokio::time::sleep_until(d.into()) => {
                        if let Some(m) = service.embed_model() {
                            m.unload_if_idle();
                        }
                    }
                }
            }
            None => notify.notified().await,
        }
    }
}

fn open_service(config: &Config) -> anyhow::Result<Service> {
    let svc = Service::new(open_store(config)?);
    // Einmalig: Instanzen vor dem Umstieg auf „Felder aus dem Inhalt“ behalten ihre Felder.
    let pinned = svc.pin_legacy_fields()?;
    if pinned > 0 {
        tracing::info!(pinned, "kept the previous fields of existing workspaces");
    }
    Ok(svc)
}

/// Besitzer der Daten: das erste zugelassene Google-Konto (Spec §11), sonst ein Platzhalter.
/// Der Google-Login ordnet sich später über die E-Mail zu.
fn owner_email(config: &Config) -> String {
    config
        .auth
        .allowed_google_accounts
        .first()
        .cloned()
        .unwrap_or_else(|| "owner@localhost".into())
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
    // Logs nach stderr, damit stdout für Ausgaben wie Tokens frei bleibt.
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr);
    if std::env::var_os("JOURNAL_STREAM").is_some() {
        builder.without_time().with_ansi(false).init();
    } else {
        builder.init();
    }
}
