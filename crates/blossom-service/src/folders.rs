use std::collections::BTreeMap;

use blossom_domain::{Actor, FolderPath, Id, NotePath, NoteSummary, Right, Scope, now};
use blossom_store::NoteFilter;
use serde::Serialize;

use crate::{
    Error, MAX_LIMIT, Result, Service, neu::EntryKind, require, require_right,
    rights::ensure_unlocked,
};

#[derive(Debug, Clone, PartialEq, Serialize, utoipa::ToSchema)]
pub struct FolderEntry {
    pub path: FolderPath,
    /// Notizen direkt in diesem Ordner.
    pub notes: u32,
    /// Notizen in diesem Ordner und allen Unterordnern.
    pub notes_total: u32,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct FolderListing {
    pub path: FolderPath,
    pub folders: Vec<FolderEntry>,
    pub notes: Vec<NoteSummary>,
}

/// Ergebnis von Ordner-Verschieben/-Löschen.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct FolderOpResult {
    pub path: FolderPath,
    /// Betroffene Notizen.
    pub notes: u32,
}

impl Service {
    /// Alle lebenden Notizen im Ordner und allen Unterordnern.
    fn notes_under(&self, actor: &Actor, path: &FolderPath) -> Result<Vec<NoteSummary>> {
        let mut all = Vec::new();
        loop {
            let filter = NoteFilter {
                folder: Some(path.clone()),
                recursive: true,
                limit: MAX_LIMIT,
                offset: all.len() as u32,
                ..NoteFilter::default()
            };
            let page = self
                .store
                .read(|repo| repo.list_notes(actor.owner_id, &filter))?;
            let done = page.len() < MAX_LIMIT as usize;
            all.extend(page);
            if done {
                return Ok(all);
            }
        }
    }

    /// Explizit angelegte Ordner im Teilbaum (inkl. `path` selbst).
    fn explicit_under(&self, actor: &Actor, path: &FolderPath) -> Result<Vec<String>> {
        let prefix = path.prefix();
        Ok(self
            .store
            .read(|repo| repo.folder_paths(actor.owner_id))?
            .into_iter()
            .filter(|f| f == path.as_str() || f.starts_with(&prefix))
            .collect())
    }

    /// Benennt einen Ordner um oder verschiebt ihn (neuer voller Pfad). Existiert das
    /// Ziel schon, werden die Inhalte zusammengeführt; Namenskollisionen bekommen
    /// `Name (2).md`. Pro Notiz entsteht eine Revision.
    pub fn move_folder(&self, actor: &Actor, from: &str, to: &str) -> Result<FolderOpResult> {
        require(actor, Scope::NotesWrite)?;
        let (from, to) = (FolderPath::parse(from)?, FolderPath::parse(to)?);
        if from.is_root() || to.is_root() {
            return Err(blossom_domain::ValidationError::new("path", "must not be empty").into());
        }
        if from == to {
            return Ok(FolderOpResult { path: to, notes: 0 });
        }
        if to.as_str().starts_with(&from.prefix()) {
            return Err(blossom_domain::ValidationError::new(
                "to",
                "must not be inside the source",
            )
            .into());
        }
        let notes = self.notes_under(actor, &from)?;
        let explicit = self.explicit_under(actor, &from)?;
        if notes.is_empty() && explicit.is_empty() {
            return Err(Error::NotFound);
        }
        self.ensure_notes_visible(actor, notes.iter().map(|n| n.id))?;
        self.ensure_notes_unlocked(actor, notes.iter().map(|n| n.id))?;
        let from_prefix = from.prefix();
        for n in &notes {
            let rest = &n.path.as_str()[from_prefix.len()..];
            let target = NotePath::parse(&format!("{}{rest}", to.prefix()))?;
            self.relocate_note(actor, n.id, target)?;
        }
        self.store.write(|repo| {
            let ts = now();
            for f in &explicit {
                let rest = &f[from.as_str().len()..];
                let moved = FolderPath::parse(&format!("{to}{rest}"))?;
                repo.delete_folder(actor.owner_id, &FolderPath::parse(f)?)?;
                repo.insert_folder(actor.owner_id, Id::new(), &moved, ts)?;
            }
            repo.insert_audit(
                actor.owner_id,
                actor.client_id,
                "folder.move",
                &format!("folder:{from}->{to}"),
                ts,
            )?;
            Ok::<(), Error>(())
        })?;
        Ok(FolderOpResult {
            path: to,
            notes: notes.len() as u32,
        })
    }

    /// Löscht einen Ordner samt Inhalt: Notizen wandern in den Papierkorb
    /// (wiederherstellbar), leere Unterordner werden entfernt.
    pub fn delete_folder_tree(&self, actor: &Actor, path: &str) -> Result<FolderOpResult> {
        require(actor, Scope::NotesWrite)?;
        require_right(actor, Right::Delete)?;
        let path = FolderPath::parse(path)?;
        if path.is_root() {
            return Err(blossom_domain::ValidationError::new("path", "must not be empty").into());
        }
        let notes = self.notes_under(actor, &path)?;
        let explicit = self.explicit_under(actor, &path)?;
        if notes.is_empty() && explicit.is_empty() {
            return Err(Error::NotFound);
        }
        self.ensure_notes_visible(actor, notes.iter().map(|n| n.id))?;
        self.ensure_notes_unlocked(actor, notes.iter().map(|n| n.id))?;
        for n in &notes {
            self.delete_note(actor, n.id, None)?;
        }
        self.store.write(|repo| {
            for f in &explicit {
                repo.delete_folder(actor.owner_id, &FolderPath::parse(f)?)?;
            }
            repo.insert_audit(
                actor.owner_id,
                actor.client_id,
                "folder.delete_tree",
                &format!("folder:{path}"),
                now(),
            )?;
            Ok::<(), Error>(())
        })?;
        Ok(FolderOpResult {
            path,
            notes: notes.len() as u32,
        })
    }

    /// Verschiebt mehrere Notizen in einen Ordner (Dateiname bleibt).
    pub fn move_notes(
        &self,
        actor: &Actor,
        ids: &[Id],
        folder: &str,
    ) -> Result<Vec<blossom_domain::Note>> {
        require(actor, Scope::NotesWrite)?;
        let folder = FolderPath::parse(folder)?;
        let mut out = Vec::with_capacity(ids.len());
        // Alle oder keiner: erst prüfen, dann verschieben.
        for id in ids {
            self.get_note(actor, *id)?;
        }
        self.ensure_notes_visible(actor, ids.iter().copied())?;
        self.ensure_notes_unlocked(actor, ids.iter().copied())?;
        for id in ids {
            let note = self.get_note(actor, *id)?;
            let target = folder.join(note.path.file_name())?;
            out.push(self.relocate_note(actor, *id, target)?);
        }
        Ok(out)
    }

    /// Ordnerbaum als flache, sortierte Liste: aus den Pfaden lebender Notizen plus
    /// explizit angelegten (leeren) Ordnern. Die Wurzel ist nicht enthalten.
    pub fn folder_tree(&self, actor: &Actor) -> Result<Vec<FolderEntry>> {
        require(actor, Scope::NotesRead)?;
        let hidden = self.hidden(actor)?;
        let (mut note_paths, mut folder_paths) = self.store.read(|repo| {
            Ok::<_, Error>((
                repo.live_note_paths(actor.owner_id)?,
                repo.folder_paths(actor.owner_id)?,
            ))
        })?;
        if let Some(h) = &hidden {
            // Ein eingeschränkter Agent sieht nur Ordner, in denen sichtbare Notizen liegen.
            let hidden_paths: Vec<String> = self.store.read(|repo| {
                let mut out = Vec::new();
                for (kind, id) in h.entries() {
                    if kind == "note"
                        && let Some(n) = repo.get_note(actor.owner_id, id)?
                    {
                        out.push(n.path.to_string());
                    }
                }
                Ok::<_, Error>(out)
            })?;
            for p in hidden_paths {
                if let Some(i) = note_paths.iter().position(|x| *x == p) {
                    note_paths.swap_remove(i);
                }
            }
            folder_paths.clear();
        }

        let mut tree: BTreeMap<String, (u32, u32)> = BTreeMap::new();
        let mut add_ancestors = |folder: &str, direct: bool| {
            let mut first = true;
            let mut current = Some(folder);
            while let Some(f) = current.filter(|f| !f.is_empty()) {
                let entry = tree.entry(f.to_owned()).or_default();
                if direct {
                    if first {
                        entry.0 += 1;
                    }
                    entry.1 += 1;
                }
                first = false;
                current = f.rsplit_once('/').map(|(p, _)| p);
            }
        };
        for path in &note_paths {
            if let Some((folder, _)) = path.rsplit_once('/') {
                add_ancestors(folder, true);
            }
        }
        for folder in &folder_paths {
            add_ancestors(folder, false);
        }
        tree.into_iter()
            .map(|(path, (notes, notes_total))| {
                Ok(FolderEntry {
                    path: FolderPath::parse(&path)?,
                    notes,
                    notes_total,
                })
            })
            .collect()
    }

    /// Inhalt eines Ordners: direkte Unterordner und Notizen (Spec §9 `list_folder`).
    pub fn list_folder(&self, actor: &Actor, path: &str) -> Result<FolderListing> {
        require_right(actor, Right::Read)?;
        let path = FolderPath::parse(path)?;
        let folders = self
            .folder_tree(actor)?
            .into_iter()
            .filter(|f| f.path.parent().as_ref() == Some(&path))
            .collect();
        let filter = NoteFilter {
            folder: Some(path.clone()),
            recursive: false,
            limit: MAX_LIMIT,
            ..NoteFilter::default()
        };
        let mut notes = self
            .store
            .read(|repo| repo.list_notes(actor.owner_id, &filter))?;
        if let Some(h) = self.hidden(actor)? {
            notes.retain(|n| !h.entry("note", n.id));
        }
        Ok(FolderListing {
            path,
            folders,
            notes,
        })
    }

    /// Legt einen (leeren) Ordner an. Existiert er schon, passiert nichts.
    pub fn create_folder(&self, actor: &Actor, path: &str) -> Result<FolderPath> {
        require(actor, Scope::NotesWrite)?;
        let path = FolderPath::parse(path)?;
        if path.is_root() {
            return Err(blossom_domain::ValidationError::new("path", "must not be empty").into());
        }
        self.store.write(|repo| {
            let ts = now();
            if repo.insert_folder(actor.owner_id, Id::new(), &path, ts)? {
                repo.insert_audit(
                    actor.owner_id,
                    actor.client_id,
                    "folder.create",
                    &format!("folder:{path}"),
                    ts,
                )?;
            }
            Ok(path)
        })
    }

    /// Entfernt einen leeren Ordner. Ordner mit Notizen sind ein Konflikt.
    pub fn delete_folder(&self, actor: &Actor, path: &str) -> Result<()> {
        require(actor, Scope::NotesWrite)?;
        require_right(actor, Right::Delete)?;
        let path = FolderPath::parse(path)?;
        let filter = NoteFilter {
            folder: Some(path.clone()),
            recursive: true,
            limit: 1,
            ..NoteFilter::default()
        };
        self.store.write(|repo| {
            if !repo.list_notes(actor.owner_id, &filter)?.is_empty() {
                return Err(Error::conflict("folder is not empty", None));
            }
            if !repo.delete_folder(actor.owner_id, &path)? {
                return Err(Error::NotFound);
            }
            repo.insert_audit(
                actor.owner_id,
                actor.client_id,
                "folder.delete",
                &format!("folder:{path}"),
                now(),
            )?;
            Ok(())
        })
    }
}

impl Service {
    /// 404, wenn unter den Notizen eine in einem für den Agenten unsichtbaren Feld liegt.
    fn ensure_notes_visible(&self, actor: &Actor, ids: impl Iterator<Item = Id>) -> Result<()> {
        let hidden = self.hidden(actor)?;
        for id in ids {
            crate::visibility::ensure_visible(&hidden, "note", id)?;
        }
        Ok(())
    }

    /// 423, wenn ein Agent unter den Notizen eine gesperrte anfasst; nennt alle gesperrten.
    fn ensure_notes_unlocked(&self, actor: &Actor, ids: impl Iterator<Item = Id>) -> Result<()> {
        let entries: Vec<(EntryKind, Id)> = ids.map(|id| (EntryKind::Note, id)).collect();
        self.store
            .read(|repo| ensure_unlocked(repo, actor, &entries))
    }
}
