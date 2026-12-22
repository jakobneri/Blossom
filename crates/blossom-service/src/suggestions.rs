//! Vorschläge für Tags, Ordner und Links einer Notiz aus ihren ähnlichsten Notizen
//! (ADR 0005). Grundlage sind die beim Schreiben berechneten `similar`-Kanten; zur
//! Abfragezeit wird kein Modell gebraucht. Ohne Embeddings gibt es keine Vorschläge.

use std::collections::{HashMap, HashSet};

use blossom_domain::{Actor, Id, NodeKind, REL_LINKS_TO, REL_SIMILAR, Scope};
use serde::Serialize;

use crate::{Error, Result, Service, require};

const MAX_EDGES: u32 = 500;
const MAX_TAGS: usize = 5;
const MAX_LINKS: usize = 5;

#[derive(Debug, Clone, Default, Serialize, utoipa::ToSchema)]
pub struct NoteSuggestions {
    /// Anzahl ähnlicher Notizen, aus denen die Vorschläge stammen.
    pub based_on: usize,
    pub tags: Vec<TagSuggestion>,
    pub folder: Option<FolderSuggestion>,
    pub links: Vec<LinkSuggestion>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct TagSuggestion {
    pub tag: String,
    /// Summe der Ähnlichkeiten der Notizen mit diesem Tag.
    pub score: f64,
    pub notes: usize,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct FolderSuggestion {
    /// Ordner ohne Schrägstrich am Ende, `""` = oberste Ebene.
    pub path: String,
    pub score: f64,
    pub notes: usize,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct LinkSuggestion {
    pub id: Id,
    pub title: String,
    pub path: String,
    pub similarity: f64,
}

fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

impl Service {
    pub fn note_suggestions(&self, actor: &Actor, id: Id) -> Result<NoteSuggestions> {
        require(actor, Scope::NotesRead)?;
        let hidden = self.hidden(actor)?;
        crate::visibility::ensure_visible(&hidden, "note", id)?;
        self.store.read(|repo| {
            let note = repo
                .get_note(actor.owner_id, id)?
                .filter(|n| n.deleted_at.is_none())
                .ok_or(Error::NotFound)?;
            let edges = repo.edges_of(actor.owner_id, NodeKind::Note, id, MAX_EDGES)?;
            let linked: HashSet<Id> = edges
                .iter()
                .filter(|e| e.relation == REL_LINKS_TO && e.src_id == id)
                .map(|e| e.dst_id)
                .collect();
            // `similar` in beide Richtungen, jeweils die höhere Ähnlichkeit.
            let mut similar: HashMap<Id, f64> = HashMap::new();
            for e in edges.iter().filter(|e| e.relation == REL_SIMILAR) {
                let (kind, other) = if e.src_id == id {
                    (e.dst_kind, e.dst_id)
                } else {
                    (e.src_kind, e.src_id)
                };
                if kind == NodeKind::Note && other != id {
                    let w = similar.entry(other).or_insert(e.weight);
                    *w = w.max(e.weight);
                }
            }
            let mut neighbors = Vec::with_capacity(similar.len());
            for (other, w) in similar {
                if let Some(n) = repo
                    .get_note(actor.owner_id, other)?
                    .filter(|n| n.deleted_at.is_none())
                {
                    neighbors.push((n, w));
                }
            }
            neighbors.sort_by(|a, b| b.1.total_cmp(&a.1));

            let mut tags: HashMap<&str, (f64, usize)> = HashMap::new();
            let mut folders: HashMap<String, (f64, usize)> = HashMap::new();
            for (n, w) in &neighbors {
                for t in &n.tags {
                    if !note.tags.contains(t) {
                        let e = tags.entry(t.as_str()).or_default();
                        e.0 += w;
                        e.1 += 1;
                    }
                }
                let e = folders
                    .entry(n.path.folder().as_str().to_owned())
                    .or_default();
                e.0 += w;
                e.1 += 1;
            }
            let mut tags: Vec<TagSuggestion> = tags
                .into_iter()
                .map(|(tag, (score, notes))| TagSuggestion {
                    tag: tag.to_owned(),
                    score: round(score),
                    notes,
                })
                .collect();
            tags.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.tag.cmp(&b.tag)));
            tags.truncate(MAX_TAGS);

            // Ordner nur, wenn mindestens die Hälfte der Nachbarn dort liegt.
            let current = note.path.folder().as_str().to_owned();
            let folder = folders
                .into_iter()
                .max_by(|a, b| a.1.0.total_cmp(&b.1.0).then(b.0.cmp(&a.0)))
                .filter(|(path, (_, notes))| *path != current && notes * 2 >= neighbors.len())
                .map(|(path, (score, notes))| FolderSuggestion {
                    path,
                    score: round(score),
                    notes,
                });

            let links = neighbors
                .iter()
                .filter(|(n, _)| !linked.contains(&n.id))
                .filter(|(n, _)| !hidden.as_ref().is_some_and(|h| h.entry("note", n.id)))
                .take(MAX_LINKS)
                .map(|(n, w)| LinkSuggestion {
                    id: n.id,
                    title: n.title.clone(),
                    path: n.path.as_str().to_owned(),
                    similarity: round(*w),
                })
                .collect();
            Ok(NoteSuggestions {
                based_on: neighbors.len(),
                tags,
                folder,
                links,
            })
        })
    }
}
