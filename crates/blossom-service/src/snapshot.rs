//! Import aus einem Blossom-Backup (ADR 0022): eine SQLite-Datei (`VACUUM INTO`-Snapshot,
//! wie sie restic sichert). Sie wird als temporäre Kopie geöffnet, bei Bedarf auf das
//! aktuelle Schema gebracht und gelesen; die Kopie verschwindet danach wieder.

use std::{collections::HashMap, path::PathBuf};

use blossom_domain::{EntityRef, Id, NodeKind};
use blossom_ingest::{ImportSource, SourceError, SourceKnowledge, SourceNote};
use blossom_store::{KnowledgeFilter, NoteFilter, Store, StoreError};

use crate::{Error, Result};

/// Quellart in `import_map`. Alle Snapshots einer Instanz teilen sich die IDs, spätere
/// Snapshots aktualisieren also, was frühere importiert haben.
pub const SOURCE_BACKUP: &str = "backup";
const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";
const PAGE: u32 = 1000;

/// Fertig eingelesene Einträge, unabhängig von der Datei.
struct SnapshotSource {
    notes: Vec<SourceNote>,
    knowledge: Vec<SourceKnowledge>,
}

impl ImportSource for SnapshotSource {
    fn kind(&self) -> String {
        SOURCE_BACKUP.to_owned()
    }

    fn notes(&self) -> std::result::Result<Vec<SourceNote>, SourceError> {
        Ok(self.notes.clone())
    }

    fn load_body(&self, note: &SourceNote) -> std::result::Result<String, SourceError> {
        note.body
            .clone()
            .ok_or_else(|| SourceError("note has no body".into()))
    }

    fn knowledge(&self) -> std::result::Result<Vec<SourceKnowledge>, SourceError> {
        Ok(self.knowledge.clone())
    }
}

/// Löscht die temporäre Kopie samt WAL-Dateien.
struct TempDb(PathBuf);

impl Drop for TempDb {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let mut p = self.0.clone().into_os_string();
            p.push(suffix);
            let _ = std::fs::remove_file(p);
        }
    }
}

fn invalid(msg: impl Into<String>) -> Error {
    Error::Validation(blossom_domain::ValidationError::new("file", msg.into()))
}

/// Liest einen Snapshot (rohe SQLite-Datei) als Importquelle. Blockiert.
pub fn open_snapshot(bytes: &[u8]) -> Result<Box<dyn ImportSource>> {
    if bytes.len() < 100 || &bytes[..16] != SQLITE_MAGIC {
        return Err(invalid(
            "not a Blossom database snapshot (SQLite file expected)",
        ));
    }
    let mut rnd = [0u8; 8];
    getrandom::fill(&mut rnd).map_err(Error::internal)?;
    let name = format!(
        "blossom-import-{}-{}.db",
        std::process::id(),
        rnd.iter().map(|b| format!("{b:02x}")).collect::<String>()
    );
    let guard = TempDb(std::env::temp_dir().join(name));
    std::fs::write(&guard.0, bytes).map_err(Error::internal)?;

    let store = Store::open(&guard.0).map_err(|e| match e {
        StoreError::SchemaTooNew { .. } => invalid("the snapshot is from a newer Blossom version"),
        StoreError::Sqlite(_) | StoreError::Migration { .. } => {
            invalid("not a readable Blossom database snapshot")
        }
        other => Error::from(other),
    })?;
    let source = read_snapshot(&store)?;
    drop(store);
    drop(guard);
    Ok(Box::new(source))
}

fn read_snapshot(store: &Store) -> Result<SnapshotSource> {
    store.read(|repo| {
        let owners = repo.owners_by_content()?;
        let Some(&(owner, n)) = owners.first() else {
            return Err(invalid("the snapshot contains no user"));
        };
        if n == 0 {
            return Ok(SnapshotSource {
                notes: Vec::new(),
                knowledge: Vec::new(),
            });
        }

        // Erwähnte Entitäten je Notiz und Wissen.
        let mut entity_names: HashMap<Id, EntityRef> = HashMap::new();
        let mut mentions: HashMap<Id, Vec<EntityRef>> = HashMap::new();
        for e in repo.all_edges(owner)? {
            if e.relation != blossom_domain::REL_MENTIONS
                || e.dst_kind != NodeKind::Entity
                || !matches!(e.src_kind, NodeKind::Note | NodeKind::Knowledge)
            {
                continue;
            }
            if !entity_names.contains_key(&e.dst_id)
                && let Some(ent) = repo.get_entity(owner, e.dst_id)?
            {
                entity_names.insert(
                    e.dst_id,
                    EntityRef {
                        name: ent.name,
                        entity_type: Some(ent.entity_type),
                    },
                );
            }
            if let Some(r) = entity_names.get(&e.dst_id) {
                mentions.entry(e.src_id).or_default().push(r.clone());
            }
        }

        let mut notes = Vec::new();
        let mut offset = 0;
        loop {
            let page = repo.list_notes(
                owner,
                &NoteFilter {
                    limit: PAGE,
                    offset,
                    ..NoteFilter::default()
                },
            )?;
            let count = page.len();
            for s in page {
                let Some(note) = repo.get_note(owner, s.id)? else {
                    continue;
                };
                notes.push(SourceNote {
                    key: note.id.to_string(),
                    path: note.path.as_str().to_owned(),
                    title: note.title,
                    tags: note.tags,
                    hash: format!("v{}:{}", note.version, note.updated_at),
                    body: Some(note.body_md),
                    entities: mentions.remove(&note.id).unwrap_or_default(),
                    preferred_id: Some(note.id),
                });
            }
            if count < PAGE as usize {
                break;
            }
            offset += PAGE;
        }

        let mut knowledge = Vec::new();
        let mut offset = 0;
        loop {
            let page = repo.list_knowledge(
                owner,
                &KnowledgeFilter {
                    limit: PAGE,
                    offset,
                    ..KnowledgeFilter::default()
                },
            )?;
            let count = page.len();
            for k in page {
                knowledge.push(SourceKnowledge {
                    key: k.id.to_string(),
                    hash: format!("v{}:{}", k.version, k.updated_at),
                    content: k.content,
                    kind: k.kind,
                    scope: k.scope,
                    confidence: k.confidence,
                    source_ref: k.source_ref,
                    valid_from: k.valid_from,
                    valid_to: k.valid_to,
                    entities: mentions.remove(&k.id).unwrap_or_default(),
                    preferred_id: Some(k.id),
                });
            }
            if count < PAGE as usize {
                break;
            }
            offset += PAGE;
        }
        Ok(SnapshotSource { notes, knowledge })
    })
}
