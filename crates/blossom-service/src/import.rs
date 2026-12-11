//! Import aus Fremdquellen (ADR 0022). Quelle → neutrale Notizen → Vorschau oder Import.
//!
//! Wiederholbar: `import_map` merkt sich je Quelle und Schlüssel, welche Notiz entstand und
//! mit welchem Inhalt. Ein zweiter Lauf überspringt Unverändertes, aktualisiert, was sich
//! in der Quelle änderte, und fasst Notizen nicht an, die danach in Blossom bearbeitet oder
//! gelöscht wurden. Alles trägt `source=import` und gilt damit in MCP-Antworten als Daten.

use blossom_domain::{
    Actor, FolderPath, Id, NewNote, NotePatch, NotePath, Scope, Source, Timestamp, now,
};
use blossom_ingest::{VaultError, VaultNote, parse_vault_zip};
use blossom_store::ImportJobRow;
use serde::{Deserialize, Serialize};

use crate::{Error, Result, Service, require};

/// Quellart in `import_map` und `import_job`.
pub const SOURCE_VAULT: &str = "vault";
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

fn import_error(e: VaultError) -> Error {
    Error::Validation(blossom_domain::ValidationError::new("file", e.to_string()))
}

/// Was mit einer Quellnotiz zu tun ist, samt bekannter ID (für Wiederholungen).
struct Plan {
    status: ImportStatus,
    id: Option<Id>,
    /// Notizversion für `update_note`.
    version: Option<i64>,
    /// Bei `Unchanged` durch Übernahme einer gleichen Notiz: Zuordnung nachtragen.
    adopt: Option<(Id, i64)>,
}

impl Service {
    /// Vorschau: nichts wird geschrieben.
    pub fn preview_vault(
        &self,
        actor: &Actor,
        zip: &[u8],
        opts: &ImportOptions,
    ) -> Result<ImportReport> {
        require(actor, Scope::NotesWrite)?;
        let folder = FolderPath::parse(&opts.folder)?;
        let vault = parse_vault_zip(zip).map_err(import_error)?;
        let mut report = skipped_report(&vault, true);
        for note in &vault.notes {
            let status = match self.plan_note(actor, &folder, note) {
                Ok(plan) => (plan.status, None),
                Err(e) => (ImportStatus::Failed, Some(e.to_string())),
            };
            report.count(&note.path, status.0, status.1);
        }
        report.done = report.total;
        Ok(report)
    }

    /// Legt einen Import-Auftrag an; ausgeführt wird er mit [`Service::run_vault_job`].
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
    pub fn run_vault_job(&self, actor: &Actor, job: Id, zip: &[u8], opts: &ImportOptions) {
        let result = self.import_vault(actor, job, zip, opts);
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

    fn import_vault(
        &self,
        actor: &Actor,
        job: Id,
        zip: &[u8],
        opts: &ImportOptions,
    ) -> Result<ImportReport> {
        let folder = FolderPath::parse(&opts.folder)?;
        let vault = parse_vault_zip(zip).map_err(import_error)?;
        let mut report = skipped_report(&vault, false);
        let mut actor = actor.clone();
        actor.source = Source::Import;

        for note in &vault.notes {
            let (status, message) = match self.import_note(&actor, &folder, note) {
                Ok(status) => (status, None),
                Err(e) => (ImportStatus::Failed, Some(e.to_string())),
            };
            report.count(&note.path, status, message);
            report.done += 1;
            if report.done.is_multiple_of(PROGRESS_EVERY) {
                self.save_progress(&actor, job, &report);
            }
        }
        Ok(report)
    }

    fn save_progress(&self, actor: &Actor, job: Id, report: &ImportReport) {
        if let Ok(stats) = serde_json::to_string(report) {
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

    /// Bestimmt, was zu tun ist, ohne zu schreiben.
    fn plan_note(&self, actor: &Actor, folder: &FolderPath, note: &VaultNote) -> Result<Plan> {
        let path = NotePath::parse(&format!("{}{}", folder.prefix(), note.path))?;
        self.store.read(|repo| {
            let map = repo.import_map_get(actor.owner_id, SOURCE_VAULT, &note.key)?;
            if let Some(map) = &map {
                let id = map.entity_id;
                match repo.get_note(actor.owner_id, id)? {
                    // Zuordnung ohne Notiz (unterbrochener Lauf): neu anlegen, gleiche ID.
                    None => {
                        return Ok(Plan {
                            status: ImportStatus::Create,
                            id: Some(id),
                            version: None,
                            adopt: None,
                        });
                    }
                    Some(n) if n.deleted_at.is_some() => {
                        return Ok(plain(ImportStatus::LocalDelete, id));
                    }
                    Some(n) => {
                        let pending = map.content_hash.is_none();
                        if !pending && map.content_hash.as_deref() == Some(note.hash.as_str()) {
                            return Ok(plain(ImportStatus::Unchanged, id));
                        }
                        if pending || map.entity_version == Some(n.version) {
                            return Ok(Plan {
                                status: ImportStatus::Update,
                                id: Some(id),
                                version: Some(n.version),
                                adopt: None,
                            });
                        }
                        return Ok(plain(ImportStatus::LocalEdit, id));
                    }
                }
            }
            // Noch nie importiert. Dieselbe Notiz kann schon (anders) in Blossom liegen.
            if let Some(existing) = repo.note_by_path(actor.owner_id, &path)?
                && existing.title == note.title
                && existing.body_md == note.body
            {
                return Ok(Plan {
                    status: ImportStatus::Unchanged,
                    id: Some(existing.id),
                    version: None,
                    adopt: Some((existing.id, existing.version)),
                });
            }
            Ok::<_, Error>(Plan {
                status: ImportStatus::Create,
                id: None,
                version: None,
                adopt: None,
            })
        })
    }

    fn import_note(
        &self,
        actor: &Actor,
        folder: &FolderPath,
        note: &VaultNote,
    ) -> Result<ImportStatus> {
        let plan = self.plan_note(actor, folder, note)?;
        let owner = actor.owner_id;
        match plan.status {
            ImportStatus::Create => {
                let id = plan.id.unwrap_or_else(Id::new);
                let mut path = NotePath::parse(&format!("{}{}", folder.prefix(), note.path))?;
                // Belegter Pfad (andere Notiz): ausweichen statt abbrechen.
                for n in 2..=1000 {
                    let taken = self
                        .store
                        .read(|repo| repo.note_path_taken(owner, &path, Some(id)))?;
                    if !taken {
                        break;
                    }
                    path = NotePath::parse(&format!("{}{}", folder.prefix(), note.path))?
                        .with_suffix(n);
                }
                // Zuerst die Zuordnung mit der künftigen ID: bricht der Lauf hier ab,
                // legt die Wiederholung die Notiz mit derselben ID an (kein Duplikat).
                let ts = now();
                self.store.write(|repo| {
                    repo.import_map_put(owner, SOURCE_VAULT, &note.key, "note", id, None, None, ts)
                })?;
                let created = self.create_note(
                    actor,
                    NewNote {
                        id: Some(id),
                        path: Some(path.as_str().to_owned()),
                        title: note.title.clone(),
                        body_md: note.body.clone(),
                        tags: note.tags.clone(),
                        entities: Vec::new(),
                        links: Vec::new(),
                    },
                )?;
                self.remember(owner, note, created.id, created.version)?;
            }
            ImportStatus::Update => {
                let (id, version) = (plan.id.ok_or(Error::NotFound)?, plan.version);
                let updated = self.update_note(
                    actor,
                    id,
                    NotePatch {
                        version,
                        title: Some(note.title.clone()),
                        body_md: Some(note.body.clone()),
                        tags: Some(note.tags.clone()),
                        ..NotePatch::default()
                    },
                )?;
                self.remember(owner, note, id, updated.version)?;
            }
            ImportStatus::Unchanged => {
                if let Some((id, version)) = plan.adopt {
                    self.remember(owner, note, id, version)?;
                }
            }
            _ => {}
        }
        Ok(plan.status)
    }

    fn remember(&self, owner: Id, note: &VaultNote, id: Id, version: i64) -> Result<()> {
        let ts = now();
        self.store.write(|repo| {
            repo.import_map_put(
                owner,
                SOURCE_VAULT,
                &note.key,
                "note",
                id,
                Some(&note.hash),
                Some(version),
                ts,
            )
        })?;
        Ok(())
    }
}

fn plain(status: ImportStatus, id: Id) -> Plan {
    Plan {
        status,
        id: Some(id),
        version: None,
        adopt: None,
    }
}

fn skipped_report(vault: &blossom_ingest::ParsedVault, dry_run: bool) -> ImportReport {
    ImportReport {
        dry_run,
        total: vault.notes.len(),
        attachments_skipped: vault.skipped.attachments,
        hidden_skipped: vault.skipped.hidden,
        unreadable_skipped: vault.skipped.unreadable,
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
