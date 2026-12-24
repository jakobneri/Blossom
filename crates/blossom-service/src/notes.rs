use blossom_domain::{
    Actor, FolderPath, Id, NewNote, NodeKind, Note, NotePatch, NotePath, NoteSummary, Right, Scope,
    Timestamp, normalize_tags, now, slugify, validate_body, validate_title,
};
use blossom_store::{EntityKind, NoteFilter, Repo};
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result, Service,
    audit::record,
    clamp_limit,
    error::check_version,
    graph::{add_note_links, index_note, relink_incoming, set_mentions},
    neu::EntryKind as EntryRef,
    require, require_right,
    rights::ensure_unlocked,
};

/// Wie oft bei einem abgeleiteten Pfad ein Suffix `(n)` probiert wird.
const MAX_SUFFIX: u32 = 1000;

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct NoteQuery {
    pub folder: Option<String>,
    #[serde(default)]
    pub recursive: bool,
    pub tag: Option<String>,
    #[serde(default)]
    pub include_deleted: bool,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

/// Ein gespeicherter Stand. `snapshot` ist das Objekt nach der jeweiligen Änderung.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Revision<T> {
    pub version: i64,
    pub client_id: Option<Id>,
    /// Wer die Fassung gespeichert hat; ohne Namen, wenn du es selbst warst.
    pub author: Option<crate::entries::Author>,
    pub ts: Timestamp,
    pub snapshot: T,
}

impl Service {
    pub fn create_note(&self, actor: &Actor, input: NewNote) -> Result<Note> {
        require(actor, Scope::NotesWrite)?;
        let title = validate_title(&input.title)?;
        validate_body(&input.body_md)?;
        let tags = normalize_tags(&input.tags)?;
        // Ein voller Pfad ist verbindlich; ein abgeleiteter (Inbox, Ordner + Titel) weicht aus.
        let explicit = input
            .path
            .as_deref()
            .is_some_and(|p| !p.trim().is_empty() && !p.trim().ends_with('/'));
        let wanted = NotePath::resolve(input.path.as_deref(), &title)?;
        let ts = now();

        self.notify(self.store.write(|repo| {
            if let Some(id) = input.id
                && let Some(existing) = repo.get_note(actor.owner_id, id)?
            {
                // Erneutes Senden derselben Notiz (Android-Outbox): idempotent.
                return Ok(existing);
            }
            let path = free_path(repo, actor.owner_id, wanted, explicit, None)?;
            let note = Note {
                id: input.id.unwrap_or_default(),
                path,
                title,
                body_md: input.body_md,
                tags,
                source: actor.source,
                created_by: actor.client_id,
                created_at: ts,
                updated_at: ts,
                deleted_at: None,
                version: 1,
            };
            repo.insert_note(actor.owner_id, &note)
                .map_err(|e| id_clash(e, "a note with this id already exists"))?;
            record(
                repo,
                actor,
                EntityKind::Note,
                note.id,
                1,
                &note,
                "create",
                ts,
            )?;
            index_note(repo, actor.owner_id, &note)?;
            relink_incoming(repo, actor.owner_id, &note)?;
            set_mentions(repo, actor, NodeKind::Note, note.id, &input.entities, ts)?;
            add_note_links(repo, actor, note.id, &input.links, ts)?;
            Ok(note)
        }))
    }

    /// Liefert auch gelöschte Notizen (mit `deleted_at`), damit Undo möglich ist.
    pub fn get_note(&self, actor: &Actor, id: Id) -> Result<Note> {
        require(actor, Scope::NotesRead)?;
        crate::visibility::ensure_visible(&self.hidden(actor)?, "note", id)?;
        self.store
            .read(|repo| repo.get_note(actor.owner_id, id))?
            .ok_or(Error::NotFound)
    }

    pub fn get_note_by_path(&self, actor: &Actor, path: &str) -> Result<Note> {
        require(actor, Scope::NotesRead)?;
        let path = NotePath::parse(path)?;
        let note = self
            .store
            .read(|repo| repo.note_by_path(actor.owner_id, &path))?
            .ok_or(Error::NotFound)?;
        crate::visibility::ensure_visible(&self.hidden(actor)?, "note", note.id)?;
        Ok(note)
    }

    pub fn list_notes(&self, actor: &Actor, q: &NoteQuery) -> Result<Vec<NoteSummary>> {
        require(actor, Scope::NotesRead)?;
        let filter = NoteFilter {
            folder: q.folder.as_deref().map(FolderPath::parse).transpose()?,
            recursive: q.recursive,
            tag: match &q.tag {
                Some(t) => normalize_tags(std::slice::from_ref(t))?.into_iter().next(),
                None => None,
            },
            include_deleted: q.include_deleted,
            limit: clamp_limit(q.limit),
            offset: q.offset.unwrap_or(0),
        };
        let mut notes = self
            .store
            .read(|repo| repo.list_notes(actor.owner_id, &filter))?;
        if let Some(h) = self.hidden(actor)? {
            notes.retain(|n| !h.entry("note", n.id));
        }
        Ok(notes)
    }

    pub fn update_note(&self, actor: &Actor, id: Id, patch: NotePatch) -> Result<Note> {
        require(actor, Scope::NotesWrite)?;
        let title = patch.title.as_deref().map(validate_title).transpose()?;
        if let Some(body) = &patch.body_md {
            validate_body(body)?;
        }
        let tags = patch.tags.as_deref().map(normalize_tags).transpose()?;
        let path = patch.path.as_deref().map(NotePath::parse).transpose()?;

        self.mutate_note(actor, id, patch.version, "update", |repo, note| {
            if note.deleted_at.is_some() {
                return Err(Error::conflict(
                    "note is deleted; restore it first",
                    Some(note.version),
                ));
            }
            if let Some(path) = path {
                note.path = free_path(repo, actor.owner_id, path, true, Some(note.id))?;
            }
            if let Some(title) = title {
                note.title = title;
            }
            if let Some(body) = patch.body_md {
                note.body_md = body;
            }
            if let Some(tags) = tags {
                note.tags = tags;
            }
            if let Some(entities) = &patch.entities {
                set_mentions(repo, actor, NodeKind::Note, note.id, entities, now())?;
            }
            if let Some(links) = &patch.links {
                add_note_links(repo, actor, note.id, links, now())?;
            }
            Ok(())
        })
    }

    pub fn move_note(
        &self,
        actor: &Actor,
        id: Id,
        path: &str,
        version: Option<i64>,
    ) -> Result<Note> {
        self.update_note(
            actor,
            id,
            NotePatch {
                version,
                path: Some(path.to_owned()),
                ..NotePatch::default()
            },
        )
    }

    /// Titel ändern und den Dateinamen im Pfad mitziehen (`Idee.md` → `Neuer Titel.md`).
    /// Bei Namenskollision wird `Name (2).md` verwendet.
    pub fn rename_note(
        &self,
        actor: &Actor,
        id: Id,
        title: &str,
        version: Option<i64>,
    ) -> Result<Note> {
        require(actor, Scope::NotesWrite)?;
        let title = validate_title(title)?;
        self.mutate_note(actor, id, version, "rename", |repo, note| {
            if note.deleted_at.is_some() {
                return Err(Error::conflict(
                    "note is deleted; restore it first",
                    Some(note.version),
                ));
            }
            let wanted = note
                .path
                .folder()
                .join(&format!("{}.md", slugify(&title)))?;
            if wanted != note.path {
                note.path = free_path(repo, actor.owner_id, wanted, false, Some(note.id))?;
            }
            note.title = title;
            Ok(())
        })
    }

    /// Verschiebt eine Notiz an einen neuen vollen Pfad. Bei Namenskollision wird
    /// `Name (2).md` verwendet (kein Fehler), damit Massenaktionen nicht abbrechen.
    pub(crate) fn relocate_note(&self, actor: &Actor, id: Id, to: NotePath) -> Result<Note> {
        self.mutate_note(actor, id, None, "move", |repo, note| {
            if note.deleted_at.is_some() || note.path == to {
                return Ok(());
            }
            note.path = free_path(repo, actor.owner_id, to, false, Some(note.id))?;
            Ok(())
        })
    }

    /// Soft-Delete. Zweites Löschen ist ein No-op.
    pub fn delete_note(&self, actor: &Actor, id: Id, version: Option<i64>) -> Result<Note> {
        require(actor, Scope::NotesWrite)?;
        require_right(actor, Right::Delete)?;
        let current = self.get_note(actor, id)?;
        if current.deleted_at.is_some() {
            return Ok(current);
        }
        self.mutate_note(actor, id, version, "delete", |_, note| {
            note.deleted_at = Some(now());
            Ok(())
        })
    }

    pub fn note_revisions(&self, actor: &Actor, id: Id) -> Result<Vec<Revision<Note>>> {
        require(actor, Scope::NotesRead)?;
        crate::visibility::ensure_visible(&self.hidden(actor)?, "note", id)?;
        self.store.read(|repo| {
            if repo.get_note(actor.owner_id, id)?.is_none() {
                return Err(Error::NotFound);
            }
            let viewer = crate::neu::reader(repo, actor)?;
            repo.list_revisions(actor.owner_id, EntityKind::Note, id)?
                .into_iter()
                .map(|r| {
                    let author = match r.client_id {
                        Some(c) => repo
                            .client_author(c, viewer)?
                            .map(|(kind, name)| crate::entries::Author { kind, name }),
                        None => None,
                    };
                    Ok(Revision {
                        version: r.version,
                        client_id: r.client_id,
                        author,
                        ts: r.ts,
                        snapshot: serde_json::from_str(&r.snapshot).map_err(Error::internal)?,
                    })
                })
                .collect()
        })
    }

    /// Stellt Pfad, Titel, Inhalt, Tags und Lösch-Status eines früheren Stands wieder her.
    /// Das ist selbst eine Änderung mit neuer Version (Undo ist nachvollziehbar).
    pub fn restore_note(
        &self,
        actor: &Actor,
        id: Id,
        to_version: i64,
        version: Option<i64>,
    ) -> Result<Note> {
        require(actor, Scope::NotesWrite)?;
        self.mutate_note(actor, id, version, "restore", |repo, note| {
            let rev = repo
                .get_revision(actor.owner_id, EntityKind::Note, id, to_version)?
                .ok_or(Error::NotFound)?;
            let old: Note = serde_json::from_str(&rev.snapshot).map_err(Error::internal)?;
            if old.deleted_at.is_none() {
                note.path = free_path(repo, actor.owner_id, old.path, true, Some(note.id))?;
            } else {
                note.path = old.path;
            }
            note.title = old.title;
            note.body_md = old.body_md;
            note.tags = old.tags;
            note.deleted_at = old.deleted_at;
            Ok(())
        })
    }

    /// Lädt, prüft Version, ändert, erhöht Version, schreibt Revision + Audit.
    pub(crate) fn mutate_note(
        &self,
        actor: &Actor,
        id: Id,
        expected: Option<i64>,
        action: &str,
        change: impl FnOnce(&Repo<'_>, &mut Note) -> Result<()>,
    ) -> Result<Note> {
        let hidden = self.hidden(actor)?;
        self.notify(self.store.write(|repo| {
            crate::visibility::ensure_visible(&hidden, "note", id)?;
            let mut note = repo.get_note(actor.owner_id, id)?.ok_or(Error::NotFound)?;
            ensure_unlocked(repo, actor, &[(EntryRef::Note, id)])?;
            check_version(expected, note.version)?;
            let before = note.clone();
            change(repo, &mut note)?;
            if note == before {
                return Ok(note);
            }
            let ts = now();
            note.version += 1;
            note.updated_at = ts;
            repo.update_note(actor.owner_id, &note)?;
            index_note(repo, actor.owner_id, &note)?;
            if note.path != before.path
                || note.title != before.title
                || note.deleted_at != before.deleted_at
            {
                relink_incoming(repo, actor.owner_id, &note)?;
            }
            record(
                repo,
                actor,
                EntityKind::Note,
                id,
                note.version,
                &note,
                action,
                ts,
            )?;
            Ok(note)
        }))
    }
}

/// Liefert einen freien Pfad. Ist `strict` gesetzt, ist ein belegter Pfad ein Konflikt,
/// sonst wird `Name (2).md`, `Name (3).md`, … probiert.
fn free_path(
    repo: &Repo<'_>,
    owner: Id,
    wanted: NotePath,
    strict: bool,
    except: Option<Id>,
) -> Result<NotePath> {
    if !repo.note_path_taken(owner, &wanted, except)? {
        return Ok(wanted);
    }
    if strict {
        return Err(Error::conflict(
            format!("path {wanted} is already taken"),
            None,
        ));
    }
    for n in 2..=MAX_SUFFIX {
        let candidate = wanted.with_suffix(n);
        if !repo.note_path_taken(owner, &candidate, except)? {
            return Ok(candidate);
        }
    }
    Err(Error::conflict(format!("no free name for {wanted}"), None))
}

/// Primärschlüssel-Kollision mit einer fremden ID ist ein Konflikt, kein Serverfehler.
fn id_clash(e: blossom_store::StoreError, msg: &str) -> Error {
    if e.is_constraint() {
        Error::conflict(msg, None)
    } else {
        e.into()
    }
}
