//! `/graph` für die 3D-Ansicht, Nachbarn, Merge-Vorschläge für Entitäten (Spec §8, §10).

use std::collections::{HashMap, HashSet, VecDeque};

use blossom_domain::{
    Actor, Edge, Entity, Id, NodeKind, REL_MENTIONS, REL_SIMILAR, Scope, Timestamp,
    ValidationError, normalize_entity_name, normalize_tags, now,
};
use blossom_embed::Kind;
use blossom_store::{GraphNodeRow, Repo};
use serde::{Deserialize, Serialize};

use crate::{Error, Result, Service, require};

const DEFAULT_NODES: u32 = 2000;
const MAX_NODES: u32 = 5000;
const MAX_NEIGHBORS: usize = 500;
/// Mehr Entitäten werden für Vorschläge nicht paarweise verglichen (O(n²)).
const MAX_SUGGEST_ENTITIES: usize = 2000;
const NAME_SIMILARITY: f64 = 0.9;
const TRIGRAM_SIMILARITY: f64 = 0.6;

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct GraphQuery {
    /// Kommagetrennt: notes, knowledge, entities, tags (Standard: notes,knowledge,entities)
    pub layers: Option<String>,
    /// Nur Notizen unter diesem Ordner (und was mit ihnen verbunden ist)
    pub path: Option<String>,
    /// Kommagetrennt: nur Notizen mit allen diesen Tags
    pub tags: Option<String>,
    /// Nur Objekte, die seit diesem Zeitpunkt (Unix-ms) geändert wurden
    pub since: Option<Timestamp>,
    /// Höchstzahl Knoten (Standard 2000, max. 5000)
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct GraphNode {
    pub id: Id,
    pub kind: NodeKind,
    pub label: String,
    /// Notiz: Pfad; Wissen: Art; Entität: Typ.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<Timestamp>,
    pub degree: u32,
    /// Themen-Cluster (Index in `Graph::clusters`), nur für Notizen und Wissen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cluster: Option<u32>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct GraphEdge {
    pub src: Id,
    pub dst: Id,
    pub relation: String,
    pub weight: f64,
}

#[derive(Debug, Clone, Default, Serialize, utoipa::ToSchema)]
pub struct Graph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    /// `true`, wenn das Limit Knoten abgeschnitten hat.
    pub truncated: bool,
    /// Themen-Cluster aus den `similar`-Kanten, größte zuerst (ADR 0005).
    pub clusters: Vec<GraphCluster>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct GraphCluster {
    pub id: u32,
    pub size: u32,
    /// Häufigste Entität der Mitglieder, sonst das zentralste Mitglied.
    pub label: String,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct MergeSuggestion {
    pub a: Entity,
    pub b: Entity,
    pub score: f64,
    /// `embedding` oder `name`
    pub reason: String,
}

fn node(r: GraphNodeRow) -> GraphNode {
    GraphNode {
        id: r.id,
        kind: r.kind,
        label: r.label,
        detail: Some(r.detail),
        updated_at: Some(r.updated_at),
        degree: 0,
        cluster: None,
    }
}

fn comma_list(s: Option<&str>) -> Vec<String> {
    s.map(|s| {
        s.split(',')
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(str::to_owned)
            .collect()
    })
    .unwrap_or_default()
}

/// Kanten auf die Knotenmenge beschränken und Grade zählen.
fn finish(mut nodes: Vec<GraphNode>, edges: Vec<Edge>, truncated: bool) -> Graph {
    let index: HashMap<Id, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
    let mut out = Vec::new();
    for e in edges {
        let (Some(&a), Some(&b)) = (index.get(&e.src_id), index.get(&e.dst_id)) else {
            continue;
        };
        nodes[a].degree += 1;
        nodes[b].degree += 1;
        out.push(GraphEdge {
            src: e.src_id,
            dst: e.dst_id,
            relation: e.relation,
            weight: e.weight,
        });
    }
    let clusters = cluster(&mut nodes, &out);
    Graph {
        nodes,
        edges: out,
        truncated,
        clusters,
    }
}

/// Mindestgröße eines Themen-Clusters.
const MIN_CLUSTER: usize = 3;
const MAX_LPA_ROUNDS: usize = 20;

/// Themen-Cluster per gewichteter Label Propagation über die `similar`-Kanten
/// (deterministisch: feste Reihenfolge, Gleichstand → kleineres Label). Setzt
/// `cluster` an den Knoten und liefert die Cluster, größte zuerst.
fn cluster(nodes: &mut [GraphNode], edges: &[GraphEdge]) -> Vec<GraphCluster> {
    let index: HashMap<Id, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
    let mut adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); nodes.len()];
    for e in edges.iter().filter(|e| e.relation == REL_SIMILAR) {
        if let (Some(&a), Some(&b)) = (index.get(&e.src), index.get(&e.dst))
            && a != b
        {
            adj[a].push((b, e.weight));
            adj[b].push((a, e.weight));
        }
    }
    let mut label: Vec<usize> = (0..nodes.len()).collect();
    let mut order: Vec<usize> = (0..nodes.len()).filter(|&i| !adj[i].is_empty()).collect();
    order.sort_by_key(|&i| nodes[i].id);
    for _ in 0..MAX_LPA_ROUNDS {
        let mut changed = false;
        for &i in &order {
            let mut score: HashMap<usize, f64> = HashMap::new();
            for &(j, w) in &adj[i] {
                *score.entry(label[j]).or_default() += w;
            }
            let best = score
                .into_iter()
                .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
                .map(|(l, _)| l)
                .unwrap_or(label[i]);
            if best != label[i] {
                label[i] = best;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
    for &i in &order {
        members.entry(label[i]).or_default().push(i);
    }
    let mut groups: Vec<Vec<usize>> = members
        .into_values()
        .filter(|m| m.len() >= MIN_CLUSTER)
        .collect();
    groups.sort_by(|a, b| {
        b.len()
            .cmp(&a.len())
            .then_with(|| nodes[a[0]].id.cmp(&nodes[b[0]].id))
    });
    // Entitäten, die Mitglieder erwähnen, für die Beschriftung.
    let mut mentions: HashMap<usize, Vec<usize>> = HashMap::new();
    for e in edges.iter().filter(|e| e.relation == REL_MENTIONS) {
        if let (Some(&a), Some(&b)) = (index.get(&e.src), index.get(&e.dst)) {
            mentions.entry(a).or_default().push(b);
        }
    }
    groups
        .into_iter()
        .enumerate()
        .map(|(id, m)| {
            let id = id as u32;
            for &i in &m {
                nodes[i].cluster = Some(id);
            }
            let mut count: HashMap<usize, usize> = HashMap::new();
            for i in &m {
                for &ent in mentions.get(i).into_iter().flatten() {
                    *count.entry(ent).or_default() += 1;
                }
            }
            let entity = count
                .into_iter()
                .filter(|(_, c)| *c >= 2)
                .max_by(|a, b| a.1.cmp(&b.1).then(nodes[b.0].label.cmp(&nodes[a.0].label)))
                .map(|(e, _)| nodes[e].label.clone());
            let label = entity.unwrap_or_else(|| {
                let central = m
                    .iter()
                    .copied()
                    .max_by(|&a, &b| {
                        let wa: f64 = adj[a].iter().map(|x| x.1).sum();
                        let wb: f64 = adj[b].iter().map(|x| x.1).sum();
                        wa.total_cmp(&wb).then(nodes[b].id.cmp(&nodes[a].id))
                    })
                    .unwrap_or(m[0]);
                nodes[central].label.clone()
            });
            GraphCluster {
                id,
                size: m.len() as u32,
                label,
            }
        })
        .collect()
}

fn tag_edges(rows: &[(Id, Id, String)]) -> Vec<Edge> {
    rows.iter()
        .map(|(note, tag, _)| Edge {
            id: Id::new(),
            src_kind: NodeKind::Note,
            src_id: *note,
            dst_kind: NodeKind::Tag,
            dst_id: *tag,
            relation: "tagged".into(),
            weight: 1.0,
            origin: blossom_domain::EdgeOrigin::System,
            created_at: 0,
        })
        .collect()
}

impl Service {
    pub fn graph(&self, actor: &Actor, q: &GraphQuery) -> Result<Graph> {
        let mut layers: HashSet<String> = comma_list(q.layers.as_deref()).into_iter().collect();
        if layers.is_empty() {
            layers = ["notes", "knowledge", "entities"].map(String::from).into();
        }
        if let Some(bad) = layers
            .iter()
            .find(|l| !["notes", "knowledge", "entities", "tags"].contains(&l.as_str()))
        {
            return Err(ValidationError::new("layers", format!("unknown layer {bad:?}")).into());
        }
        let notes_ok = layers.contains("notes") && actor.has(Scope::NotesRead);
        let knowledge_ok = layers.contains("knowledge") && actor.has(Scope::KnowledgeRead);
        let entities_ok = layers.contains("entities")
            && (actor.has(Scope::NotesRead) || actor.has(Scope::KnowledgeRead));
        let tags_ok = layers.contains("tags") && actor.has(Scope::NotesRead);
        if !(notes_ok || knowledge_ok || entities_ok || tags_ok) {
            return Err(Error::Forbidden(Scope::NotesRead));
        }
        let limit = q.limit.unwrap_or(DEFAULT_NODES).clamp(1, MAX_NODES);
        let prefix = q
            .path
            .as_deref()
            .map(blossom_domain::FolderPath::parse)
            .transpose()?
            .map(|f| f.prefix())
            .filter(|p| !p.is_empty());
        let want_tags = normalize_tags(&comma_list(q.tags.as_deref()))?;
        let focused = prefix.is_some() || !want_tags.is_empty();

        self.store.read(|repo| {
            let edges = repo.all_edges(actor.owner_id)?;
            let note_tags = if notes_ok || tags_ok || !want_tags.is_empty() {
                repo.graph_note_tags(actor.owner_id)?
            } else {
                Vec::new()
            };
            let mut nodes: Vec<GraphNode> = Vec::new();
            let mut shown_notes: HashSet<Id> = HashSet::new();
            if notes_ok || (tags_ok && focused) {
                let mut tags_of: HashMap<Id, HashSet<&str>> = HashMap::new();
                for (n, _, t) in &note_tags {
                    tags_of.entry(*n).or_default().insert(t.as_str());
                }
                for r in repo.graph_notes(actor.owner_id, prefix.as_deref(), q.since, MAX_NODES)? {
                    let has_all = want_tags
                        .iter()
                        .all(|t| tags_of.get(&r.id).is_some_and(|s| s.contains(t.as_str())));
                    if has_all {
                        shown_notes.insert(r.id);
                        if notes_ok {
                            nodes.push(node(r));
                        }
                    }
                }
            }
            // Bei Ordner-/Tag-Filter nur, was mit den gezeigten Notizen verbunden ist.
            let linked: HashSet<Id> = edges
                .iter()
                .flat_map(|e| {
                    let a = shown_notes.contains(&e.src_id).then_some(e.dst_id);
                    let b = shown_notes.contains(&e.dst_id).then_some(e.src_id);
                    a.into_iter().chain(b)
                })
                .collect();
            let keep = |id: &Id| !focused || linked.contains(id);
            if entities_ok {
                nodes.extend(
                    repo.graph_entities(actor.owner_id, MAX_NODES)?
                        .into_iter()
                        .filter(|r| keep(&r.id))
                        .map(node),
                );
            }
            if knowledge_ok {
                nodes.extend(
                    repo.graph_knowledge(actor.owner_id, q.since, MAX_NODES)?
                        .into_iter()
                        .filter(|r| keep(&r.id))
                        .map(node),
                );
            }
            let mut all_edges = edges;
            if tags_ok {
                let mut seen = HashSet::new();
                for (n, tag, name) in &note_tags {
                    if shown_notes.contains(n) && seen.insert(*tag) {
                        nodes.push(GraphNode {
                            id: *tag,
                            kind: NodeKind::Tag,
                            label: format!("#{name}"),
                            detail: None,
                            updated_at: None,
                            degree: 0,
                            cluster: None,
                        });
                    }
                }
                all_edges.extend(tag_edges(&note_tags));
            }
            let truncated = nodes.len() > limit as usize;
            nodes.truncate(limit as usize);
            Ok(finish(nodes, all_edges, truncated))
        })
    }

    /// Nachbarschaft eines Knotens bis `depth` Schritte (1 bis 3), ohne Tags.
    pub fn neighbors(&self, actor: &Actor, kind: NodeKind, id: Id, depth: u8) -> Result<Graph> {
        if kind == NodeKind::Tag {
            return Err(ValidationError::new("kind", "tags have no neighbors view").into());
        }
        let depth = depth.clamp(1, 3);
        self.store.read(|repo| {
            if repo.node_kind_of(actor.owner_id, id)? != Some(kind) {
                return Err(Error::NotFound);
            }
            let edges = repo.all_edges(actor.owner_id)?;
            let mut adj: HashMap<Id, Vec<(NodeKind, Id)>> = HashMap::new();
            for e in &edges {
                adj.entry(e.src_id)
                    .or_default()
                    .push((e.dst_kind, e.dst_id));
                adj.entry(e.dst_id)
                    .or_default()
                    .push((e.src_kind, e.src_id));
            }
            let mut seen: HashMap<Id, NodeKind> = HashMap::from([(id, kind)]);
            let mut queue = VecDeque::from([(id, 0u8)]);
            let mut truncated = false;
            while let Some((cur, d)) = queue.pop_front() {
                if d == depth {
                    continue;
                }
                for (k, next) in adj.get(&cur).into_iter().flatten() {
                    if *k == NodeKind::Tag || seen.contains_key(next) {
                        continue;
                    }
                    if seen.len() >= MAX_NEIGHBORS {
                        truncated = true;
                        break;
                    }
                    seen.insert(*next, *k);
                    queue.push_back((*next, d + 1));
                }
            }
            let mut nodes = Vec::with_capacity(seen.len());
            for (nid, k) in seen {
                if let Some(n) = load_node(repo, actor, k, nid)? {
                    nodes.push(n);
                }
            }
            Ok(finish(nodes, edges, truncated))
        })
    }

    /// Mögliche Dubletten unter den Entitäten: Namens-Embedding ≥ 0,9 (mit Modell) oder
    /// ähnliche Schreibweise (Trigramme). Kein automatisches Zusammenführen (Spec §8).
    pub fn entity_suggestions(&self, actor: &Actor) -> Result<Vec<MergeSuggestion>> {
        require(actor, Scope::KnowledgeRead)?;
        let entities: Vec<Entity> = self.store.read(|repo| {
            repo.graph_entities(actor.owner_id, MAX_SUGGEST_ENTITIES as u32)?
                .into_iter()
                .filter_map(|r| repo.get_entity(actor.owner_id, r.id).transpose())
                .collect::<std::result::Result<Vec<_>, _>>()
        })?;
        let names: Vec<String> = entities
            .iter()
            .map(|e| normalize_entity_name(&e.name))
            .collect();
        let vectors = self.embed.as_ref().and_then(|m| {
            let refs: Vec<&str> = entities.iter().map(|e| e.name.as_str()).collect();
            m.embed(&refs, Kind::Query).ok()
        });
        let grams: Vec<HashSet<String>> = names.iter().map(|n| trigrams(n)).collect();
        let mut out = Vec::new();
        for i in 0..entities.len() {
            for j in i + 1..entities.len() {
                let (score, reason) = match &vectors {
                    Some(v) => {
                        let cos: f32 = v[i].iter().zip(&v[j]).map(|(a, b)| a * b).sum();
                        (f64::from(cos), "embedding")
                    }
                    None => (0.0, "embedding"),
                };
                let (score, reason) = if score >= NAME_SIMILARITY {
                    (score, reason)
                } else {
                    let t = jaccard(&grams[i], &grams[j]);
                    if t >= TRIGRAM_SIMILARITY {
                        (t, "name")
                    } else {
                        continue;
                    }
                };
                out.push(MergeSuggestion {
                    a: entities[i].clone(),
                    b: entities[j].clone(),
                    score: (score * 1000.0).round() / 1000.0,
                    reason: reason.into(),
                });
            }
        }
        out.sort_by(|a, b| b.score.total_cmp(&a.score));
        out.truncate(100);
        Ok(out)
    }

    /// Führt `from` in `into` zusammen: Kanten wandern, Name wird Alias, `from` gelöscht.
    pub fn merge_entity(&self, actor: &Actor, from: Id, into: Id) -> Result<Entity> {
        require(actor, Scope::KnowledgeWrite)?;
        if from == into {
            return Err(ValidationError::new("into", "must differ from the merged entity").into());
        }
        self.store.write(|repo| {
            let a = repo
                .get_entity(actor.owner_id, from)?
                .ok_or(Error::NotFound)?;
            let b = repo
                .get_entity(actor.owner_id, into)?
                .ok_or(Error::NotFound)?;
            let ts = now();
            repo.merge_entity(actor.owner_id, &a, &b, ts)?;
            repo.insert_audit(
                actor.owner_id,
                actor.client_id,
                "entity.merge",
                &format!("entity:{from} -> entity:{into}"),
                ts,
            )?;
            repo.get_entity(actor.owner_id, into)?
                .ok_or(Error::NotFound)
        })
    }
}

fn load_node(repo: &Repo<'_>, actor: &Actor, kind: NodeKind, id: Id) -> Result<Option<GraphNode>> {
    let scope_ok = match kind {
        NodeKind::Note | NodeKind::Tag => actor.has(Scope::NotesRead),
        NodeKind::Knowledge => actor.has(Scope::KnowledgeRead),
        NodeKind::Entity => actor.has(Scope::NotesRead) || actor.has(Scope::KnowledgeRead),
    };
    if !scope_ok {
        return Ok(None);
    }
    Ok(match kind {
        NodeKind::Note => repo
            .get_note(actor.owner_id, id)?
            .filter(|n| n.deleted_at.is_none())
            .map(|n| GraphNode {
                id,
                kind,
                label: n.title,
                detail: Some(n.path.as_str().to_owned()),
                updated_at: Some(n.updated_at),
                degree: 0,
                cluster: None,
            }),
        NodeKind::Knowledge => repo
            .get_knowledge(actor.owner_id, id)?
            .filter(|k| k.deleted_at.is_none())
            .map(|k| GraphNode {
                id,
                kind,
                label: k.content.chars().take(120).collect(),
                detail: Some(k.kind.as_str().to_owned()),
                updated_at: Some(k.updated_at),
                degree: 0,
                cluster: None,
            }),
        NodeKind::Entity => repo.get_entity(actor.owner_id, id)?.map(|e| GraphNode {
            id,
            kind,
            label: e.name,
            detail: Some(e.entity_type),
            updated_at: Some(e.updated_at),
            degree: 0,
            cluster: None,
        }),
        NodeKind::Tag => None,
    })
}

fn trigrams(s: &str) -> HashSet<String> {
    let padded: Vec<char> = format!("  {s} ").chars().collect();
    padded.windows(3).map(|w| w.iter().collect()).collect()
}

fn jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    let inter = a.intersection(b).count() as f64;
    let union = (a.len() + b.len()) as f64 - inter;
    if union == 0.0 { 0.0 } else { inter / union }
}
