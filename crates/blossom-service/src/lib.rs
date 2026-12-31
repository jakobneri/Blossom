//! Use-Cases, Autorisierung, Audit. Gemeinsame Schicht für REST und MCP.
//!
//! Alle Methoden sind synchron (SQLite); async-Aufrufer nutzen `spawn_blocking`.
//! Jede Änderung schreibt eine `revision` und einen `audit`-Eintrag in derselben
//! Transaktion. Löschen ist Soft-Delete.

mod assign;
mod audit;
mod code_graphs;
mod derive;
mod entries;
mod error;
mod folders;
mod fonts;
mod graph;
pub mod graph_analysis;
mod graphview;
mod health;
mod import;
mod invites;
mod knowledge;
mod maintenance;
pub mod metrics;
mod neu;
mod notes;
pub mod oauth;
mod passkey;
mod proposals;
mod recall;
mod reshape;
pub use reshape::ReshapeView;
mod remote;
mod remote_agent;
pub mod rights;
mod rules;
mod server_config;
mod session;
pub mod settings;
mod setup;
mod share;
mod snapshot;
mod stats;
mod suggestions;
mod threads;
mod tokens;
mod topics;
mod users;
mod visibility;
mod wake;
pub mod webauthn;
mod wege;
mod workspaces;

pub use assign::{
    AUTO_THRESHOLD, AssignItem, AssignRequest, AssignResponse, EntryCreated, MAX_ASSIGN_ITEMS,
    NewEntry, SuggestRequest, SuggestResponse,
};
pub use audit::AuditEntry;
pub use blossom_domain as domain;
pub use blossom_domain::{KnowledgeDetail, KnowledgeRef, RelatedKnowledge};
pub use blossom_embed as embed;
pub use blossom_ingest::ImportSource;
pub use blossom_ingest::RepoImporter;
pub use blossom_store::{Store, StoreError};
pub use code_graphs::{
    CodeAffectedLayer, CodeAffectedResult, CodeAffectedSymbol, CodeEdgeGroup, CodeExplainResult,
    CodeExplainedEdge, CodeGraphRef, CodeGraphView, CodeGraphViewEdge, CodeGraphViewNode,
    CodeGraphViewQuery, CodePathResult, CodePathStep, CodeSymbol, CodeSymbolHit, ImportCodeGraph,
};
pub use entries::{
    Author, EntryDetail, EntryHit, EntryLink, EntryPage, EntryQuery, EntrySummary, EntryTitleRef,
    FieldHits, FieldSearch, FieldSearchQuery, Placement, Suggestion, TopicRef,
};
pub use error::{ConflictItem, EntityCandidate, Error, LockedEntry, Result};
pub use folders::{FolderEntry, FolderListing, FolderOpResult};
pub use fonts::{Font, FontFile, MAX_FONT_BYTES, font_mime};
pub use graph::{EntityDetail, NodeRef, Relation, SearchHit, SearchQuery, SearchScope};
pub use graph_analysis::{
    AffectedLayer, AffectedNode, AffectedResult, AnalysisNode, CentralNode, ClusterRef,
    EdgeConfidence, EdgeGroup, ExplainedEdge, GraphInsights, NodeExplanation, PathStep,
    ShortestPathResult, TopicBridge,
};
pub use graphview::{Graph, GraphCluster, GraphEdge, GraphNode, GraphQuery, MergeSuggestion};
pub use health::{DatabaseHealth, EmbedModelState, HealthReport, HealthStatus};
pub use import::{
    ImportItem, ImportJob, ImportOptions, ImportReport, ImportStatus, SOURCE_VAULT,
    open_remote_blossom, open_vault,
};
pub use invites::{InviteInfo, InvitePreview, NewInvite};
pub use knowledge::KnowledgeQuery;
pub use maintenance::{
    ConflictPair, DuplicatePair, MAINTENANCE_CAP, MaintenanceList, MaintenanceReport,
};
pub use metrics::{ActorSlot, MetricRow, MetricsConfig};
pub use neu::{
    Counts, EntryKind, FieldView, FieldsView, MAX_READ_ITEMS, ReadItem, ReadRequest, TopicView,
};
pub use notes::{NoteQuery, Revision};
pub use passkey::{PasskeyInfo, PasskeyLoginFinish, PasskeyOptions, PasskeyRegisterFinish};
pub use proposals::ShareProposal;
pub use recall::RecallItem;
pub use remote::{
    MAX_FORWARD_BODY, RemoteCall, RemoteConfig, RemoteInstanceInfo, RemoteLinked, RemoteTeam,
};
pub use remote_agent::{AgentCall, AgentRemoteWorkspace, RemoteGrantInfo};
pub use rights::{ClientRights, DefaultRights, LockRef, LockState, MAX_LOCK_BATCH, RightsUpdate};
pub use rules::{NewRule, Rule, RuleList, RulePatch, SavedRule};
pub use server_config::{
    SPECS as SERVER_CONFIG_SPECS, ServerConfigBackend, ServerConfigItem, ServerConfigPatch,
};
pub use session::{
    GoogleIdentity, NewSession, SESSION_COOKIE, SESSION_TTL_MS, SessionAuth, SessionInfo,
};
pub use settings::{
    HISTORY_MAX_VALUE_BYTES, HISTORY_RETENTION, SettingChange, SettingsAuthor, SettingsChange,
    SettingsHistory,
};
pub use settings::{Hint, SchemaField, SchemaSection, Settings, SettingsPatch, SettingsSchema};
pub use setup::{LoginMethod, SetupRequest, SetupStatus};
pub use share::{ShareKind, ShareMode, Shared};
pub use snapshot::{SOURCE_BACKUP, open_snapshot};
pub use stats::{
    Bucket, ClientUsage, EmbedStats, Growth, GrowthDay, HistoryDay, Overview, QueryCount,
    QueryEntry, SearchStats, StatsReport, Timing,
};
pub use suggestions::{FolderSuggestion, LinkSuggestion, NoteSuggestions, TagSuggestion};
pub use threads::{
    CallRequest, InboxItem, NewThread, NewThreadMessage, ThreadAgent, ThreadAuthor, ThreadCall,
    ThreadDetail, ThreadMessage, ThreadPatch, ThreadSummary, WakeSetting,
};
pub use tokens::{Client, ClientKind};
pub use topics::Target;
pub use topics::{MergeRequest, NewTopic, TopicPatch};
pub use wake::{WakeHookCreated, WakeJob, wake_signature};
pub use wege::definitions as wege_definitions;
pub use workspaces::{Member, WorkspaceInfo};

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Instant,
};

use blossom_embed::EmbedModel;

use blossom_domain::{Actor, Scope};

pub(crate) const DEFAULT_LIMIT: u32 = 100;
pub(crate) const MAX_LIMIT: u32 = 1000;

/// Einstiegspunkt der Service-Schicht. REST (`blossom-api`) und MCP (`blossom-mcp`)
/// halten eine geteilte Instanz und rufen nur hierüber Logik auf.
pub struct Service {
    store: Store,
    started: Instant,
    /// Embedding-Modell; ohne Modell gibt es nur Volltextsuche.
    embed: Option<Arc<EmbedModel>>,
    /// Wird nach Änderungen am Suchindex aufgerufen (weckt den Embedding-Worker).
    on_change: Option<Arc<dyn Fn() + Send + Sync>>,
    /// Schwellen und `k`, zur Laufzeit änderbar ([`Service::set_thresholds`]).
    similar: std::sync::RwLock<SimilarSettings>,
    metrics: Option<Arc<metrics::Recorder>>,
    /// Zuordnung Themenname → Hauptgruppe (ADR 0017), je (Name, Wortliste) einmal berechnet.
    group_cache: Mutex<HashMap<(String, String), Option<String>>>,
    /// Repo-Import für Code-Graphen (ADR 0019); `None` = aus.
    repo_importer: Option<blossom_ingest::RepoImporter>,
    /// Höchstens ein Repo-Import gleichzeitig (Pi-RAM).
    repo_import_lock: Mutex<()>,
    /// Einmal-Token des Browser-Setups, solange es noch keinen Nutzer gibt.
    setup_token: Mutex<Option<String>>,
    /// Betriebswerte aus der `config.toml` (S1b); `None` = nicht verfügbar.
    server_config: Option<Arc<dyn ServerConfigBackend>>,
    /// Verbindung zu fremden Instanzen (ADR 0030); `None` = aus.
    remote: Option<remote::RemoteConfig>,
    remote_in_flight: std::sync::atomic::AtomicUsize,
    /// Zustell-Worker für Weck-Aufträge (ADR 0031); `None` = aus.
    wake: Option<Arc<dyn Fn(wake::WakeJob) -> bool + Send + Sync>>,
    /// Gleichzeitige Aufrufe je Agent-Client an fremde Instanzen.
    remote_agent_in_flight: Mutex<HashMap<blossom_domain::Id, usize>>,
    /// Gibt es verknüpfte Konten (ohne persönlichen Workspace)? Nur dann kostet die Prüfung etwas.
    linked_possible: std::sync::atomic::AtomicBool,
    /// Passkeys: Origin und RP-ID aus `server.public_url`, offene Challenges (5 min).
    passkeys: passkey::State,
}

impl std::fmt::Debug for Service {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Service")
            .field("embed", &self.embed)
            .finish_non_exhaustive()
    }
}

/// `similar`-Kanten (Spec §8): Top-k Nachbarn über einer Schwelle; dazu die
/// Schwelle des Dubletten-Schutzes für Agent-Wissen (ADR 0005).
#[derive(Debug, Clone, Copy)]
pub struct SimilarSettings {
    pub k: usize,
    pub threshold: f64,
    pub duplicate_threshold: f64,
    pub related_threshold: f64,
}

impl Default for SimilarSettings {
    fn default() -> Self {
        Self {
            k: 5,
            threshold: 0.75,
            duplicate_threshold: 0.95,
            related_threshold: 0.8,
        }
    }
}

impl Service {
    pub fn new(store: Store) -> Self {
        let linked = store.read(|r| r.any_linked_user()).unwrap_or(true);
        Self {
            store,
            started: Instant::now(),
            embed: None,
            on_change: None,
            similar: std::sync::RwLock::new(SimilarSettings::default()),
            metrics: None,
            group_cache: Mutex::new(HashMap::new()),
            repo_importer: None,
            repo_import_lock: Mutex::new(()),
            setup_token: Mutex::new(None),
            server_config: None,
            remote: None,
            remote_in_flight: std::sync::atomic::AtomicUsize::new(0),
            wake: None,
            remote_agent_in_flight: Mutex::new(HashMap::new()),
            linked_possible: std::sync::atomic::AtomicBool::new(linked),
            passkeys: passkey::State::default(),
        }
    }

    pub fn with_repo_importer(mut self, importer: blossom_ingest::RepoImporter) -> Self {
        self.repo_importer = Some(importer);
        self
    }

    pub fn with_embedder(mut self, model: Arc<EmbedModel>, similar: SimilarSettings) -> Self {
        self.embed = Some(model);
        self.similar = std::sync::RwLock::new(similar);
        self
    }

    /// Aktuelle `similar`-Einstellungen (Kopie).
    pub(crate) fn similar(&self) -> SimilarSettings {
        *self.similar.read().unwrap_or_else(|e| e.into_inner())
    }

    /// Ändert die Schwellen im Betrieb; `k` bleibt.
    pub fn set_thresholds(&self, similar: f64, related: f64, duplicate: f64) {
        let mut s = self.similar.write().unwrap_or_else(|e| e.into_inner());
        s.threshold = similar;
        s.related_threshold = related;
        s.duplicate_threshold = duplicate;
    }

    pub fn with_change_hook(mut self, hook: impl Fn() + Send + Sync + 'static) -> Self {
        self.on_change = Some(Arc::new(hook));
        self
    }

    pub fn embed_model(&self) -> Option<&Arc<EmbedModel>> {
        self.embed.as_ref()
    }

    /// Reicht ein Schreib-Ergebnis durch und weckt bei Erfolg den Embedding-Worker.
    pub(crate) fn notify<T>(&self, r: Result<T>) -> Result<T> {
        if r.is_ok()
            && let Some(hook) = &self.on_change
        {
            hook();
        }
        r
    }
}

impl Service {
    /// Snapshot der Datenbank für Backup und Deploy (Spec §16).
    pub fn snapshot(&self, dest: &std::path::Path) -> Result<()> {
        Ok(self.store.snapshot(dest)?)
    }
}

pub(crate) fn require(actor: &Actor, scope: Scope) -> Result<()> {
    if actor.has(scope) {
        Ok(())
    } else if actor.has_scope(scope)
        && let Some(right) = domain::Right::for_scope(scope)
    {
        Err(Error::RightMissing(right.as_str()))
    } else {
        Err(Error::Forbidden(scope))
    }
}

/// Ein Recht verlangen (z. B. `delete`), unabhängig von Scopes.
pub(crate) fn require_right(actor: &Actor, right: domain::Right) -> Result<()> {
    if actor.has_right(right) {
        Ok(())
    } else {
        Err(Error::RightMissing(right.as_str()))
    }
}

pub(crate) fn clamp_limit(limit: Option<u32>) -> u32 {
    limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
}
