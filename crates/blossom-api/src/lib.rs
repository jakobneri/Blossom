//! REST-Handler (/api/v1), OpenAPI.
//!
//! Handler sind dünn: Eingaben entgegennehmen, die Service-Schicht aufrufen, Antwort
//! serialisieren. Service-Aufrufe sind synchron (SQLite) und laufen über `spawn_blocking`.

mod admin;
mod auth;
mod code_graphs;
mod error;
mod folders;
mod fonts;
mod graph;
pub mod harden;
mod import;
mod knowledge;
mod maintenance;
pub mod metrics;
mod neu;
mod notes;
mod remote;
mod rights;
mod server_config;
mod session;
mod settings;
mod threads;
mod wege;
mod workspaces;

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::DefaultBodyLimit,
    handler::Handler,
    routing::{get, post},
};
use blossom_service::{Error, Service};
use utoipa::{
    Modify, OpenApi,
    openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme},
};

pub use auth::{Auth, CSRF_HEADER};
pub use error::{ApiError, ApiResult, ErrorBody};

pub type AppState = Arc<Service>;

/// Größte Anfrage: Notizen sind auf 1 MiB begrenzt, plus JSON-Overhead.
const BODY_LIMIT: usize = 2 * 1024 * 1024;
/// `POST /api/v1/import/vault`: ZIP eines Obsidian-Vaults (ADR 0022).
const IMPORT_BODY_LIMIT: usize = 128 * 1024 * 1024;
/// `POST /api/v1/fonts`: 1 MB Datei plus Formular-Overhead.
const FONT_BODY_LIMIT: usize = 1024 * 1024 + 64 * 1024;
/// Nur `POST /api/v1/code-graphs` darf größere Graphify-Exports annehmen (ADR 0010).
const CODE_GRAPH_BODY_LIMIT: usize = 16 * 1024 * 1024;

#[derive(OpenApi)]
#[openapi(
    info(title = "Blossom API", description = "Persönliches AI-Gedächtnis. Zeitstempel sind Unix-Millisekunden (UTC)."),
    servers((url = "/api/v1")),
    paths(
        admin::health,
        notes::list, notes::create, notes::by_path, notes::get, notes::update, notes::delete,
        notes::revisions, notes::suggestions, notes::restore, notes::rename,
        folders::tree, folders::list, folders::create, folders::delete,
        folders::move_folder, folders::move_notes,
        knowledge::list, knowledge::create, knowledge::get, knowledge::update, knowledge::delete,
        knowledge::revisions, knowledge::restore,
        maintenance::report,
        graph::search, graph::entity,
        graph::graph, graph::neighbors, graph::suggestions, graph::merge,
        code_graphs::import, code_graphs::import_repo, code_graphs::list, code_graphs::symbols, code_graphs::get,
        code_graphs::delete, code_graphs::graph,
        wege::list, wege::get,
        import::vault, import::backup, import::blossom, import::list, import::get,
        metrics::stats, admin::audit, admin::clients, admin::revoke_client,
        rights::get, rights::put, rights::me, rights::default_get, rights::default_put,
        rights::lock, rights::unlock, rights::lock_many, rights::unlock_many,
        session::info, session::login_token, session::login_password, session::logout,
        session::setup_status, session::setup, session::passkey_register_begin,
        session::passkey_register_finish, session::passkeys, session::passkey_delete,
        session::passkey_login_begin, session::passkey_login_finish,
        settings::get, settings::schema, settings::update, settings::history, settings::undo,
        server_config::get, server_config::update,
        neu::fields, neu::reshapes, neu::undo_reshape, neu::mark_read, neu::entries, neu::entry, neu::search_fields,
        neu::suggest, neu::assign, neu::rules, neu::create_rule, neu::update_rule, neu::delete_rule,
        neu::save_entry, neu::purge_entry, neu::create_topic, neu::update_topic, neu::merge_topic, neu::delete_topic,
        fonts::list, fonts::upload, fonts::delete, fonts::file,
        workspaces::list, workspaces::create, workspaces::members, workspaces::set_member,
        workspaces::remove_member, workspaces::create_invite, workspaces::list_invites,
        workspaces::revoke_invite, workspaces::invite_preview,
        remote::list, remote::link, remote::unlink, remote::teams, remote::grants, remote::grant,
        remote::revoke, workspaces::accept_invite,
        workspaces::invite_signup, workspaces::patch, workspaces::client_workspaces,
        workspaces::set_client_workspaces, workspaces::share, workspaces::share_proposals,
        workspaces::accept_share_proposal, workspaces::reject_share_proposal,
        threads::list, threads::create, threads::get, threads::patch, threads::post_message,
        threads::agents, threads::requests, threads::approve, threads::deny, threads::wake_list,
        threads::wake_set, threads::hook_set, threads::hook_clear,
    ),
    modifiers(&BearerAuth),
    tags(
        (name = "notes", description = "Notizen des Nutzers (Ordner, Editor)"),
        (name = "folders", description = "Virtuelle Ordner"),
        (name = "knowledge", description = "Agent-Wissen"),
        (name = "search", description = "Suche und Entitäten"),
        (name = "graph", description = "Graph-Ansicht, Nachbarn, Entitäten zusammenführen"),
        (name = "code-graphs", description = "Importierte Code-Graphen (Graphify)"),
        (name = "import", description = "Import aus Fremdquellen (Obsidian, Markdown-ZIP)"),
        (name = "fonts", description = "Eigene Schriften (nur Nutzer)"),
        (name = "settings", description = "Nutzer-Einstellungen (TOML-Datei, ADR 0012)"),
        (name = "neu", description = "Felder, Themen und Gelesen-Marken der neuen Oberfläche (ADR 0026)"),
        (name = "threads", description = "Threads in Teams mit Agenten auf Ruf (ADR 0031); Workspace per Header X-Workspace"),
        (name = "workspaces", description = "Teams, Mitglieder und Rollen (ADR 0021); Workspace-Wahl per Header X-Workspace"),
        (name = "system", description = "Status, Audit, Clients"),
    )
)]
pub struct ApiDoc;

struct BearerAuth;

impl Modify for BearerAuth {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "bearer",
            SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).build()),
        );
    }
}

/// Führt einen synchronen Service-Aufruf auf dem Blocking-Pool aus.
pub async fn blocking<T, F>(service: &AppState, f: F) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: FnOnce(&Service) -> Result<T, Error> + Send + 'static,
{
    let service = Arc::clone(service);
    tokio::task::spawn_blocking(move || f(&service))
        .await
        .map_err(|e| ApiError(Error::internal_task(e)))?
        .map_err(ApiError)
}

/// Baut den Router für `/health` und `/api/v1/*`.
pub fn router(service: AppState) -> Router {
    let v1 = Router::new()
        .route("/health", get(admin::health))
        .route("/openapi.json", get(openapi_json))
        .route("/notes", get(notes::list).post(notes::create))
        .route("/notes/by-path", get(notes::by_path))
        .route("/notes/move", post(folders::move_notes))
        .route(
            "/notes/{id}",
            get(notes::get).patch(notes::update).delete(notes::delete),
        )
        .route("/notes/{id}/rename", post(notes::rename))
        .route("/notes/{id}/revisions", get(notes::revisions))
        .route("/notes/{id}/suggestions", get(notes::suggestions))
        .route("/notes/{id}/revisions/{rev}/restore", post(notes::restore))
        .route(
            "/folders",
            get(folders::tree)
                .post(folders::create)
                .delete(folders::delete),
        )
        .route("/folders/list", get(folders::list))
        .route("/folders/move", post(folders::move_folder))
        .route("/knowledge", get(knowledge::list).post(knowledge::create))
        .route(
            "/knowledge/{id}",
            get(knowledge::get)
                .patch(knowledge::update)
                .delete(knowledge::delete),
        )
        .route("/knowledge/{id}/revisions", get(knowledge::revisions))
        .route(
            "/knowledge/{id}/revisions/{rev}/restore",
            post(knowledge::restore),
        )
        .route("/maintenance", get(maintenance::report))
        .route("/search", get(graph::search))
        .route("/entities/suggestions", get(graph::suggestions))
        .route("/entities/{id}", get(graph::entity))
        .route("/entities/{id}/merge", post(graph::merge))
        .route("/graph", get(graph::graph))
        .route("/graph/node/{kind}/{id}/neighbors", get(graph::neighbors))
        .route(
            "/code-graphs",
            get(code_graphs::list)
                .post(code_graphs::import.layer(DefaultBodyLimit::max(CODE_GRAPH_BODY_LIMIT))),
        )
        .route("/code-graphs/import-repo", post(code_graphs::import_repo))
        .route("/code-graphs/symbols", get(code_graphs::symbols))
        .route(
            "/code-graphs/{id}",
            get(code_graphs::get).delete(code_graphs::delete),
        )
        .route("/code-graphs/{id}/graph", get(code_graphs::graph))
        .route("/wege", get(wege::list))
        .route("/wege/{id}", get(wege::get))
        .route(
            "/import/vault",
            post(import::vault.layer(DefaultBodyLimit::max(IMPORT_BODY_LIMIT))),
        )
        .route(
            "/import/backup",
            post(import::backup.layer(DefaultBodyLimit::max(IMPORT_BODY_LIMIT))),
        )
        .route("/import/blossom", post(import::blossom))
        .route("/import", get(import::list))
        .route("/import/{id}", get(import::get))
        .route("/fields", get(neu::fields))
        .route("/fields/reshapes", get(neu::reshapes))
        .route("/fields/reshapes/{id}/undo", post(neu::undo_reshape))
        .route("/entries", get(neu::entries).post(neu::save_entry))
        .route("/entries/read", post(neu::mark_read))
        .route("/entries/suggest", post(neu::suggest))
        .route("/entries/assign", post(neu::assign))
        .route("/topics", post(neu::create_topic))
        .route(
            "/topics/{id}",
            axum::routing::patch(neu::update_topic).delete(neu::delete_topic),
        )
        .route("/topics/{id}/merge", post(neu::merge_topic))
        .route("/rules", get(neu::rules).post(neu::create_rule))
        .route(
            "/rules/{id}",
            axum::routing::patch(neu::update_rule).delete(neu::delete_rule),
        )
        .route(
            "/entries/{kind}/{id}",
            get(neu::entry).delete(neu::purge_entry),
        )
        .route("/search/fields", get(neu::search_fields))
        .route("/settings", get(settings::get).patch(settings::update))
        .route("/settings/schema", get(settings::schema))
        .route("/settings/history", get(settings::history))
        .route("/settings/history/{version}/undo", post(settings::undo))
        .route(
            "/fonts",
            get(fonts::list).post(fonts::upload.layer(DefaultBodyLimit::max(FONT_BODY_LIMIT))),
        )
        .route("/fonts/{id}", axum::routing::delete(fonts::delete))
        .route("/fonts/{id}/file", get(fonts::file))
        .route(
            "/server-config",
            get(server_config::get).patch(server_config::update),
        )
        .route(
            "/workspaces",
            get(workspaces::list).post(workspaces::create),
        )
        .route("/workspaces/{id}", axum::routing::patch(workspaces::patch))
        .route("/workspaces/{from}/share", post(workspaces::share))
        .route("/threads", get(threads::list).post(threads::create))
        .route("/threads/agents", get(threads::agents))
        .route("/threads/{id}", get(threads::get).patch(threads::patch))
        .route("/threads/{id}/messages", post(threads::post_message))
        .route("/agent-calls", get(threads::requests))
        .route("/agent-calls/{id}/approve", post(threads::approve))
        .route("/agent-calls/{id}/deny", post(threads::deny))
        .route("/agent-wake", get(threads::wake_list))
        .route("/agent-wake/{id}", axum::routing::put(threads::wake_set))
        .route(
            "/agent-wake/{id}/hook",
            axum::routing::put(threads::hook_set).delete(threads::hook_clear),
        )
        .route("/share-proposals", get(workspaces::share_proposals))
        .route(
            "/share-proposals/{id}/accept",
            post(workspaces::accept_share_proposal),
        )
        .route(
            "/share-proposals/{id}/reject",
            post(workspaces::reject_share_proposal),
        )
        .route(
            "/clients/{id}/workspaces",
            get(workspaces::client_workspaces).put(workspaces::set_client_workspaces),
        )
        .route(
            "/workspaces/{id}/members",
            get(workspaces::members).put(workspaces::set_member),
        )
        .route(
            "/workspaces/{id}/invites",
            get(workspaces::list_invites).post(workspaces::create_invite),
        )
        .route(
            "/workspaces/{id}/invites/{invite_id}",
            axum::routing::delete(workspaces::revoke_invite),
        )
        .route("/invites/{token}", get(workspaces::invite_preview))
        .route("/invites/{token}/accept", post(workspaces::accept_invite))
        .route("/invites/{token}/signup", post(workspaces::invite_signup))
        .route(
            "/workspaces/{id}/members/{user_id}",
            axum::routing::delete(workspaces::remove_member),
        )
        .route("/remote-instances", get(remote::list).post(remote::link))
        .route(
            "/remote-instances/{id}",
            axum::routing::delete(remote::unlink),
        )
        .route("/remote-instances/{id}/teams", get(remote::teams))
        .route("/clients/{id}/remote-grants", get(remote::grants))
        .route(
            "/clients/{id}/remote-grants/{remote}",
            axum::routing::put(remote::grant).delete(remote::revoke),
        )
        .route("/session", get(session::info))
        .route("/session/token", post(session::login_token))
        .route("/session/login", post(session::login_password))
        .route("/setup/status", get(session::setup_status))
        .route("/setup", post(session::setup))
        .route("/session/logout", post(session::logout))
        .route(
            "/session/passkey/register/begin",
            post(session::passkey_register_begin),
        )
        .route(
            "/session/passkey/register/finish",
            post(session::passkey_register_finish),
        )
        .route(
            "/session/passkey/login/begin",
            post(session::passkey_login_begin),
        )
        .route(
            "/session/passkey/login/finish",
            post(session::passkey_login_finish),
        )
        .route("/session/passkeys", get(session::passkeys))
        .route(
            "/session/passkeys/{id}",
            axum::routing::delete(session::passkey_delete),
        )
        .route("/audit", get(admin::audit))
        .route("/stats", get(metrics::stats))
        .route("/clients", get(admin::clients))
        .route("/clients/{id}", axum::routing::delete(admin::revoke_client))
        .route("/clients/me/rights", get(rights::me))
        .route(
            "/clients/default/rights",
            get(rights::default_get).put(rights::default_put),
        )
        .route("/clients/{id}/rights", get(rights::get).put(rights::put))
        .route("/entries/lock", post(rights::lock_many))
        .route("/entries/unlock", post(rights::unlock_many))
        .route("/entries/{kind}/{id}/lock", post(rights::lock))
        .route("/entries/{kind}/{id}/unlock", post(rights::unlock));

    // Aufrufe mit `X-Workspace: remote:…` gehen an eine verknüpfte Instanz (ADR 0030).
    let v1 = v1.layer(axum::middleware::from_fn_with_state(
        service.clone(),
        remote::forward,
    ));
    Router::new()
        // Ohne Präfix für Uptime-Checks und Reverse-Proxy-Health-Probes.
        .route("/health", get(admin::health))
        .nest("/api/v1", v1)
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .with_state(service)
}

async fn openapi_json() -> Json<utoipa::openapi::OpenApi> {
    Json(ApiDoc::openapi())
}
