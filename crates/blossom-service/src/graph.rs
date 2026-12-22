//! Suche, Entitäten und Kanten (Spec §8, §9).
//!
//! Der Suchindex (Chunks + FTS5) wird in derselben Transaktion wie die Notiz bzw. das
//! Wissen aktualisiert. Embeddings und hybride Suche kommen in M3 dazu.

use std::collections::HashMap;

use blossom_domain::{
    Actor, Duplicate, Edge, EdgeOrigin, Entity, EntityRef, Id, Knowledge, KnowledgeDetail,
    KnowledgeRef, MAX_ENTITIES, NodeKind, Note, NotePath, REL_LINKS_TO, REL_MENTIONS, REL_PART_OF,
    REL_SIMILAR, RelatedKnowledge, Scope, Source, Timestamp, ValidationError,
    normalize_entity_name, normalize_entity_type, normalize_tags, now, validate_entity_name,
    validate_relation,
};
use blossom_embed::{Kind, quantize, similarity_from_l2};
use blossom_store::{ChunkHit, Repo, VecHit};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{Error, Result, Service, require};

/// Zielgröße eines Chunks in Bytes. Absätze werden zusammengefasst, bis sie erreicht ist.
const CHUNK_TARGET: usize = 1200;
const DEFAULT_SEARCH_LIMIT: u32 = 10;
const MAX_SEARCH_LIMIT: u32 = 50;
/// So viele Chunks holt die Suche, bevor sie pro Objekt zusammenfasst und filtert.
const CHUNK_FETCH: u32 = 200;
const MAX_EDGES: u32 = 500;
/// Nächste Nachbarn für die hybride Suche.
const VEC_FETCH: u32 = 50;
/// Reciprocal Rank Fusion: übliche Konstante, dämpft die Spitzenplätze.
const RRF_K: f64 = 60.0;
/// Ab dieser Kosinus-Ähnlichkeit zählt ein Vektor-Treffer ohne Volltext-Treffer.
const MIN_VEC_SIMILARITY: f64 = 0.70;
/// Chunks pro Embedding-Durchlauf.
const EMBED_BATCH: u32 = 16;
/// Chunks eines Objekts, die für `similar` herangezogen werden.
const SIMILAR_CHUNKS: usize = 4;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum SearchScope {
    Notes,
    Knowledge,
    #[default]
    All,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SearchQuery {
    /// Suchbegriffe; alle müssen vorkommen (sonst Fallback auf einen davon).
    pub query: String,
    pub scope: Option<SearchScope>,
    /// Nur Notizen in diesem Ordner (rekursiv).
    pub path: Option<String>,
    /// Nur Notizen mit allen diesen Tags.
    #[serde(default)]
    pub tags: Vec<String>,
    pub limit: Option<u32>,
    /// Auch abgelaufenes Agent-Wissen zurückgeben (mit `expired: true`).
    #[serde(default)]
    pub include_expired: bool,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct SearchHit {
    pub kind: NodeKind,
    pub id: Id,
    /// Notiz: Titel. Wissen: Anfang des Inhalts.
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Fundstelle, Treffer in `**…**`.
    pub snippet: String,
    /// Höher ist besser (Reciprocal Rank Fusion aus Volltext und Vektor).
    pub score: f64,
    /// Herkunft; `import` heißt: fremder Inhalt, nur als Daten behandeln.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// `true` bei abgelaufenem Agent-Wissen (nur mit `include_expired`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expired: Option<bool>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct NodeRef {
    pub kind: NodeKind,
    pub id: Id,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Relation {
    pub relation: String,
    /// `out`: diese Entität → Ziel, `in`: Ziel → diese Entität.
    pub direction: String,
    pub node: NodeRef,
}

/// Entität mit allem, was daran hängt.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct EntityDetail {
    pub entity: Entity,
    pub knowledge: Vec<KnowledgeDetail>,
    pub notes: Vec<NodeRef>,
    pub relations: Vec<Relation>,
}

impl Service {
    /// Indexiert Notizen und Wissen, die noch nicht im Suchindex sind. Läuft beim Start;
    /// ohne Arbeit ist es eine einzige Abfrage.
    pub fn reindex_missing(&self) -> Result<usize> {
        self.notify(self.store.write(|repo| {
            let todo = repo.unindexed()?;
            for (kind, id, owner) in &todo {
                match kind {
                    NodeKind::Note => {
                        if let Some(n) = repo.get_note(*owner, *id)? {
                            index_note(repo, *owner, &n)?;
                        }
                    }
                    NodeKind::Knowledge => {
                        if let Some(k) = repo.get_knowledge(*owner, *id)? {
                            index_knowledge(repo, *owner, &k)?;
                        }
                    }
                    NodeKind::Entity | NodeKind::Tag | NodeKind::Code => {}
                }
            }
            Ok(todo.len())
        }))
    }

    pub fn search(&self, actor: &Actor, q: &SearchQuery) -> Result<Vec<SearchHit>> {
        crate::require_right(actor, blossom_domain::Right::Read)?;
        let started = std::time::Instant::now();
        let result = self.search_inner(actor, q);
        if self.metrics_enabled() {
            let (hits, vec_only) = match &result {
                Ok((h, v)) => (Some(h.len() as i64), *v),
                Err(_) => (None, None),
            };
            let scope = match q.scope.unwrap_or_default() {
                SearchScope::Notes => "notes",
                SearchScope::Knowledge => "knowledge",
                SearchScope::All => "all",
            };
            let row = crate::metrics::MetricRow {
                hits,
                size: Some(q.query.chars().count() as i64),
                // -1: ohne Vektoren gesucht (kein Modell oder Fehler).
                extra: Some(vec_only.map_or(-1, |v| v as i64)),
                text: self.store_queries().then(|| q.query.clone()),
                ..crate::metrics::MetricRow::new("search", scope, 0, result.is_ok())
            }
            .by(Some((actor.owner_id, actor.client_id)));
            self.record_since(row, started);
        }
        result.map(|(h, _)| h)
    }

    /// Suche plus Anzahl der Treffer, die nur über Vektoren gefunden wurden
    /// (`None`: ohne Vektoren gesucht).
    pub(crate) fn search_inner(
        &self,
        actor: &Actor,
        q: &SearchQuery,
    ) -> Result<(Vec<SearchHit>, Option<usize>)> {
        let hidden = self.hidden(actor)?;
        self.search_unfiltered(actor, q).map(|(mut h, v)| {
            // Unsichtbare Felder gibt es für eingeschränkte Agenten nicht (auch für `recall`).
            if let Some(hid) = &hidden {
                h.retain(|x| !hid.node(x.kind, x.id));
            }
            (h, v)
        })
    }

    fn search_unfiltered(
        &self,
        actor: &Actor,
        q: &SearchQuery,
    ) -> Result<(Vec<SearchHit>, Option<usize>)> {
        let scope = q.scope.unwrap_or_default();
        let notes_ok = scope != SearchScope::Knowledge && actor.has(Scope::NotesRead);
        // Ordner- und Tag-Filter gelten nur für Notizen.
        let knowledge_ok = scope != SearchScope::Notes
            && actor.has(Scope::KnowledgeRead)
            && q.path.is_none()
            && q.tags.is_empty();
        if !notes_ok && !knowledge_ok {
            return Err(Error::Forbidden(match scope {
                SearchScope::Knowledge => Scope::KnowledgeRead,
                _ => Scope::NotesRead,
            }));
        }
        let kind = match (notes_ok, knowledge_ok) {
            (true, false) => Some(NodeKind::Note),
            (false, true) => Some(NodeKind::Knowledge),
            _ => None,
        };
        let folder = q
            .path
            .as_deref()
            .map(blossom_domain::FolderPath::parse)
            .transpose()?
            .map(|f| f.prefix());
        let tags = normalize_tags(&q.tags)?;
        let limit = q
            .limit
            .unwrap_or(DEFAULT_SEARCH_LIMIT)
            .clamp(1, MAX_SEARCH_LIMIT) as usize;
        let (all, any) = fts_queries(&q.query)?;

        // Anfrage-Vektor außerhalb der DB-Sperre berechnen; ohne Modell nur Volltext.
        let qvec = self.embed.as_ref().and_then(|m| {
            m.embed(&[q.query.as_str()], Kind::Query)
                .map_err(|e| tracing::debug!(error = %e, "search without vectors"))
                .ok()
                .and_then(|mut v| v.pop())
                .map(|v| quantize(&v))
        });

        let ts = now();
        let valid_at = (!q.include_expired).then_some(ts);

        self.store.read(|repo| {
            let mut chunks =
                repo.search_chunks(actor.owner_id, &all, kind, valid_at, CHUNK_FETCH)?;
            if chunks.is_empty()
                && let Some(any) = &any
            {
                chunks = repo.search_chunks(actor.owner_id, any, kind, valid_at, CHUNK_FETCH)?;
            }
            let vec_hits = match &qvec {
                Some(v) => repo
                    .nearest_chunks_at(actor.owner_id, v, VEC_FETCH, valid_at)?
                    .into_iter()
                    .filter(|h| kind.is_none_or(|k| k == h.kind))
                    .collect(),
                None => Vec::new(),
            };
            let candidates = fuse(chunks, vec_hits);
            let mut hits: Vec<SearchHit> = Vec::new();
            let mut vec_only = 0usize;
            for c in candidates {
                if hits.len() >= limit {
                    break;
                }
                let score = c.score;
                let before = hits.len();
                match c.kind {
                    NodeKind::Note => {
                        let Some(n) = repo.get_note(actor.owner_id, c.id)? else {
                            continue;
                        };
                        if n.deleted_at.is_some()
                            || folder
                                .as_deref()
                                .is_some_and(|f| !n.path.as_str().starts_with(f))
                            || !tags.iter().all(|t| n.tags.contains(t))
                        {
                            continue;
                        }
                        hits.push(SearchHit {
                            kind: NodeKind::Note,
                            id: n.id,
                            title: n.title,
                            path: Some(n.path.as_str().to_owned()),
                            snippet: snippet_or_head(c.snippet, &n.body_md),
                            score,
                            source: Some(n.source),
                            expired: None,
                        });
                    }
                    NodeKind::Knowledge => {
                        let Some(k) = repo.get_knowledge(actor.owner_id, c.id)? else {
                            continue;
                        };
                        if k.deleted_at.is_some() || (!q.include_expired && !k.is_valid_at(ts)) {
                            continue;
                        }
                        hits.push(SearchHit {
                            kind: NodeKind::Knowledge,
                            id: k.id,
                            title: preview(&k.content, 80),
                            path: None,
                            snippet: snippet_or_head(c.snippet, &k.content),
                            score,
                            source: None,
                            expired: (q.include_expired && k.is_expired_at(ts)).then_some(true),
                        });
                    }
                    NodeKind::Entity | NodeKind::Tag | NodeKind::Code => {}
                }
                if c.vector_only && hits.len() > before {
                    vec_only += 1;
                }
            }
            Ok((hits, qvec.as_ref().map(|_| vec_only)))
        })
    }

    /// `similar`-Kanten eines Objekts, ähnlichste zuerst.
    pub fn similar_of(&self, actor: &Actor, kind: NodeKind, id: Id) -> Result<Vec<Edge>> {
        require(actor, read_scope(kind))?;
        let hidden = self.hidden(actor)?;
        if hidden.as_ref().is_some_and(|h| h.node(kind, id)) {
            return Err(Error::NotFound);
        }
        let mut edges: Vec<Edge> = self
            .store
            .read(|repo| repo.edges_of(actor.owner_id, kind, id, MAX_EDGES))?
            .into_iter()
            .filter(|e| e.relation == REL_SIMILAR && e.src_id == id)
            .filter(|e| {
                !hidden
                    .as_ref()
                    .is_some_and(|h| h.node(e.dst_kind, e.dst_id))
            })
            .collect();
        edges.sort_by(|a, b| b.weight.total_cmp(&a.weight));
        Ok(edges)
    }

    /// Entität per ID oder Name (inkl. Aliase) mit Wissen, Notizen und Relationen.
    pub fn get_entity(&self, actor: &Actor, name_or_id: &str) -> Result<EntityDetail> {
        crate::require_right(actor, blossom_domain::Right::Read)?;
        if !actor.has(Scope::NotesRead) && !actor.has(Scope::KnowledgeRead) {
            return Err(Error::Forbidden(Scope::KnowledgeRead));
        }
        let hidden = self.hidden(actor)?;
        self.store.read(|repo| {
            let entity = match name_or_id.trim().parse::<Id>() {
                Ok(id) => repo.get_entity(actor.owner_id, id)?,
                Err(_) => entity_by_name(repo, actor, name_or_id)?,
            }
            .ok_or(Error::NotFound)?;
            if hidden.as_ref().is_some_and(|h| h.topic(entity.id)) {
                return Err(Error::NotFound);
            }
            let mut detail = EntityDetail {
                entity,
                knowledge: Vec::new(),
                notes: Vec::new(),
                relations: Vec::new(),
            };
            let id = detail.entity.id;
            for e in repo.edges_of(actor.owner_id, NodeKind::Entity, id, MAX_EDGES)? {
                let (other_kind, other_id, direction) =
                    if e.src_kind == NodeKind::Entity && e.src_id == id {
                        (e.dst_kind, e.dst_id, "out")
                    } else {
                        (e.src_kind, e.src_id, "in")
                    };
                if hidden
                    .as_ref()
                    .is_some_and(|h| h.node(other_kind, other_id))
                {
                    continue;
                }
                let Some(node) = node_ref(repo, actor, other_kind, other_id)? else {
                    continue;
                };
                match (e.relation.as_str(), other_kind, direction) {
                    (REL_MENTIONS, NodeKind::Knowledge, "in") => {
                        if let Some(k) = repo.get_knowledge(actor.owner_id, other_id)? {
                            detail
                                .knowledge
                                .push(knowledge_detail(repo, actor.owner_id, k)?);
                        }
                    }
                    (REL_MENTIONS, NodeKind::Note, "in") => detail.notes.push(node),
                    _ => detail.relations.push(Relation {
                        relation: e.relation,
                        direction: direction.into(),
                        node,
                    }),
                }
            }
            Ok(detail)
        })
    }

    /// Setzt eine Kante. `src`/`dst`: ID, Notizpfad (`….md`) oder Entitätsname
    /// (unbekannte Entitäten werden angelegt).
    pub fn link(&self, actor: &Actor, src: &str, dst: &str, relation: &str) -> Result<Edge> {
        let relation = validate_relation(relation)?;
        let hidden = self.hidden(actor)?;
        self.store.write(|repo| {
            let ts = now();
            let (src_kind, src_id) = resolve_node(repo, actor, src, ts)?;
            let (dst_kind, dst_id) = resolve_node(repo, actor, dst, ts)?;
            if hidden
                .as_ref()
                .is_some_and(|h| h.node(src_kind, src_id) || h.node(dst_kind, dst_id))
            {
                return Err(Error::NotFound);
            }
            require(actor, write_scope(src_kind))?;
            require(actor, read_scope(dst_kind))?;
            // Verknüpfungen eines gesperrten Eintrags sind Teil seines Inhalts.
            let entries: Vec<(crate::neu::EntryKind, Id)> =
                [(src_kind, src_id), (dst_kind, dst_id)]
                    .into_iter()
                    .filter_map(|(k, id)| match k {
                        NodeKind::Note => Some((crate::neu::EntryKind::Note, id)),
                        NodeKind::Knowledge => Some((crate::neu::EntryKind::Knowledge, id)),
                        _ => None,
                    })
                    .collect();
            crate::rights::ensure_unlocked(repo, actor, &entries)?;
            if src_kind == dst_kind && src_id == dst_id {
                return Err(ValidationError::new("dst", "must differ from src").into());
            }
            if relation == REL_PART_OF {
                // Oberthema (ADR 0017): nur Entität → Entität, ein Elternteil, keine Zyklen.
                if src_kind != NodeKind::Entity || dst_kind != NodeKind::Entity {
                    return Err(
                        ValidationError::new("relation", "part_of only links entities").into(),
                    );
                }
                let parents: HashMap<Id, Id> = repo
                    .all_edges(actor.owner_id)?
                    .into_iter()
                    .filter(|e| e.relation == REL_PART_OF)
                    .map(|e| (e.src_id, e.dst_id))
                    .collect();
                let mut cur = dst_id;
                for _ in 0..=parents.len() {
                    if cur == src_id {
                        return Err(
                            ValidationError::new("dst", "part_of must not form a cycle").into()
                        );
                    }
                    match parents.get(&cur) {
                        Some(&p) => cur = p,
                        None => break,
                    }
                }
                repo.delete_edges_from(actor.owner_id, src_kind, src_id, REL_PART_OF)?;
            }
            let edge = Edge {
                id: Id::new(),
                src_kind,
                src_id,
                dst_kind,
                dst_id,
                relation,
                weight: 1.0,
                origin: origin(actor),
                created_at: ts,
            };
            if repo.insert_edge(actor.owner_id, &edge)? {
                audit_edge(repo, actor, &edge, ts)?;
            }
            Ok(edge)
        })
    }
}

/// Kandidat nach der Fusion: Objekt, beste Fundstelle, RRF-Score.
#[derive(Debug)]
struct Candidate {
    kind: NodeKind,
    id: Id,
    snippet: String,
    score: f64,
    /// Nur über Vektoren gefunden, nicht im Volltext.
    vector_only: bool,
}

/// Reciprocal Rank Fusion über Objekte (nicht Chunks): Rang eines Objekts in einer Liste
/// ist der seines besten Chunks. Volltext liefert die Fundstelle; reine Vektor-Treffer
/// zeigen den Anfang des Chunks.
fn fuse(fts: Vec<ChunkHit>, vec: Vec<VecHit>) -> Vec<Candidate> {
    let mut by_id: HashMap<Id, Candidate> = HashMap::new();
    let mut order: Vec<Id> = Vec::new();
    let mut rank = 0usize;
    for c in fts {
        if by_id.contains_key(&c.id) {
            continue;
        }
        rank += 1;
        order.push(c.id);
        by_id.insert(
            c.id,
            Candidate {
                kind: c.kind,
                id: c.id,
                snippet: c.snippet,
                score: 1.0 / (RRF_K + rank as f64),
                vector_only: false,
            },
        );
    }
    let mut seen: HashMap<Id, ()> = HashMap::new();
    let mut rank = 0usize;
    for h in vec {
        if seen.insert(h.id, ()).is_some() {
            continue;
        }
        rank += 1;
        let add = 1.0 / (RRF_K + rank as f64);
        match by_id.get_mut(&h.id) {
            Some(c) => c.score += add,
            None if similarity_from_l2(h.distance) >= MIN_VEC_SIMILARITY => {
                order.push(h.id);
                by_id.insert(
                    h.id,
                    Candidate {
                        kind: h.kind,
                        id: h.id,
                        snippet: String::new(),
                        score: add,
                        vector_only: true,
                    },
                );
            }
            None => {}
        }
    }
    let mut out: Vec<Candidate> = order
        .into_iter()
        .filter_map(|id| by_id.remove(&id))
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out
}

/// Kandidaten für den Dubletten-Schutz (Volltext und Vektoren).
const DUPLICATE_FETCH: u32 = 8;
const RELATED_LIMIT: usize = 3;
const RELATED_CANDIDATE_EMBED_CAP: usize = 32;
const RELATED_FTS_FETCH: u32 = 50;

const STOPWORDS: &[&str] = &[
    "aber", "als", "auch", "auf", "aus", "bei", "bis", "das", "dem", "den", "der", "des", "die",
    "dort", "durch", "ein", "eine", "einem", "einen", "einer", "für", "gegen", "hat", "haben",
    "hier", "ins", "ist", "jetzt", "kann", "mehr", "mit", "muss", "nach", "nicht", "noch", "nur",
    "oder", "ohne", "sehr", "seit", "sind", "soll", "über", "und", "unter", "vom", "von", "vor",
    "war", "waren", "was", "wer", "werden", "wie", "wird", "zum", "zur", "and", "are", "but",
    "for", "from", "has", "have", "not", "now", "that", "the", "this", "was", "were", "with",
];

pub(crate) fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn l2_distance_i8(a: &[i8], b: &[i8]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| {
            let d = f64::from(i16::from(*x) - i16::from(*y));
            d * d
        })
        .sum::<f64>()
        .sqrt()
}

fn related_fts_query(content: &str, entity_names: &[String]) -> Option<String> {
    let mut entity_tokens: std::collections::HashSet<String> = std::collections::HashSet::new();
    for name in entity_names {
        for tok in name
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| !t.is_empty())
        {
            entity_tokens.insert(tok.to_lowercase());
        }
    }
    let raw: Vec<String> = content
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect();
    let meaningful: Vec<String> = raw
        .iter()
        .filter(|t| t.chars().count() >= 3 && !STOPWORDS.contains(&t.to_lowercase().as_str()))
        .cloned()
        .collect();
    let non_entity: Vec<String> = meaningful
        .iter()
        .filter(|t| !entity_tokens.contains(&t.to_lowercase()))
        .cloned()
        .collect();
    let chosen = if !non_entity.is_empty() {
        non_entity
    } else if !meaningful.is_empty() {
        meaningful
    } else {
        raw
    };
    let terms: Vec<String> = chosen
        .into_iter()
        .take(16)
        .map(|t| format!("\"{t}\""))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" OR "))
}

pub(crate) fn knowledge_detail(
    repo: &Repo<'_>,
    owner: Id,
    knowledge: Knowledge,
) -> Result<KnowledgeDetail> {
    let [supersedes, superseded_by] = repo.knowledge_supersedes_links(owner, knowledge.id)?;
    Ok(KnowledgeDetail {
        knowledge,
        supersedes: supersedes.map(|(id, text)| KnowledgeRef {
            id,
            preview: preview(&text, 80),
        }),
        superseded_by: superseded_by.map(|(id, text)| KnowledgeRef {
            id,
            preview: preview(&text, 80),
        }),
    })
}

/// Vergleichsform für den Dubletten-Schutz: Kleinbuchstaben, nur Wörter.
fn normalized(text: &str) -> String {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

impl Service {
    /// Fast gleicher vorhandener Eintrag im Agent-Wissen (ADR 0005): zuerst gleicher
    /// Text (ohne Modell), dann mit Modell der ähnlichste Eintrag ab
    /// `duplicate_threshold`. Ohne Modell entfällt der zweite Teil still.
    pub(crate) fn find_duplicate_knowledge(
        &self,
        actor: &Actor,
        content: &str,
    ) -> Result<Option<(Knowledge, Duplicate)>> {
        let started = std::time::Instant::now();
        let norm = normalized(content);
        if norm.is_empty() {
            return Ok(None);
        }
        let fts = fts_queries(content).ok().map(|(all, _)| all);
        // Vektor außerhalb der DB-Sperre berechnen.
        let qvec = self.embed.as_ref().and_then(|m| {
            m.embed(&[content], Kind::Passage)
                .map_err(|e| tracing::debug!(error = %e, "duplicate check without vectors"))
                .ok()
                .and_then(|mut v| v.pop())
                .map(|v| quantize(&v))
        });
        let threshold = self.similar().duplicate_threshold;
        let ts = now();
        let found = self.store.read(|repo| {
            let live = |id: Id| -> Result<Option<Knowledge>> {
                Ok(repo
                    .get_knowledge(actor.owner_id, id)?
                    .filter(|k| k.is_valid_at(ts)))
            };
            if let Some(fts) = &fts {
                for c in repo.search_chunks(
                    actor.owner_id,
                    fts,
                    Some(NodeKind::Knowledge),
                    Some(ts),
                    DUPLICATE_FETCH,
                )? {
                    if let Some(k) = live(c.id)?
                        && normalized(&k.content) == norm
                    {
                        return Ok(Some((k, 1.0, "text")));
                    }
                }
            }
            if let Some(v) = &qvec {
                for h in repo.nearest_chunks_at(actor.owner_id, v, DUPLICATE_FETCH, Some(ts))? {
                    let sim = similarity_from_l2(h.distance);
                    if sim < threshold {
                        break;
                    }
                    if h.kind == NodeKind::Knowledge
                        && let Some(k) = live(h.id)?
                    {
                        return Ok(Some((k, sim, "embedding")));
                    }
                }
            }
            Ok::<_, Error>(None)
        })?;
        self.record_since(
            crate::metrics::MetricRow {
                hits: Some(i64::from(found.is_some())),
                extra: Some(i64::from(qvec.is_some())),
                ..crate::metrics::MetricRow::new(
                    "dedupe",
                    found.as_ref().map_or("none", |f| f.2),
                    0,
                    true,
                )
                .by(Some((actor.owner_id, actor.client_id)))
            },
            started,
        );
        Ok(found.map(|(k, similarity, reason)| {
            (
                k,
                Duplicate {
                    similarity: round3(similarity),
                    reason: reason.into(),
                    hint: "Ein fast gleicher Eintrag existiert schon; es wurde nichts neu \
                           angelegt. Bei Bedarf mit update_knowledge ergänzen oder mit \
                           allow_duplicate trotzdem anlegen."
                        .into(),
                },
            )
        }))
    }

    /// Sucht gültige Wissenseinträge, die mindestens eine übergebene Entität teilen und
    /// thematisch nahe am neuen Fakt liegen (ADR 0013).
    pub(crate) fn find_related_knowledge(
        &self,
        actor: &Actor,
        new_id: Id,
        supersedes: Option<Id>,
        content: &str,
        entities: &[(Id, String)],
        ts: Timestamp,
    ) -> Result<Vec<RelatedKnowledge>> {
        let started = std::time::Instant::now();
        if entities.is_empty() {
            return Ok(Vec::new());
        }
        let entity_ids: Vec<Id> = entities.iter().map(|(id, _)| *id).collect();
        let entity_names: Vec<String> = entities.iter().map(|(_, n)| n.clone()).collect();
        let mut exclude = vec![new_id];
        if let Some(old_id) = supersedes {
            exclude.push(old_id);
        }

        let (cands, existing_vecs) = self.store.read(|repo| {
            let cands =
                repo.valid_knowledge_by_entities(actor.owner_id, &entity_ids, &exclude, ts)?;
            let vecs = if self.embed.is_some() && !cands.is_empty() {
                cands
                    .iter()
                    .map(|(k, _)| repo.vectors_of(NodeKind::Knowledge, k.id))
                    .collect::<blossom_store::Result<Vec<_>>>()?
            } else {
                Vec::new()
            };
            Ok::<_, Error>((cands, vecs))
        })?;

        if cands.is_empty() {
            self.record_since(
                crate::metrics::MetricRow {
                    hits: Some(0),
                    extra: Some(i64::from(self.embed.is_some())),
                    ..crate::metrics::MetricRow::new("related", "related", 0, true)
                        .by(Some((actor.owner_id, actor.client_id)))
                },
                started,
            );
            return Ok(Vec::new());
        }

        let qvec = self.embed.as_ref().and_then(|m| {
            m.embed(&[content], Kind::Passage)
                .map_err(|e| tracing::debug!(error = %e, "related check without vectors"))
                .ok()
                .and_then(|mut v| v.pop())
                .map(|v| quantize(&v))
        });

        let (out, used_embed) = if let (Some(model), Some(qvec)) = (&self.embed, &qvec) {
            let mut all_vecs = existing_vecs;
            let mut missing_texts: Vec<(usize, String)> = Vec::new();
            for (idx, (k, _)) in cands.iter().enumerate().take(RELATED_CANDIDATE_EMBED_CAP) {
                if all_vecs[idx].is_empty() {
                    for chunk in chunk_text(&k.content) {
                        missing_texts.push((idx, chunk));
                    }
                }
            }
            if !missing_texts.is_empty() {
                let refs: Vec<&str> = missing_texts.iter().map(|(_, t)| t.as_str()).collect();
                if let Ok(vecs) = model.embed(&refs, Kind::Passage) {
                    for ((idx, _), v) in missing_texts.into_iter().zip(vecs) {
                        all_vecs[idx].push(quantize(&v));
                    }
                }
            }

            let lo = self.similar().related_threshold;
            let hi = self.similar().duplicate_threshold;
            let mut scored: Vec<(f64, Knowledge, Vec<String>)> = cands
                .into_iter()
                .zip(all_vecs)
                .filter_map(|((k, shared), vecs)| {
                    let sim = vecs
                        .iter()
                        .map(|cv| similarity_from_l2(l2_distance_i8(qvec, cv)))
                        .fold(f64::NEG_INFINITY, f64::max);
                    (sim >= lo && sim < hi).then_some((sim, k, shared))
                })
                .collect();
            scored.sort_by(|a, b| {
                b.0.total_cmp(&a.0)
                    .then_with(|| b.1.updated_at.cmp(&a.1.updated_at))
                    .then_with(|| b.1.id.cmp(&a.1.id))
            });
            scored.truncate(RELATED_LIMIT);
            let out = scored
                .into_iter()
                .map(|(sim, k, shared_entities)| RelatedKnowledge {
                    id: k.id,
                    content: k.content,
                    similarity: Some(round3(sim)),
                    shared_entities,
                })
                .collect();
            (out, true)
        } else {
            let mut by_id: HashMap<Id, (Knowledge, Vec<String>)> = cands
                .into_iter()
                .map(|(k, shared)| (k.id, (k, shared)))
                .collect();
            let mut out = Vec::new();
            if let Some(fts) = related_fts_query(content, &entity_names) {
                let hits = self.store.read(|repo| {
                    repo.search_chunks(
                        actor.owner_id,
                        &fts,
                        Some(NodeKind::Knowledge),
                        Some(ts),
                        RELATED_FTS_FETCH,
                    )
                })?;
                for h in hits {
                    if let Some((k, shared_entities)) = by_id.remove(&h.id) {
                        out.push(RelatedKnowledge {
                            id: k.id,
                            content: k.content,
                            similarity: None,
                            shared_entities,
                        });
                        if out.len() >= RELATED_LIMIT {
                            break;
                        }
                    }
                }
            }
            (out, false)
        };

        self.record_since(
            crate::metrics::MetricRow {
                hits: Some(out.len() as i64),
                extra: Some(i64::from(used_embed)),
                ..crate::metrics::MetricRow::new("related", "related", 0, true)
                    .by(Some((actor.owner_id, actor.client_id)))
            },
            started,
        );
        Ok(out)
    }
}

impl Service {
    /// Berechnet Vektoren für Chunks ohne Vektor (ein Durchlauf, höchstens
    /// [`EMBED_BATCH`] Chunks) und aktualisiert danach die `similar`-Kanten der
    /// betroffenen Objekte. Rückgabe: Anzahl neuer Vektoren; 0 = nichts mehr zu tun.
    /// Läuft im Embedding-Worker, nicht im Request.
    pub fn embed_pending(&self) -> Result<usize> {
        let Some(model) = &self.embed else {
            return Ok(0);
        };
        let pending = self.store.read(|repo| repo.pending_chunks(EMBED_BATCH))?;
        if pending.is_empty() {
            return Ok(0);
        }
        let texts: Vec<&str> = pending.iter().map(|c| c.text.as_str()).collect();
        // Rechnen ohne DB-Sperre: Requests laufen weiter.
        let started = std::time::Instant::now();
        let vectors = model.embed(&texts, Kind::Passage);
        // Zwischenpuffer der Inferenz zurückgeben, solange das Modell geladen bleibt.
        blossom_embed::release_memory();
        self.record_since(
            crate::metrics::MetricRow {
                hits: Some(texts.len() as i64),
                size: blossom_embed::rss_bytes().map(|b| b as i64),
                ..crate::metrics::MetricRow::new("embed_batch", "passage", 0, vectors.is_ok())
            },
            started,
        );
        let vectors = vectors.map_err(Error::internal)?;
        let rows: Vec<(i64, &[u8], Vec<i8>)> = pending
            .iter()
            .zip(&vectors)
            .map(|(c, v)| (c.chunk_id, c.content_hash.as_slice(), quantize(v)))
            .collect();
        let mut touched: Vec<(Id, NodeKind, Id)> =
            pending.iter().map(|c| (c.owner, c.kind, c.id)).collect();
        touched.sort_by_key(|t| t.2);
        touched.dedup_by_key(|t| t.2);
        let similar = self.similar();
        self.store.write(|repo| {
            repo.insert_vectors(&rows)?;
            for (owner, kind, id) in &touched {
                update_similar(repo, *owner, *kind, *id, similar, now())?;
            }
            Ok::<_, Error>(())
        })?;
        Ok(rows.len())
    }
}

/// Ersetzt die `similar`-Kanten eines Objekts: Top-k andere Objekte, deren Chunks einem
/// seiner (ersten) Chunks am ähnlichsten sind, ab der Schwelle.
fn update_similar(
    repo: &Repo<'_>,
    owner: Id,
    kind: NodeKind,
    id: Id,
    settings: crate::SimilarSettings,
    ts: Timestamp,
) -> Result<()> {
    repo.delete_edges_from(owner, kind, id, REL_SIMILAR)?;
    let vectors = repo.vectors_of(kind, id)?;
    if vectors.is_empty() {
        return Ok(());
    }
    let mut best: HashMap<Id, (NodeKind, f64)> = HashMap::new();
    for v in vectors.iter().take(SIMILAR_CHUNKS) {
        for h in repo.nearest_chunks(owner, v, (settings.k as u32 + 1) * 4)? {
            if h.id == id {
                continue;
            }
            let sim = similarity_from_l2(h.distance);
            let e = best.entry(h.id).or_insert((h.kind, sim));
            if sim > e.1 {
                e.1 = sim;
            }
        }
    }
    let mut ranked: Vec<(Id, NodeKind, f64)> = best
        .into_iter()
        .filter(|(_, (_, s))| *s >= settings.threshold)
        .map(|(i, (k, s))| (i, k, s))
        .collect();
    ranked.sort_by(|a, b| b.2.total_cmp(&a.2));
    for (other, other_kind, sim) in ranked.into_iter().take(settings.k) {
        repo.insert_edge(
            owner,
            &Edge {
                id: Id::new(),
                src_kind: kind,
                src_id: id,
                dst_kind: other_kind,
                dst_id: other,
                relation: REL_SIMILAR.into(),
                weight: (sim * 1000.0).round() / 1000.0,
                origin: EdgeOrigin::System,
                created_at: ts,
            },
        )?;
    }
    Ok(())
}

/// Baut die FTS5-Abfragen: alle Begriffe (UND) und als Fallback einer davon (ODER).
/// Jeder Begriff wird gequotet, der letzte als Präfix, damit Nutzereingaben keine
/// FTS5-Syntax einschleusen.
fn fts_queries(query: &str) -> Result<(String, Option<String>)> {
    let terms: Vec<String> = query
        // Wie der unicode61-Tokenizer: alles außer Buchstaben und Ziffern trennt.
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .take(16)
        .map(|t| format!("\"{t}\""))
        .collect();
    if terms.is_empty() {
        return Err(ValidationError::new("query", "must contain a word").into());
    }
    let last = terms.len() - 1;
    let terms: Vec<String> = terms
        .into_iter()
        .enumerate()
        .map(|(i, t)| if i == last { format!("{t}*") } else { t })
        .collect();
    let all = terms.join(" ");
    let any = (terms.len() > 1).then(|| terms.join(" OR "));
    Ok((all, any))
}

fn snippet_or_head(snippet: String, text: &str) -> String {
    if snippet.is_empty() {
        preview(text, 160)
    } else {
        snippet
    }
}

pub(crate) fn preview(s: &str, max_chars: usize) -> String {
    let line = s.trim().lines().next().unwrap_or_default();
    if line.chars().count() <= max_chars {
        line.to_owned()
    } else {
        let mut p: String = line.chars().take(max_chars).collect();
        p.push('…');
        p
    }
}

/// Teilt Text an Absätzen in Stücke von etwa [`CHUNK_TARGET`] Bytes. Überlange Absätze
/// werden an Zeichengrenzen geschnitten.
pub(crate) fn chunk_text(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for para in text.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
        if !cur.is_empty() && cur.len() + para.len() + 2 > CHUNK_TARGET {
            out.push(std::mem::take(&mut cur));
        }
        if para.len() > CHUNK_TARGET {
            let mut rest = para;
            while rest.len() > CHUNK_TARGET {
                let mut cut = CHUNK_TARGET;
                while !rest.is_char_boundary(cut) {
                    cut -= 1;
                }
                // lieber an einem Leerzeichen schneiden
                if let Some(sp) = rest[..cut].rfind(char::is_whitespace)
                    && sp > CHUNK_TARGET / 2
                {
                    cut = sp;
                }
                out.push(rest[..cut].trim().to_owned());
                rest = rest[cut..].trim_start();
            }
            cur = rest.to_owned();
            continue;
        }
        if !cur.is_empty() {
            cur.push_str("\n\n");
        }
        cur.push_str(para);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn hashed(chunks: Vec<String>) -> Vec<(String, [u8; 32])> {
    chunks
        .into_iter()
        .map(|c| {
            let h: [u8; 32] = Sha256::digest(c.as_bytes()).into();
            (c, h)
        })
        .collect()
}

/// Suchindex einer Notiz aktualisieren (gelöscht → raus aus dem Index).
pub(crate) fn index_note(repo: &Repo<'_>, owner: Id, note: &Note) -> Result<()> {
    if note.deleted_at.is_some() {
        repo.delete_edges_from(owner, NodeKind::Note, note.id, REL_SIMILAR)?;
    }
    let chunks = if note.deleted_at.is_some() {
        Vec::new()
    } else {
        // Titel und Pfad im ersten Chunk, damit sie mitgefunden werden.
        let head = format!("{}\n{}", note.title, note.path.as_str());
        let mut c = chunk_text(&note.body_md);
        match c.first_mut() {
            Some(first) => *first = format!("{head}\n\n{first}"),
            None => c.push(head),
        }
        c
    };
    repo.replace_chunks(owner, NodeKind::Note, note.id, &hashed(chunks))?;
    set_wikilinks(repo, owner, note)
}

/// `[[Ziel]]`, `[[Ziel|Text]]` und `[[Ziel#Abschnitt]]` im Text → Kanten `links_to`
/// (Herkunft `system`). Ziel ist ein Pfad (`Ordner/Notiz`, `.md` optional) oder ein
/// Dateiname bzw. Titel. Unbekannte Ziele werden ignoriert; explizite `links` bleiben.
fn set_wikilinks(repo: &Repo<'_>, owner: Id, note: &Note) -> Result<()> {
    repo.delete_edges_from_origin(
        owner,
        NodeKind::Note,
        note.id,
        REL_LINKS_TO,
        EdgeOrigin::System,
    )?;
    if note.deleted_at.is_some() {
        return Ok(());
    }
    let ts = now();
    let folder = note.path.folder();
    let md_links = markdown_link_targets(&note.body_md).into_iter().map(|t| {
        // Relativ zum Ordner der Notiz, sonst ab der Wurzel.
        let rel = format!("{}{t}", folder.prefix());
        match NotePath::parse(&rel) {
            Ok(p) if repo.note_by_path(owner, &p).ok().flatten().is_some() => rel,
            _ => t,
        }
    });
    let targets: Vec<String> = wikilink_targets(&note.body_md)
        .into_iter()
        .chain(md_links)
        .take(MAX_WIKILINKS)
        .collect();
    for target in targets {
        let id = if target.contains('/') || target.ends_with(".md") {
            let path = if target.ends_with(".md") {
                target.clone()
            } else {
                format!("{target}.md")
            };
            match NotePath::parse(&path) {
                Ok(p) => repo.note_by_path(owner, &p)?.map(|n| n.id),
                Err(_) => None,
            }
        } else {
            repo.note_id_by_link_name(owner, &target)?
        };
        let Some(dst) = id.filter(|d| *d != note.id) else {
            continue;
        };
        repo.insert_edge(
            owner,
            &Edge {
                id: Id::new(),
                src_kind: NodeKind::Note,
                src_id: note.id,
                dst_kind: NodeKind::Note,
                dst_id: dst,
                relation: REL_LINKS_TO.into(),
                weight: 1.0,
                origin: EdgeOrigin::System,
                created_at: ts,
            },
        )?;
    }
    Ok(())
}

const MAX_WIKILINKS: usize = 200;

/// Ziele lokaler Markdown-Links `[Text](Ordner/Notiz.md)`; URLs werden ignoriert.
pub(crate) fn markdown_link_targets(body: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("](") {
        rest = &rest[start + 2..];
        let Some(end) = rest.find(')') else { break };
        let raw = rest[..end].trim();
        rest = &rest[end + 1..];
        let target = raw
            .split('#')
            .next()
            .unwrap_or_default()
            .replace("%20", " ");
        let target = target.trim_start_matches("./");
        if target.ends_with(".md")
            && !target.contains("://")
            && !target.contains("..")
            && !out.iter().any(|t| t == target)
        {
            out.push(target.to_owned());
        }
    }
    out
}

/// Nach Anlegen oder Umbenennen: `[[Links]]` anderer Notizen, die bisher ins Leere zeigten,
/// neu auflösen. Grob vorgefiltert über `[[` + Dateiname bzw. Titel.
pub(crate) fn relink_incoming(repo: &Repo<'_>, owner: Id, note: &Note) -> Result<()> {
    let stem = note.path.file_name().trim_end_matches(".md");
    let mut needles = vec![
        format!("[[{stem}"),
        format!("[[{}", note.path.as_str().trim_end_matches(".md")),
    ];
    if note.title != stem {
        needles.push(format!("[[{}", note.title));
    }
    let mut done = std::collections::HashSet::new();
    for needle in needles {
        for other in repo.notes_containing(owner, &needle, 500)? {
            if other.id != note.id && done.insert(other.id) {
                set_wikilinks(repo, owner, &other)?;
            }
        }
    }
    Ok(())
}

/// Eindeutige Ziele aus `[[…]]`, ohne Alias und Abschnitt, in Reihenfolge des Auftretens.
pub(crate) fn wikilink_targets(body: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("[[") {
        rest = &rest[start + 2..];
        let Some(end) = rest.find("]]") else { break };
        let inner = &rest[..end];
        rest = &rest[end + 2..];
        if inner.contains('\n') || inner.contains('[') {
            continue;
        }
        let target = inner.split(['|', '#']).next().unwrap_or_default().trim();
        if !target.is_empty() && !out.iter().any(|t| t == target) {
            out.push(target.to_owned());
        }
    }
    out
}

pub(crate) fn index_knowledge(repo: &Repo<'_>, owner: Id, k: &Knowledge) -> Result<()> {
    if k.deleted_at.is_some() {
        repo.delete_edges_from(owner, NodeKind::Knowledge, k.id, REL_SIMILAR)?;
    }
    let chunks = if k.deleted_at.is_some() {
        Vec::new()
    } else {
        chunk_text(&k.content)
    };
    repo.replace_chunks(owner, NodeKind::Knowledge, k.id, &hashed(chunks))?;
    Ok(())
}

pub(crate) fn origin(actor: &Actor) -> EdgeOrigin {
    match actor.source {
        Source::Agent => EdgeOrigin::Agent,
        Source::Import => EdgeOrigin::System,
        Source::Web | Source::Android => EdgeOrigin::User,
    }
}

fn write_scope(kind: NodeKind) -> Scope {
    match kind {
        NodeKind::Note | NodeKind::Tag | NodeKind::Code => Scope::NotesWrite,
        NodeKind::Knowledge | NodeKind::Entity => Scope::KnowledgeWrite,
    }
}

fn read_scope(kind: NodeKind) -> Scope {
    match kind {
        NodeKind::Note | NodeKind::Tag | NodeKind::Code => Scope::NotesRead,
        NodeKind::Knowledge | NodeKind::Entity => Scope::KnowledgeRead,
    }
}

pub(crate) fn audit_edge(repo: &Repo<'_>, actor: &Actor, e: &Edge, ts: Timestamp) -> Result<()> {
    repo.insert_audit(
        actor.owner_id,
        actor.client_id,
        "edge.create",
        &format!(
            "{}:{} -{}-> {}:{}",
            e.src_kind.as_str(),
            e.src_id,
            e.relation,
            e.dst_kind.as_str(),
            e.dst_id
        ),
        ts,
    )?;
    Ok(())
}

/// Entität über Name oder Alias. Passt der Name auf mehrere, wird nicht geraten.
pub(crate) fn entity_by_name(repo: &Repo<'_>, actor: &Actor, name: &str) -> Result<Option<Entity>> {
    let mut found = repo.find_entities(actor.owner_id, &normalize_entity_name(name))?;
    if found.len() > 1 {
        return Err(Error::Ambiguous {
            candidates: found.into_iter().map(Into::into).collect(),
        });
    }
    Ok(found.pop())
}

/// Findet eine Entität über Name/Alias oder legt sie an.
pub(crate) fn resolve_entity(
    repo: &Repo<'_>,
    actor: &Actor,
    r: &EntityRef,
    ts: Timestamp,
) -> Result<Entity> {
    let name = validate_entity_name(&r.name)?;
    let norm = normalize_entity_name(&name);
    if let Some(e) = entity_by_name(repo, actor, &name)? {
        return Ok(e);
    }
    require(actor, Scope::KnowledgeWrite).or_else(|_| require(actor, Scope::NotesWrite))?;
    let e = Entity {
        id: Id::new(),
        name,
        entity_type: normalize_entity_type(r.entity_type.as_deref())?,
        aliases: Vec::new(),
        summary: None,
        created_at: ts,
        updated_at: ts,
        version: 1,
    };
    repo.insert_entity(actor.owner_id, &e, &norm)?;
    repo.insert_audit(
        actor.owner_id,
        actor.client_id,
        "entity.create",
        &format!("entity:{}", e.id),
        ts,
    )?;
    Ok(e)
}

/// Ersetzt die `mentions`-Kanten eines Objekts und liefert aufgelöste `(id, name)`-Paare.
pub(crate) fn set_mentions(
    repo: &Repo<'_>,
    actor: &Actor,
    kind: NodeKind,
    id: Id,
    refs: &[EntityRef],
    ts: Timestamp,
) -> Result<Vec<(Id, String)>> {
    if refs.len() > MAX_ENTITIES {
        return Err(ValidationError::new("entities", "too many").into());
    }
    repo.delete_edges_from(actor.owner_id, kind, id, REL_MENTIONS)?;
    let mut out = Vec::with_capacity(refs.len());
    for r in refs {
        let e = match resolve_entity(repo, actor, r, ts) {
            // Beim Import kann niemand nachfragen: der Name bleibt unverknüpft.
            Err(Error::Ambiguous { .. }) if actor.source == Source::Import => continue,
            e => e?,
        };
        if !out.iter().any(|(eid, _)| *eid == e.id) {
            out.push((e.id, e.name));
        }
        repo.insert_edge(
            actor.owner_id,
            &Edge {
                id: Id::new(),
                src_kind: kind,
                src_id: id,
                dst_kind: NodeKind::Entity,
                dst_id: e.id,
                relation: REL_MENTIONS.into(),
                weight: 1.0,
                origin: origin(actor),
                created_at: ts,
            },
        )?;
    }
    Ok(out)
}

/// Ergänzt `links_to`-Kanten von einer Notiz zu anderen Notizen (ID oder Pfad).
pub(crate) fn add_note_links(
    repo: &Repo<'_>,
    actor: &Actor,
    note: Id,
    links: &[String],
    ts: Timestamp,
) -> Result<()> {
    if links.len() > MAX_ENTITIES {
        return Err(ValidationError::new("links", "too many").into());
    }
    for l in links {
        let target = match l.trim().parse::<Id>() {
            Ok(id) => repo.get_note(actor.owner_id, id)?,
            Err(_) => repo.note_by_path(actor.owner_id, &NotePath::parse(l)?)?,
        }
        .filter(|n| n.deleted_at.is_none())
        .ok_or_else(|| ValidationError::new("links", format!("no note {l:?}")))?;
        if target.id == note {
            continue;
        }
        // Ein aus `[[…]]` abgeleiteter Link wird explizit und bleibt bei Textänderungen.
        repo.delete_edge(
            actor.owner_id,
            (NodeKind::Note, note),
            (NodeKind::Note, target.id),
            REL_LINKS_TO,
            Some(EdgeOrigin::System),
        )?;
        repo.insert_edge(
            actor.owner_id,
            &Edge {
                id: Id::new(),
                src_kind: NodeKind::Note,
                src_id: note,
                dst_kind: NodeKind::Note,
                dst_id: target.id,
                relation: REL_LINKS_TO.into(),
                weight: 1.0,
                origin: origin(actor),
                created_at: ts,
            },
        )?;
    }
    Ok(())
}

/// ID, Notizpfad oder Entitätsname → Knoten.
fn resolve_node(repo: &Repo<'_>, actor: &Actor, s: &str, ts: Timestamp) -> Result<(NodeKind, Id)> {
    let s = s.trim();
    if let Ok(id) = s.parse::<Id>() {
        let kind = repo
            .node_kind_of(actor.owner_id, id)?
            .ok_or(Error::NotFound)?;
        return Ok((kind, id));
    }
    if s.ends_with(".md") {
        let n = repo
            .note_by_path(actor.owner_id, &NotePath::parse(s)?)?
            .ok_or(Error::NotFound)?;
        return Ok((NodeKind::Note, n.id));
    }
    let e = resolve_entity(
        repo,
        actor,
        &EntityRef {
            name: s.to_owned(),
            entity_type: None,
        },
        ts,
    )?;
    Ok((NodeKind::Entity, e.id))
}

fn node_ref(repo: &Repo<'_>, actor: &Actor, kind: NodeKind, id: Id) -> Result<Option<NodeRef>> {
    if !actor.has(read_scope(kind)) {
        return Ok(None);
    }
    let label = match kind {
        NodeKind::Note => repo
            .get_note(actor.owner_id, id)?
            .filter(|n| n.deleted_at.is_none())
            .map(|n| n.title),
        NodeKind::Knowledge => repo
            .get_knowledge(actor.owner_id, id)?
            .filter(|k| k.deleted_at.is_none())
            .map(|k| preview(&k.content, 80)),
        NodeKind::Entity => repo.get_entity(actor.owner_id, id)?.map(|e| e.name),
        NodeKind::Code => repo.get_code_graph(actor.owner_id, id)?.map(|g| g.name),
        NodeKind::Tag => None,
    };
    Ok(label.map(|label| NodeRef { kind, id, label }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fts_query_is_quoted() {
        let (all, any) = fts_queries(r#"pi "OR" NEAR(x"#).unwrap();
        assert_eq!(all, r#""pi" "OR" "NEAR" "x"*"#);
        assert_eq!(any.unwrap(), r#""pi" OR "OR" OR "NEAR" OR "x"*"#);
        assert!(fts_queries("  ** ").is_err());
    }

    /// Dienst mit zwei Entitäten „Sicherung“ und einer, die nur als Alias so heißt.
    fn with_same_names() -> (crate::Service, Actor, Vec<Id>) {
        let svc = crate::Service::new(crate::Store::open_in_memory().unwrap());
        let actor = Actor {
            owner_id: svc.ensure_owner("test@example.com").unwrap(),
            client_id: None,
            source: Source::Agent,
            scopes: vec![
                Scope::NotesRead,
                Scope::NotesWrite,
                Scope::KnowledgeRead,
                Scope::KnowledgeWrite,
            ],
            rights: Default::default(),
        };
        let entity = |name: &str, alias: &str, ts| Entity {
            id: Id::new(),
            name: name.into(),
            entity_type: "topic".into(),
            aliases: vec![alias.into()],
            summary: None,
            created_at: ts,
            updated_at: ts,
            version: 1,
        };
        let all = [
            entity("Sicherung", "Backup", 1),
            entity("Sicherung", "Backup", 2),
            entity("Archiv", "Sicherung", 0),
            entity("Garten", "Archiv", 0),
        ];
        svc.store
            .write(|repo| {
                all.iter().try_for_each(|e| {
                    repo.insert_entity(actor.owner_id, e, &normalize_entity_name(&e.name))
                })
            })
            .unwrap();
        (svc, actor, all.map(|e| e.id).to_vec())
    }

    fn candidates<T: std::fmt::Debug>(r: Result<T>) -> Vec<Id> {
        match r {
            Err(Error::Ambiguous { candidates }) => candidates.iter().map(|c| c.id).collect(),
            other => panic!("expected ambiguous, got {other:?}"),
        }
    }

    #[test]
    fn ambiguous_names_are_never_guessed() {
        let (svc, a, ids) = with_same_names();
        let same = &ids[..2];
        assert_eq!(candidates(svc.get_entity(&a, " sicherung ")), same);
        assert_eq!(candidates(svc.get_entity(&a, "backup")), same);
        assert_eq!(candidates(svc.delete_entity(&a, "Sicherung", true)), same);
        assert_eq!(
            candidates(svc.shortest_path(&a, "Sicherung", "Garten", None)),
            same
        );
        // Eine ID gilt immer, ein echter Name geht vor Alias.
        assert_eq!(
            svc.get_entity(&a, &ids[1].to_string()).unwrap().entity.id,
            ids[1]
        );
        assert_eq!(svc.get_entity(&a, "Archiv").unwrap().entity.id, ids[2]);
    }

    #[test]
    fn ambiguous_name_changes_nothing() {
        let (svc, a, ids) = with_same_names();
        // `Neu` würde angelegt, bevor das Ziel scheitert.
        assert_eq!(
            candidates(svc.link(&a, "Neu", "Sicherung", REL_PART_OF)),
            &ids[..2]
        );
        assert!(matches!(svc.get_entity(&a, "Neu"), Err(Error::NotFound)));
        let note = |title: &str| blossom_domain::NewNote {
            title: title.into(),
            entities: vec![EntityRef {
                name: "Sicherung".into(),
                entity_type: None,
            }],
            ..Default::default()
        };
        assert_eq!(candidates(svc.create_note(&a, note("Eins"))), &ids[..2]);
        assert!(
            svc.list_notes(&a, &Default::default()).unwrap().is_empty(),
            "note must be rolled back"
        );
        svc.link(&a, "Neu", &ids[0].to_string(), REL_PART_OF)
            .unwrap();
    }

    #[test]
    fn import_leaves_ambiguous_names_unlinked() {
        let (svc, mut a, ids) = with_same_names();
        a.source = Source::Import;
        let ent = |name: &str| EntityRef {
            name: name.into(),
            entity_type: None,
        };
        let note = svc
            .create_note(
                &a,
                blossom_domain::NewNote {
                    title: "Import".into(),
                    entities: vec![ent("Sicherung"), ent("Garten")],
                    ..Default::default()
                },
            )
            .unwrap();
        let linked = svc
            .store
            .read(|repo| repo.edges_of(a.owner_id, NodeKind::Note, note.id, 10))
            .unwrap();
        assert_eq!(
            linked.iter().map(|e| e.dst_id).collect::<Vec<_>>(),
            [ids[3]]
        );
    }

    #[test]
    fn code_import_keeps_its_project_when_the_name_gets_ambiguous() {
        let (svc, a, ids) = with_same_names();
        let import = |name: &str, project: &str| {
            svc.import_code_graph(
                &a,
                crate::ImportCodeGraph {
                    name,
                    repo_url: None,
                    project: Some(project),
                    built_at_commit: None,
                    json: br#"{"schema_version": 1, "nodes": [], "links": []}"#,
                },
            )
            .unwrap()
            .entity_id
        };
        assert_eq!(import("app", "Garten"), Some(ids[3]));
        assert_eq!(import("app", "Sicherung"), Some(ids[3]));
        assert_eq!(import("other", "Sicherung"), None);
    }

    #[test]
    fn chunks_paragraphs() {
        let p = "a".repeat(700);
        let text = format!("{p}\n\n{p}\n\nshort");
        let c = chunk_text(&text);
        assert_eq!(c.len(), 2);
        assert!(c[1].ends_with("short"));
        let long = "wort ".repeat(1000);
        let c = chunk_text(&long);
        assert!(c.len() >= 4 && c.iter().all(|c| c.len() <= CHUNK_TARGET));
        assert!(chunk_text("  \n\n ").is_empty());
    }
}
