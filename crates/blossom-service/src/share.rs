//! Teilen zwischen Workspaces (Business B4, ADR 0021, Spec §5).
//!
//! Zwischen Workspaces gibt es keine automatische Verbindung. Ein Nutzer kann einen Eintrag
//! bewusst aus einem Workspace in einen anderen kopieren oder verschieben, zum Beispiel einen
//! privaten Entwurf ins Team. Die Kopie trägt ihre Herkunft (`share_link`) und ist danach
//! unabhängig. Nur Nutzer teilen, nie ein Agent.

use blossom_domain::{Actor, Id, NewKnowledge, NewNote, Scope, now};
use serde::{Deserialize, Serialize};

use crate::{Error, Result, Service, server_config::is_user};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ShareKind {
    Note,
    Knowledge,
}

impl ShareKind {
    fn as_str(self) -> &'static str {
        match self {
            ShareKind::Note => "note",
            ShareKind::Knowledge => "knowledge",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ShareMode {
    /// Das Original bleibt.
    Copy,
    /// Das Original wandert in den Papierkorb des Quell-Workspaces.
    Move,
}

impl ShareMode {
    fn as_str(self) -> &'static str {
        match self {
            ShareMode::Copy => "copy",
            ShareMode::Move => "move",
        }
    }
}

/// Ergebnis: der neue Eintrag im Ziel-Workspace.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Shared {
    #[schema(value_type = String)]
    pub id: Id,
    #[schema(value_type = String)]
    pub workspace_id: Id,
    pub mode: ShareMode,
}

impl Service {
    /// Teilt einen Eintrag von `from` nach `to` (ID oder Slug, der persönliche geht auch).
    /// `actor` ist der Nutzer selbst, nicht schon in einen Workspace gewechselt.
    pub fn share_entry(
        &self,
        actor: &Actor,
        from: &str,
        to: &str,
        kind: ShareKind,
        id: Id,
        mode: ShareMode,
    ) -> Result<Shared> {
        if !is_user(actor) {
            return Err(Error::UserOnly);
        }
        let src = self.scoped_actor(actor, Some(from))?;
        let dst = self.scoped_actor(actor, Some(to))?;
        if src.owner_id == dst.owner_id {
            return Err(Error::conflict(
                "source and target are the same workspace",
                None,
            ));
        }
        // Lesen im Quell-, Schreiben im Ziel-Workspace; Verschieben löscht im Quell-Workspace.
        let read = match kind {
            ShareKind::Note => Scope::NotesRead,
            ShareKind::Knowledge => Scope::KnowledgeRead,
        };
        let write = match kind {
            ShareKind::Note => Scope::NotesWrite,
            ShareKind::Knowledge => Scope::KnowledgeWrite,
        };
        if !src.has(read) || !dst.has(write) || (mode == ShareMode::Move && !src.has(write)) {
            return Err(Error::Forbidden(write));
        }
        let new_id = match kind {
            ShareKind::Note => {
                let n = self.get_note(&src, id)?;
                if n.deleted_at.is_some() {
                    return Err(Error::NotFound);
                }
                // Importierte Inhalte bleiben als Import gekennzeichnet (Prompt-Injection-Schutz).
                let mut dst_note = dst.clone();
                if n.source == blossom_domain::Source::Import {
                    dst_note.source = blossom_domain::Source::Import;
                }
                self.create_note(
                    &dst_note,
                    NewNote {
                        path: Some(n.path.folder())
                            .filter(|f| !f.is_root())
                            .map(|f| format!("{}/", f.as_str())),
                        title: n.title,
                        body_md: n.body_md,
                        tags: n.tags,
                        ..NewNote::default()
                    },
                )?
                .id
            }
            ShareKind::Knowledge => {
                let k = self.get_knowledge(&src, id)?.knowledge;
                if k.deleted_at.is_some() {
                    return Err(Error::NotFound);
                }
                self.add_knowledge(
                    &dst,
                    NewKnowledge {
                        content: k.content,
                        kind: k.kind,
                        scope: k.scope,
                        confidence: k.confidence,
                        source_ref: k.source_ref,
                        valid_from: k.valid_from,
                        valid_to: k.valid_to,
                        allow_duplicate: true,
                        ..NewKnowledge::default()
                    },
                )?
                .knowledge
                .id
            }
        };
        let ts = now();
        self.store.write(|repo| {
            repo.insert_share_link(
                src.owner_id,
                kind.as_str(),
                id,
                dst.owner_id,
                new_id,
                mode.as_str(),
                actor.owner_id,
                ts,
            )?;
            repo.insert_audit(
                dst.owner_id,
                actor.client_id,
                "entry.share",
                &format!("{}:{new_id}:from:{}:{id}", kind.as_str(), src.owner_id),
                ts,
            )?;
            Ok::<_, Error>(())
        })?;
        if mode == ShareMode::Move {
            match kind {
                ShareKind::Note => self.delete_note(&src, id, None).map(|_| ())?,
                ShareKind::Knowledge => self.forget_knowledge(&src, id, None).map(|_| ())?,
            }
        }
        Ok(Shared {
            id: new_id,
            workspace_id: dst.owner_id,
            mode,
        })
    }
}
