//! Import aus Fremdquellen (ADR 0022). Quelle → neutrale Notizen → Vorschau oder Import.
//!
//! Wiederholbar: `import_map` merkt sich je Quelle und Schlüssel, welche Notiz entstand und
//! mit welchem Inhalt. Ein zweiter Lauf überspringt Unverändertes, aktualisiert, was sich
//! in der Quelle änderte, und fasst Notizen nicht an, die danach in Blossom bearbeitet oder
//! gelöscht wurden. Alles trägt `source=import` und gilt damit in MCP-Antworten als Daten.

use blossom_domain::{
    Actor, FolderPath, Id, KnowledgePatch, NewKnowledge, NewNote, NotePatch, NotePath, Scope,
    Source, Timestamp, now,
};
use blossom_ingest::{
    ImportSource, RemoteBlossom, SourceError, SourceKnowledge, SourceNote, VaultSource,
    parse_vault_zip,
};
use blossom_store::{ImportJobRow, ImportMapRow, Repo};
use serde::{Deserialize, Serialize};

use crate::{Error, Result, Service, require};

/// Quellart für Vault-ZIPs in `import_map` und `import_job`.
pub const SOURCE_VAULT: &str = blossom_ingest::VAULT_SOURCE_KIND;
const MAX_ITEMS: usize = 500;
const MAX_ERRORS: usize = 20;
const PROGRESS_EVERY: usize = 25;

#[derive(Debug, Clone, Default, Deserialize, utoipa::ToSchema)]
pub struct ImportOptions {
    /// Zielordner in Blossom; leer = Wurzel.
    #[serde(default)]
    pub folder: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImportStatus {
    /// Neu in Blossom.
    Create,
    /// Quelle hat sich seit dem letzten Import geändert.
    Update,
    /// Unverändert seit dem letzten Import.
    Unchanged,
    /// In Blossom nach dem Import bearbeitet: bleibt unberührt.
    LocalEdit,
    /// In Blossom gelöscht: bleibt gelöscht.
    LocalDelete,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ImportItem {
    pub path: String,
    pub status: ImportStatus,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ImportReport {
    pub dry_run: bool,
    pub total: usize,
    /// Davon Agent-Wissen (Rest: Notizen).
    pub knowledge: usize,
    pub create: usize,
    pub update: usize,
    pub unchanged: usize,
    pub local_edit: usize,
    pub local_delete: usize,
    pub failed: usize,
    /// Anhänge (Bilder, PDFs …): noch nicht importierbar.
    pub attachments_skipped: usize,
    pub hidden_skipped: usize,
    pub unreadable_skipped: usize,
    /// Bearbeitete Notizen (Fortschritt während des Laufs).
    pub done: usize,
    /// Die ersten Einträge, nach Status außer `unchanged`.
    pub items: Vec<ImportItem>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ImportJob {
    pub id: Id,
    pub source_kind: String,
    /// `running`, `done` oder `failed`.
    pub status: String,
    pub report: Option<ImportReport>,
    pub error: Option<String>,
    pub created_at: Timestamp,
    pub finished_at: Option<Timestamp>,
}

impl ImportReport {
    fn count(&mut self, path: &str, status: ImportStatus, message: Option<String>) {
        match status {
            ImportStatus::Create => self.create += 1,
            ImportStatus::Update => self.update += 1,
            ImportStatus::Unchanged => self.unchanged += 1,
            ImportStatus::LocalEdit => self.local_edit += 1,
            ImportStatus::LocalDelete => self.local_delete += 1,
            ImportStatus::Failed => {
                self.failed += 1;
                if let Some(m) = &message
                    && self.errors.len() < MAX_ERRORS
                {
                    self.errors.push(format!("{path}: {m}"));
                }
            }
        }
        if status != ImportStatus::Unchanged && self.items.len() < MAX_ITEMS {
            self.items.push(ImportItem {
                path: path.to_owned(),
                status,
                message,
            });
        }
    }
}

fn source_error(e: SourceError) -> Error {
    Error::Validation(blossom_domain::ValidationError::new("source", e.0))
}

/// Öffnet ein Vault-ZIP als Importquelle.
pub fn open_vault(zip: &[u8]) -> Result<Box<dyn ImportSource>> {
    let vault = parse_vault_zip(zip).map_err(|e| {
        Error::Validation(blossom_domain::ValidationError::new("file", e.to_string()))
    })?;
    Ok(Box::new(VaultSource(vault)))
}

/// Verbindet sich mit einem anderen Blossom-Server (blockierend, ein Aufruf zum Prüfen).
pub fn open_remote_blossom(url: &str, token: &str) -> Result<Box<dyn ImportSource>> {
    Ok(Box::new(
        RemoteBlossom::connect(url, token).map_err(source_error)?,
    ))
}

/// Was mit einem Eintrag zu tun ist, samt bekannter ID (für Wiederholungen).
struct Plan {
    status: ImportStatus,
    id: Option<Id>,
    /// Version für `update_*` (Optimistic Locking).
    version: Option<i64>,
    /// Gleiche Notiz schon vorhanden: Zuordnung nachtragen.
    adopt: Option<(Id, i64)>,
}

impl Plan {
    fn new(status: ImportStatus, id: Option<Id>, version: Option<i64>) -> Self {
        Self {
            status,
            id,
            version,
            adopt: None,
        }
    }
}

/// Aktueller Stand eines früher importierten Objekts.
enum Existing {
    Missing,
    Deleted,
    Alive { version: i64 },
}

/// Gemeinsame Entscheidung für Notizen und Wissen anhand der Zuordnung.
fn decide(map: &ImportMapRow, existing: Existing, hash: &str) -> Plan {
    let id = Some(map.entity_id);
    match existing {
        // Zuordnung ohne Objekt (unterbrochener Lauf): neu anlegen, gleiche ID.
        Existing::Missing => Plan::new(ImportStatus::Create, id, None),
        Existing::Deleted => Plan::new(ImportStatus::LocalDelete, id, None),
        Existing::Alive { version } => {
            let pending = map.content_hash.is_none();
            if !pending && map.content_hash.as_deref() == Some(hash) {
                Plan::new(ImportStatus::Unchanged, id, None)
            } else if pending || map.entity_version == Some(version) {
                Plan::new(ImportStatus::Update, id, Some(version))
            } else {
                Plan::new(ImportStatus::LocalEdit, id, None)
            }
        }
    }
}

fn knowledge_label(k: &SourceKnowledge) -> String {
    let text: String = k.content.chars().take(60).collect();
    format!("Wissen: {}", text.replace('\n', " "))
}

impl Service {
    /// Vorschau: nichts wird geschrieben.
    pub fn preview_import(
        &self,
        actor: &Actor,
        source: &dyn ImportSource,
        opts: &ImportOptions,
    ) -> Result<ImportReport> {
        require(actor, Scope::NotesWrite)?;
        let folder = FolderPath::parse(&opts.folder)?;
        let kind = source.kind();
        let notes = source.notes().map_err(source_error)?;
        let knowledge = self.knowledge_of(actor, source)?;
        let mut report = report_for(source, &notes, &knowledge, true);
        for note in &notes {
            let result = self.plan_note(actor, &kind, &folder, note);
            let (status, msg) = match result {
                Ok(plan) => (plan.status, None),
                Err(e) => (ImportStatus::Failed, Some(e.to_string())),
            };
            report.count(&note.path, status, msg);
        }
        for k in &knowledge {
            let (status, msg) = match self.plan_knowledge(actor, &kind, k) {
                Ok(plan) => (plan.status, None),
                Err(e) => (ImportStatus::Failed, Some(e.to_string())),
            };
            report.count(&knowledge_label(k), status, msg);
        }
        report.done = report.total;
        Ok(report)
    }

    /// Wissen nur laden, wenn der Aufrufer es auch anlegen darf.
    fn knowledge_of(
        &self,
        actor: &Actor,
        source: &dyn ImportSource,
    ) -> Result<Vec<SourceKnowledge>> {
        if !actor.has(Scope::KnowledgeWrite) {
            return Ok(Vec::new());
        }
        source.knowledge().map_err(source_error)
    }

    /// Legt einen Import-Auftrag an; ausgeführt wird er mit [`Service::run_import_job`].
    pub fn create_import_job(&self, actor: &Actor, kind: &str) -> Result<ImportJob> {
        require(actor, Scope::NotesWrite)?;
        let id = Id::new();
        let ts = now();
        self.store
            .write(|repo| repo.import_job_insert(actor.owner_id, id, kind, ts))?;
        Ok(ImportJob {
            id,
            source_kind: kind.to_owned(),
            status: "running".into(),
            report: None,
            error: None,
            created_at: ts,
            finished_at: None,
        })
    }

    /// Führt den Import aus und hält den Auftrag aktuell. Blockiert; im Blocking-Pool aufrufen.
    pub fn run_import_job(
        &self,
        actor: &Actor,
        job: Id,
        source: &dyn ImportSource,
        opts: &ImportOptions,
    ) {
        let result = self.import_all(actor, job, source, opts);
        let ts = now();
        let (status, stats, error) = match result {
            Ok(report) => ("done", serde_json::to_string(&report).ok(), None),
            Err(e) => ("failed", None, Some(e.to_string())),
        };
        let stats = stats.unwrap_or_else(|| "{}".into());
        let _ = self.store.write(|repo| {
            // Bei Fehler den letzten Zwischenstand behalten.
            let keep = repo.import_job_get(actor.owner_id, job)?.map(|j| j.stats);
            let stats = if status == "failed" {
                keep.unwrap_or(stats)
            } else {
                stats
            };
            repo.import_job_update(
                actor.owner_id,
                job,
                status,
                &stats,
                error.as_deref(),
                Some(ts),
            )
        });
    }

    fn import_all(
        &self,
        actor: &Actor,
        job: Id,
        source: &dyn ImportSource,
        opts: &ImportOptions,
    ) -> Result<ImportReport> {
        let folder = FolderPath::parse(&opts.folder)?;
        let kind = source.kind();
        let notes = source.notes().map_err(source_error)?;
        let knowledge = self.knowledge_of(actor, source)?;
        let mut report = report_for(source, &notes, &knowledge, false);
        let mut actor = actor.clone();
        actor.source = Source::Import;

        for note in &notes {
            let (status, message) = match self.import_note(&actor, source, &kind, &folder, note) {
                Ok(status) => (status, None),
                Err(e) => (ImportStatus::Failed, Some(e.to_string())),
            };
            report.count(&note.path, status, message);
            self.step(&actor, job, &mut report);
        }
        for k in &knowledge {
            let (status, message) = match self.import_knowledge(&actor, &kind, k) {
                Ok(status) => (status, None),
                Err(e) => (ImportStatus::Failed, Some(e.to_string())),
            };
            report.count(&knowledge_label(k), status, message);
            self.step(&actor, job, &mut report);
        }
        Ok(report)
    }

    fn step(&self, actor: &Actor, job: Id, report: &mut ImportReport) {
        report.done += 1;
        if report.done.is_multiple_of(PROGRESS_EVERY)
            && let Ok(stats) = serde_json::to_string(report)
        {
            let _ = self.store.write(|repo| {
                repo.import_job_update(actor.owner_id, job, "running", &stats, None, None)
            });
        }
    }

    pub fn get_import_job(&self, actor: &Actor, id: Id) -> Result<ImportJob> {
        require(actor, Scope::NotesRead)?;
        let row = self
            .store
            .read(|repo| repo.import_job_get(actor.owner_id, id))?
            .ok_or(Error::NotFound)?;
        Ok(job_from_row(row))
    }

    pub fn list_import_jobs(&self, actor: &Actor) -> Result<Vec<ImportJob>> {
        require(actor, Scope::NotesRead)?;
        Ok(self
            .store
            .read(|repo| repo.import_job_list(actor.owner_id, 20))?
            .into_iter()
            .map(job_from_row)
            .collect())
    }

    /// Bestimmt, was mit einer Notiz zu tun ist, ohne zu schreiben.
    fn plan_note(
        &self,
        actor: &Actor,
        kind: &str,
        folder: &FolderPath,
        note: &SourceNote,
    ) -> Result<Plan> {
        let path = NotePath::parse(&format!("{}{}", folder.prefix(), note.path))?;
        self.store.read(|repo| {
            if let Some(map) = repo.import_map_get(actor.owner_id, kind, &note.key)? {
                let existing = match repo.get_note(actor.owner_id, map.entity_id)? {
                    None => Existing::Missing,
                    Some(n) if n.deleted_at.is_some() => Existing::Deleted,
                    Some(n) => Existing::Alive { version: n.version },
                };
                return Ok(decide(&map, existing, &note.hash));
            }
            // Noch nie importiert. Dieselbe Notiz kann schon in Blossom liegen (gleiche ID, z. B.
            // Backup der eigenen Instanz, oder gleicher Pfad und Inhalt).
            if let Some(id) = note.preferred_id
                && let Some(existing) = repo.get_note(actor.owner_id, id)?
            {
                return Ok(if existing.deleted_at.is_some() {
                    Plan::new(ImportStatus::LocalDelete, Some(id), None)
                } else {
                    Plan {
                        adopt: Some((id, existing.version)),
                        ..Plan::new(ImportStatus::Unchanged, Some(id), None)
                    }
                });
            }
            if let Some(existing) = repo.note_by_path(actor.owner_id, &path)?
                && note.body.as_deref() == Some(existing.body_md.as_str())
                && existing.title == note.title
            {
                return Ok::<_, Error>(Plan {
                    adopt: Some((existing.id, existing.version)),
                    ..Plan::new(ImportStatus::Unchanged, Some(existing.id), None)
                });
            }
            Ok(Plan::new(ImportStatus::Create, None, None))
        })
    }

    fn plan_knowledge(&self, actor: &Actor, kind: &str, k: &SourceKnowledge) -> Result<Plan> {
        self.store.read(|repo| {
            let Some(map) = repo.import_map_get(actor.owner_id, kind, &k.key)? else {
                if let Some(id) = k.preferred_id
                    && let Some(existing) = repo.get_knowledge(actor.owner_id, id)?
                {
                    return Ok(if existing.deleted_at.is_some() {
                        Plan::new(ImportStatus::LocalDelete, Some(id), None)
                    } else {
                        Plan {
                            adopt: Some((id, existing.version)),
                            ..Plan::new(ImportStatus::Unchanged, Some(id), None)
                        }
                    });
                }
                return Ok::<_, Error>(Plan::new(ImportStatus::Create, None, None));
            };
            let existing = match repo.get_knowledge(actor.owner_id, map.entity_id)? {
                None => Existing::Missing,
                Some(n) if n.deleted_at.is_some() => Existing::Deleted,
                Some(n) => Existing::Alive { version: n.version },
            };
            Ok(decide(&map, existing, &k.hash))
        })
    }

    fn import_note(
        &self,
        actor: &Actor,
        source: &dyn ImportSource,
        kind: &str,
        folder: &FolderPath,
        note: &SourceNote,
    ) -> Result<ImportStatus> {
        let plan = self.plan_note(actor, kind, folder, note)?;
        let owner = actor.owner_id;
        match plan.status {
            ImportStatus::Create => {
                let id = plan.id.or(note.preferred_id).unwrap_or_else(Id::new);
                let wanted = NotePath::parse(&format!("{}{}", folder.prefix(), note.path))?;
                let mut path = wanted.clone();
                // Belegter Pfad (andere Notiz): ausweichen statt abbrechen.
                for n in 2..=1000 {
                    let taken = self
                        .store
                        .read(|repo| repo.note_path_taken(owner, &path, Some(id)))?;
                    if !taken {
                        break;
                    }
                    path = wanted.with_suffix(n);
                }
                let body = self.body_of(source, note)?;
                // Zuerst die Zuordnung mit der künftigen ID: bricht der Lauf hier ab,
                // legt die Wiederholung die Notiz mit derselben ID an (kein Duplikat).
                self.store.write(|repo| {
                    repo.import_map_put(owner, kind, &note.key, "note", id, None, None, now())
                })?;
                let created = self.create_note(
                    actor,
                    NewNote {
                        id: Some(id),
                        path: Some(path.as_str().to_owned()),
                        title: note.title.clone(),
                        body_md: body,
                        tags: note.tags.clone(),
                        entities: note.entities.clone(),
                        links: Vec::new(),
                    },
                )?;
                self.remember(
                    owner,
                    kind,
                    &note.key,
                    "note",
                    created.id,
                    &note.hash,
                    created.version,
                )?;
            }
            ImportStatus::Update => {
                let id = plan.id.ok_or(Error::NotFound)?;
                let body = self.body_of(source, note)?;
                let updated = self.update_note(
                    actor,
                    id,
                    NotePatch {
                        version: plan.version,
                        title: Some(note.title.clone()),
                        body_md: Some(body),
                        tags: Some(note.tags.clone()),
                        ..NotePatch::default()
                    },
                )?;
                self.remember(
                    owner,
                    kind,
                    &note.key,
                    "note",
                    id,
                    &note.hash,
                    updated.version,
                )?;
            }
            ImportStatus::Unchanged => {
                if let Some((id, version)) = plan.adopt {
                    self.remember(owner, kind, &note.key, "note", id, &note.hash, version)?;
                }
            }
            _ => {}
        }
        Ok(plan.status)
    }

    fn body_of(&self, source: &dyn ImportSource, note: &SourceNote) -> Result<String> {
        match &note.body {
            Some(b) => Ok(b.clone()),
            None => source.load_body(note).map_err(source_error),
        }
    }

    fn import_knowledge(
        &self,
        actor: &Actor,
        kind: &str,
        k: &SourceKnowledge,
    ) -> Result<ImportStatus> {
        let plan = self.plan_knowledge(actor, kind, k)?;
        let owner = actor.owner_id;
        let source_ref = k
            .source_ref
            .clone()
            .or_else(|| Some(format!("import:{kind}")));
        match plan.status {
            ImportStatus::Create => {
                let id = plan.id.or(k.preferred_id).unwrap_or_else(Id::new);
                self.store.write(|repo| {
                    repo.import_map_put(owner, kind, &k.key, "knowledge", id, None, None, now())
                })?;
                let added = self.add_knowledge(
                    actor,
                    NewKnowledge {
                        id: Some(id),
                        content: k.content.clone(),
                        kind: k.kind,
                        scope: k.scope.clone(),
                        confidence: k.confidence,
                        source_ref,
                        valid_from: k.valid_from,
                        valid_to: k.valid_to,
                        entities: k.entities.clone(),
                        // Ein fast gleicher Eintrag wird übernommen, nicht verdoppelt.
                        allow_duplicate: false,
                        supersedes: None,
                    },
                )?;
                let adopted = added.knowledge;
                self.remember(
                    owner,
                    kind,
                    &k.key,
                    "knowledge",
                    adopted.id,
                    &k.hash,
                    adopted.version,
                )?;
                if added.duplicate.is_some() {
                    return Ok(ImportStatus::Unchanged);
                }
            }
            ImportStatus::Update => {
                let id = plan.id.ok_or(Error::NotFound)?;
                let updated = self.update_knowledge(
                    actor,
                    id,
                    KnowledgePatch {
                        version: plan.version,
                        content: Some(k.content.clone()),
                        kind: Some(k.kind),
                        scope: Some(k.scope.clone()),
                        confidence: Some(k.confidence),
                        source_ref: Some(source_ref),
                        valid_from: Some(k.valid_from),
                        valid_to: Some(k.valid_to),
                        ..KnowledgePatch::default()
                    },
                )?;
                self.remember(
                    owner,
                    kind,
                    &k.key,
                    "knowledge",
                    id,
                    &k.hash,
                    updated.version,
                )?;
            }
            ImportStatus::Unchanged => {
                if let Some((id, version)) = plan.adopt {
                    self.remember(owner, kind, &k.key, "knowledge", id, &k.hash, version)?;
                }
            }
            _ => {}
        }
        Ok(plan.status)
    }

    #[allow(clippy::too_many_arguments)] // eine Zeile von import_map
    fn remember(
        &self,
        owner: Id,
        kind: &str,
        key: &str,
        entity_kind: &str,
        id: Id,
        hash: &str,
        version: i64,
    ) -> Result<()> {
        self.store.write(|repo: &Repo<'_>| {
            repo.import_map_put(
                owner,
                kind,
                key,
                entity_kind,
                id,
                Some(hash),
                Some(version),
                now(),
            )
        })?;
        Ok(())
    }
}

fn report_for(
    source: &dyn ImportSource,
    notes: &[SourceNote],
    knowledge: &[SourceKnowledge],
    dry_run: bool,
) -> ImportReport {
    let skipped = source.skipped();
    ImportReport {
        dry_run,
        total: notes.len() + knowledge.len(),
        knowledge: knowledge.len(),
        attachments_skipped: skipped.attachments,
        hidden_skipped: skipped.hidden,
        unreadable_skipped: skipped.unreadable,
        ..ImportReport::default()
    }
}

fn job_from_row(row: ImportJobRow) -> ImportJob {
    ImportJob {
        id: row.id,
        source_kind: row.source_kind,
        status: row.status,
        report: serde_json::from_str(&row.stats).ok(),
        error: row.error,
        created_at: row.created_at,
        finished_at: row.finished_at,
    }
}
