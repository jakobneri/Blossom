//! Deterministische Graph-Analyse auf dem bestehenden Wissensgraph (ADR 0009).
//!
//! Alle Methoden berechnen ihre Ergebnisse pro Aufruf im Speicher (ohne Cache und ohne
//! Hintergrund-Job), erzwingen `owner_id` und Read-Scopes wie `graphview.rs` und nutzen
//! das bestehende Graph-Laden sowie das Louvain-Clustering aus `graphview.rs`.

use std::{
    cmp::Ordering,
    collections::{BinaryHeap, HashMap, HashSet, VecDeque},
};

use blossom_domain::{
    Actor, Edge, EdgeOrigin, Id, NodeKind, NotePath, REL_LINKS_TO, REL_SIMILAR, Source,
    ValidationError, normalize_entity_name,
};
use blossom_store::Repo;
use serde::{Deserialize, Serialize};

use crate::{
    Error, GraphCluster, GraphNode, GraphQuery, Result, Service,
    graphview::{LoadedGraph, load_graph},
};

const MAX_GRAPH_NODES: u32 = 50_000;
pub(crate) const DEFAULT_PATH_DEPTH: u8 = 6;
pub(crate) const MAX_PATH_DEPTH: u8 = 10;
pub(crate) const DEFAULT_AFFECTED_DEPTH: u8 = 2;
pub(crate) const MAX_AFFECTED_DEPTH: u8 = 5;
const MAX_AFFECTED_NODES: usize = 50;
/// Knoten oberhalb dieser Schwelle expliziter Kanten werden in `affected` nicht weiter expandiert.
const HUB_DEGREE_THRESHOLD: u32 = 6;
const HUB_PENALTY_PER_DEGREE: f64 = 0.5;
const MAX_GROUP_EDGES: usize = 10;
const MAX_EXPLAIN_EDGES: usize = 40;
const MAX_CENTRAL_NODES: usize = 10;
const MAX_BRIDGES: usize = 15;

/// Kanten-Konfidenz, abgeleitet aus `relation` und `origin`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    utoipa::ToSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum EdgeConfidence {
    Semantic,
    Extracted,
    Stated,
}

impl EdgeConfidence {
    /// Leitet die Konfidenz rein aus Relation und Herkunft ab:
    /// - `similar` -> `semantic`
    /// - `links_to` / `tagged` oder `origin == System` (wenn nicht `similar`) -> `extracted`
    /// - `mentions` / `relation:*` von Agent, User oder Llm -> `stated`
    pub fn from_edge(relation: &str, origin: EdgeOrigin) -> Self {
        if relation == REL_SIMILAR {
            Self::Semantic
        } else if relation == REL_LINKS_TO || relation == "tagged" || origin == EdgeOrigin::System {
            Self::Extracted
        } else {
            Self::Stated
        }
    }

    pub(crate) fn base_cost(self) -> f64 {
        match self {
            Self::Stated => 1.0,
            Self::Extracted => 1.1,
            Self::Semantic => 1.3,
        }
    }

    pub(crate) fn rank(self) -> u8 {
        match self {
            Self::Stated => 2,
            Self::Extracted => 1,
            Self::Semantic => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct ClusterRef {
    pub id: u32,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct AnalysisNode {
    pub id: Id,
    pub kind: NodeKind,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cluster: Option<ClusterRef>,
    pub degree: u32,
    /// Herkunft (bei Notizen); `import` wird in MCP-Antworten als Daten markiert.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct PathStep {
    pub from: Id,
    pub to: Id,
    pub relation: String,
    /// `"out"` (`from` -> `to`) oder `"in"` (`to` -> `from` in der DB).
    pub direction: String,
    pub confidence: EdgeConfidence,
    pub weight: f64,
    pub cost: f64,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ShortestPathResult {
    pub found: bool,
    pub src: AnalysisNode,
    pub dst: AnalysisNode,
    pub max_depth: u8,
    pub hops: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_cost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weakest_confidence: Option<EdgeConfidence>,
    pub nodes: Vec<AnalysisNode>,
    pub steps: Vec<PathStep>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ExplainedEdge {
    pub direction: String,
    pub weight: f64,
    pub node: AnalysisNode,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct EdgeGroup {
    pub relation: String,
    pub confidence: EdgeConfidence,
    pub count: usize,
    pub edges: Vec<ExplainedEdge>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct NodeExplanation {
    pub node: AnalysisNode,
    pub total_edges: usize,
    pub truncated: bool,
    pub groups: Vec<EdgeGroup>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct AffectedNode {
    pub node: AnalysisNode,
    pub via_relation: String,
    pub via_direction: String,
    pub confidence: EdgeConfidence,
    pub via_node_id: Id,
    pub damped: bool,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct AffectedLayer {
    pub depth: u8,
    pub nodes: Vec<AffectedNode>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct AffectedResult {
    pub seed: AnalysisNode,
    pub max_depth: u8,
    pub total_affected: usize,
    pub truncated: bool,
    pub layers: Vec<AffectedLayer>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct CentralNode {
    pub node: AnalysisNode,
    pub explicit_degree: u32,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct TopicBridge {
    pub src: AnalysisNode,
    pub src_cluster: ClusterRef,
    pub dst: AnalysisNode,
    pub dst_cluster: ClusterRef,
    pub relation: String,
    pub confidence: EdgeConfidence,
    pub weight: f64,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct GraphInsights {
    pub total_nodes: usize,
    pub total_edges: usize,
    pub clusters: Vec<GraphCluster>,
    pub central_nodes: Vec<CentralNode>,
    pub bridges: Vec<TopicBridge>,
}

struct GraphContext {
    loaded: LoadedGraph,
    index: HashMap<Id, usize>,
    note_sources: HashMap<Id, Source>,
    clusters: HashMap<u32, GraphCluster>,
}

impl GraphContext {
    fn load(
        repo: &Repo<'_>,
        actor: &Actor,
        assign: Option<crate::graphview::Assigner<'_>>,
        hidden: Option<&crate::visibility::Hidden>,
    ) -> Result<Self> {
        let query = GraphQuery {
            layers: Some("notes,knowledge,entities,tags".into()),
            limit: Some(MAX_GRAPH_NODES),
            ..GraphQuery::default()
        };
        let mut loaded = load_graph(repo, actor, &query, assign)?;
        if let Some(h) = hidden {
            // Unsichtbare Knoten und ihre Kanten gibt es für eingeschränkte Agenten nicht.
            let gone: HashSet<Id> = loaded
                .graph
                .nodes
                .iter()
                .filter(|n| h.node(n.kind, n.id))
                .map(|n| n.id)
                .collect();
            let mut lost: HashMap<Id, u32> = HashMap::new();
            loaded.edges.retain(|e| {
                let drop = gone.contains(&e.src_id) || gone.contains(&e.dst_id);
                if drop {
                    *lost.entry(e.src_id).or_default() += 1;
                    *lost.entry(e.dst_id).or_default() += 1;
                }
                !drop
            });
            loaded.graph.nodes.retain(|n| !gone.contains(&n.id));
            for n in &mut loaded.graph.nodes {
                n.degree = n
                    .degree
                    .saturating_sub(lost.get(&n.id).copied().unwrap_or(0));
            }
        }
        let index: HashMap<Id, usize> = loaded
            .graph
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id, i))
            .collect();
        let note_sources: HashMap<Id, Source> = repo
            .graph_note_sources(actor.owner_id)?
            .into_iter()
            .collect();
        let clusters: HashMap<u32, GraphCluster> = loaded
            .graph
            .clusters
            .iter()
            .cloned()
            .map(|c| (c.id, c))
            .collect();
        Ok(Self {
            loaded,
            index,
            note_sources,
            clusters,
        })
    }

    fn nodes(&self) -> &[GraphNode] {
        &self.loaded.graph.nodes
    }

    fn edges(&self) -> &[Edge] {
        &self.loaded.edges
    }

    fn to_analysis_node(&self, idx: usize) -> AnalysisNode {
        let n = &self.loaded.graph.nodes[idx];
        let cluster = n.cluster.and_then(|cid| {
            self.clusters.get(&cid).map(|c| ClusterRef {
                id: c.id,
                label: c.label.clone(),
            })
        });
        let source = if n.kind == NodeKind::Note {
            self.note_sources.get(&n.id).copied()
        } else {
            None
        };
        AnalysisNode {
            id: n.id,
            kind: n.kind,
            label: n.label.clone(),
            detail: n.detail.clone(),
            cluster,
            degree: n.degree,
            source,
        }
    }

    fn resolve_node(
        &self,
        repo: &Repo<'_>,
        actor: &Actor,
        raw: &str,
        field: &'static str,
    ) -> Result<usize> {
        let s = raw.trim();
        if s.is_empty() {
            return Err(ValidationError::new(field, "must not be empty").into());
        }
        if let Ok(id) = s.parse::<Id>() {
            return self.index.get(&id).copied().ok_or(Error::NotFound);
        }

        // 1. Entität über normalisierten Namen oder Alias (wie get_entity).
        if let Some(e) = crate::graph::entity_by_name(repo, actor, s)?
            && let Some(&idx) = self.index.get(&e.id)
        {
            return Ok(idx);
        }

        // 2. Notiz über expliziten Pfad (mit oder ohne `.md`) oder Link-Namen/Titel.
        let path_candidate = if s.ends_with(".md") {
            Some(s.to_owned())
        } else if s.contains('/') {
            Some(format!("{s}.md"))
        } else {
            None
        };
        if let Some(p) = path_candidate
            && let Ok(parsed) = NotePath::parse(&p)
            && let Some(n) = repo.note_by_path(actor.owner_id, &parsed)?
            && let Some(&idx) = self.index.get(&n.id)
        {
            return Ok(idx);
        }
        if let Some(nid) = repo.note_id_by_link_name(actor.owner_id, s)?
            && let Some(&idx) = self.index.get(&nid)
        {
            return Ok(idx);
        }

        // 3. Direkter Namens-/Titel-Abgleich auf den sichtbaren Knoten (exakt -> Präfix -> Teilstring).
        let lower = s.to_lowercase();
        let kind_rank = |k: NodeKind| -> u8 {
            match k {
                NodeKind::Entity => 0,
                NodeKind::Note => 1,
                NodeKind::Knowledge => 2,
                NodeKind::Tag => 3,
                NodeKind::Code => 4,
            }
        };
        let mut best: Option<(u8, u8, usize, usize)> = None;
        for (idx, n) in self.nodes().iter().enumerate() {
            let label_lower = n.label.to_lowercase();
            let tag_stripped = if n.kind == NodeKind::Tag {
                label_lower.trim_start_matches('#')
            } else {
                label_lower.as_str()
            };
            let match_tier = if label_lower == lower || tag_stripped == lower {
                0
            } else if label_lower.starts_with(&lower) {
                1
            } else if label_lower.contains(&lower) {
                2
            } else {
                continue;
            };
            let candidate = (match_tier, kind_rank(n.kind), n.label.len(), idx);
            let replace = match best {
                None => true,
                Some(cur) => {
                    (candidate.0, candidate.1, candidate.2) < (cur.0, cur.1, cur.2)
                        || ((candidate.0, candidate.1, candidate.2) == (cur.0, cur.1, cur.2)
                            && n.id < self.nodes()[cur.3].id)
                }
            };
            if replace {
                best = Some(candidate);
            }
        }
        best.map(|(_, _, _, idx)| idx).ok_or(Error::NotFound)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct AdjEdge {
    pub to: usize,
    pub edge_idx: usize,
    pub outgoing: bool,
    pub base_cost: f64,
    pub conf_rank: u8,
}

#[derive(Clone, Copy)]
struct PathParent {
    prev_node: usize,
    prev_hops: u8,
    edge_idx: usize,
    outgoing: bool,
    step_cost: f64,
}

pub(crate) struct RawPathStep {
    pub from: usize,
    pub to: usize,
    pub edge_idx: usize,
    pub outgoing: bool,
    pub step_cost: f64,
}

pub(crate) struct RawShortestPath {
    pub total_cost: f64,
    pub steps: Vec<RawPathStep>,
}

pub(crate) struct RawAffectedItem {
    pub node: usize,
    pub via_node: usize,
    pub edge_idx: usize,
    pub outgoing: bool,
    pub damped: bool,
}

pub(crate) struct RawAffected {
    pub total_affected: usize,
    pub truncated: bool,
    pub layers: Vec<(u8, Vec<RawAffectedItem>)>,
}

pub(crate) fn dijkstra_shortest_path(
    adj: &[Vec<AdjEdge>],
    node_degrees: &[u32],
    src_idx: usize,
    dst_idx: usize,
    max_depth: u8,
) -> Option<RawShortestPath> {
    let n = adj.len();
    let cols = max_depth as usize + 1;
    let mut dist = vec![f64::INFINITY; n * cols];
    let mut parent: Vec<Option<PathParent>> = vec![None; n * cols];
    let mut heap = BinaryHeap::new();

    dist[src_idx * cols] = 0.0;
    heap.push(DijkstraState {
        cost: 0.0,
        hops: 0,
        node: src_idx,
    });

    let mut goal_state: Option<(u8, f64)> = None;

    while let Some(DijkstraState { cost, hops, node }) = heap.pop() {
        if cost > dist[node * cols + hops as usize] {
            continue;
        }
        if node == dst_idx {
            goal_state = Some((hops, cost));
            break;
        }
        if hops == max_depth {
            continue;
        }
        let next_hops = hops + 1;
        for &edge in &adj[node] {
            let hub_penalty = if edge.to == dst_idx {
                0.0
            } else {
                let deg = node_degrees[edge.to];
                HUB_PENALTY_PER_DEGREE * f64::from(deg.saturating_sub(2))
            };
            let step_cost = edge.base_cost + hub_penalty;
            let next_cost = cost + step_cost;
            let slot = edge.to * cols + next_hops as usize;
            // Pareto-Dominanz: nur wenn nicht bereits mit <= Schritten und <= Kosten erreicht.
            let dominated =
                (0..=next_hops as usize).any(|d| dist[edge.to * cols + d] <= next_cost + 1e-12);
            if !dominated {
                dist[slot] = next_cost;
                parent[slot] = Some(PathParent {
                    prev_node: node,
                    prev_hops: hops,
                    edge_idx: edge.edge_idx,
                    outgoing: edge.outgoing,
                    step_cost,
                });
                heap.push(DijkstraState {
                    cost: next_cost,
                    hops: next_hops,
                    node: edge.to,
                });
            }
        }
    }

    let (goal_hops, total_cost) = goal_state?;
    let mut rev_steps = Vec::new();
    let mut cur_node = dst_idx;
    let mut cur_hops = goal_hops;
    while cur_hops > 0 {
        let p = parent[cur_node * cols + cur_hops as usize].expect("path parent missing");
        rev_steps.push(RawPathStep {
            from: p.prev_node,
            to: cur_node,
            edge_idx: p.edge_idx,
            outgoing: p.outgoing,
            step_cost: p.step_cost,
        });
        cur_node = p.prev_node;
        cur_hops = p.prev_hops;
    }
    rev_steps.reverse();
    Some(RawShortestPath {
        total_cost,
        steps: rev_steps,
    })
}

pub(crate) fn layered_affected(
    adj: &[Vec<AdjEdge>],
    node_degrees: &[u32],
    node_labels: &[&str],
    node_keys: &[&str],
    seed_idx: usize,
    max_depth: u8,
) -> RawAffected {
    let mut structural_degree = vec![0u32; adj.len()];
    for (i, nbs) in adj.iter().enumerate() {
        structural_degree[i] = nbs.len() as u32;
    }

    let mut visited: HashSet<usize> = HashSet::from([seed_idx]);
    let mut queue = VecDeque::from([(seed_idx, 0u8)]);
    let mut by_layer: HashMap<u8, Vec<RawAffectedItem>> = HashMap::new();
    let mut total_affected = 0usize;
    let mut truncated = false;

    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= max_depth {
            continue;
        }
        let mut neighbors = adj[cur].clone();
        neighbors.sort_by(|a, b| {
            b.conf_rank
                .cmp(&a.conf_rank)
                .then_with(|| node_degrees[b.to].cmp(&node_degrees[a.to]))
                .then_with(|| node_labels[a.to].cmp(node_labels[b.to]))
                .then_with(|| node_keys[a.to].cmp(node_keys[b.to]))
        });
        let next_depth = depth + 1;
        for nb in neighbors {
            if visited.contains(&nb.to) {
                continue;
            }
            if total_affected >= MAX_AFFECTED_NODES {
                truncated = true;
                break;
            }
            visited.insert(nb.to);
            total_affected += 1;
            let damped = structural_degree[nb.to] > HUB_DEGREE_THRESHOLD;
            by_layer
                .entry(next_depth)
                .or_default()
                .push(RawAffectedItem {
                    node: nb.to,
                    via_node: cur,
                    edge_idx: nb.edge_idx,
                    outgoing: nb.outgoing,
                    damped,
                });
            if !damped && next_depth < max_depth {
                queue.push_back((nb.to, next_depth));
            }
        }
        if truncated {
            break;
        }
    }

    let mut layers = Vec::new();
    for d in 1..=max_depth {
        if let Some(items) = by_layer.remove(&d) {
            layers.push((d, items));
        }
    }

    RawAffected {
        total_affected,
        truncated,
        layers,
    }
}

pub(crate) struct GroupedEdges<K, V> {
    pub relation: String,
    pub confidence: K,
    pub count: usize,
    pub edges: Vec<V>,
}

pub(crate) fn group_explained_edges<K, V>(
    mut grouped: HashMap<(String, K), Vec<V>>,
    item_sort: impl Fn(&V, &V) -> Ordering,
) -> (Vec<GroupedEdges<K, V>>, bool)
where
    K: Ord + Clone + Eq + std::hash::Hash,
{
    let mut keys: Vec<(String, K)> = grouped.keys().cloned().collect();
    keys.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| grouped[b].len().cmp(&grouped[a].len()))
            .then_with(|| a.0.cmp(&b.0))
    });

    let mut remaining = MAX_EXPLAIN_EDGES;
    let mut truncated = false;
    let mut out = Vec::with_capacity(keys.len());

    for key in keys {
        let mut edges = grouped.remove(&key).unwrap_or_default();
        edges.sort_by(&item_sort);
        let count = edges.len();
        let take = count.min(MAX_GROUP_EDGES).min(remaining);
        if take < count {
            truncated = true;
        }
        edges.truncate(take);
        remaining = remaining.saturating_sub(take);
        out.push(GroupedEdges {
            relation: key.0,
            confidence: key.1,
            count,
            edges,
        });
    }
    (out, truncated)
}

#[derive(Clone, Copy)]
struct DijkstraState {
    cost: f64,
    hops: u8,
    node: usize,
}

impl PartialEq for DijkstraState {
    fn eq(&self, other: &Self) -> bool {
        self.cost.to_bits() == other.cost.to_bits()
            && self.hops == other.hops
            && self.node == other.node
    }
}

impl Eq for DijkstraState {}

impl Ord for DijkstraState {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| other.hops.cmp(&self.hops))
            .then_with(|| other.node.cmp(&self.node))
    }
}

impl PartialOrd for DijkstraState {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub(crate) fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn is_structural_relation(relation: &str) -> bool {
    relation != REL_SIMILAR && relation != "tagged"
}

fn build_adj(ctx: &GraphContext, filter: impl Fn(&Edge) -> bool) -> Vec<Vec<AdjEdge>> {
    let mut adj = vec![Vec::new(); ctx.nodes().len()];
    for (edge_idx, e) in ctx.edges().iter().enumerate() {
        if !filter(e) {
            continue;
        }
        let (Some(&a), Some(&b)) = (ctx.index.get(&e.src_id), ctx.index.get(&e.dst_id)) else {
            continue;
        };
        if a == b {
            continue;
        }
        let confidence = EdgeConfidence::from_edge(&e.relation, e.origin);
        adj[a].push(AdjEdge {
            to: b,
            edge_idx,
            outgoing: true,
            base_cost: confidence.base_cost(),
            conf_rank: confidence.rank(),
        });
        adj[b].push(AdjEdge {
            to: a,
            edge_idx,
            outgoing: false,
            base_cost: confidence.base_cost(),
            conf_rank: confidence.rank(),
        });
    }
    adj
}

fn owner_entity_ids(repo: &Repo<'_>, actor: &Actor, ctx: &GraphContext) -> Result<HashSet<Id>> {
    let mut ids = HashSet::new();
    let Some(user) = repo.user_by_id(actor.owner_id)? else {
        return Ok(ids);
    };
    let mut candidates: HashSet<String> = HashSet::new();
    let norm_email = normalize_entity_name(&user.email);
    if !norm_email.is_empty() {
        candidates.insert(norm_email);
    }
    if let Some((local, _)) = user.email.split_once('@') {
        let norm_local = normalize_entity_name(local);
        if !norm_local.is_empty() {
            candidates.insert(norm_local.clone());
        }
        let spaced = normalize_entity_name(&local.replace(['.', '_', '-'], " "));
        if !spaced.is_empty() {
            if let Some(first) = spaced.split_whitespace().next() {
                candidates.insert(first.to_owned());
            }
            candidates.insert(spaced);
        }
    }
    if let Some(name) = user.name {
        let norm_name = normalize_entity_name(&name);
        if !norm_name.is_empty() {
            if let Some(first) = norm_name.split_whitespace().next() {
                candidates.insert(first.to_owned());
            }
            candidates.insert(norm_name);
        }
    }
    for cand in &candidates {
        // Nur eindeutige Namen; gleichnamige Entitäten findet die Schleife darunter.
        if let [entity] = repo.find_entities(actor.owner_id, cand)?.as_slice() {
            ids.insert(entity.id);
        }
    }
    for n in ctx.nodes().iter().filter(|n| n.kind == NodeKind::Entity) {
        if candidates.contains(&normalize_entity_name(&n.label)) {
            ids.insert(n.id);
        }
    }
    Ok(ids)
}

impl Service {
    /// Kürzester Pfad zwischen zwei Knoten per Dijkstra mit Hub-Penalty
    /// (Zwischenknoten mit hohem Grad verteuern den Pfad) und schwächster Kanten-Konfidenz.
    pub fn shortest_path(
        &self,
        actor: &Actor,
        src: &str,
        dst: &str,
        max_depth: Option<u8>,
    ) -> Result<ShortestPathResult> {
        let max_depth = max_depth
            .unwrap_or(DEFAULT_PATH_DEPTH)
            .clamp(1, MAX_PATH_DEPTH);
        let hidden = self.hidden(actor)?;
        self.store.read(|repo| {
            let ctx = GraphContext::load(
                repo,
                actor,
                Some(&|l, w| self.assign_groups(l, w)),
                hidden.as_ref(),
            )?;
            let src_idx = ctx.resolve_node(repo, actor, src, "src")?;
            let dst_idx = ctx.resolve_node(repo, actor, dst, "dst")?;
            let src_node = ctx.to_analysis_node(src_idx);
            let dst_node = ctx.to_analysis_node(dst_idx);

            if src_idx == dst_idx {
                return Ok(ShortestPathResult {
                    found: true,
                    src: src_node.clone(),
                    dst: dst_node,
                    max_depth,
                    hops: 0,
                    total_cost: Some(0.0),
                    weakest_confidence: None,
                    nodes: vec![src_node],
                    steps: Vec::new(),
                });
            }

            let adj = build_adj(&ctx, |_| true);
            let degrees: Vec<u32> = ctx.nodes().iter().map(|n| n.degree).collect();
            let Some(raw) = dijkstra_shortest_path(&adj, &degrees, src_idx, dst_idx, max_depth)
            else {
                return Ok(ShortestPathResult {
                    found: false,
                    src: src_node,
                    dst: dst_node,
                    max_depth,
                    hops: 0,
                    total_cost: None,
                    weakest_confidence: None,
                    nodes: Vec::new(),
                    steps: Vec::new(),
                });
            };

            let mut node_indices = Vec::with_capacity(raw.steps.len() + 1);
            node_indices.push(src_idx);
            let mut weakest: Option<EdgeConfidence> = None;
            let mut steps = Vec::with_capacity(raw.steps.len());

            for step in raw.steps {
                let e = &ctx.edges()[step.edge_idx];
                let conf = EdgeConfidence::from_edge(&e.relation, e.origin);
                weakest = Some(weakest.map_or(conf, |w| w.min(conf)));
                node_indices.push(step.to);
                steps.push(PathStep {
                    from: ctx.nodes()[step.from].id,
                    to: ctx.nodes()[step.to].id,
                    relation: e.relation.clone(),
                    direction: if step.outgoing { "out" } else { "in" }.into(),
                    confidence: conf,
                    weight: e.weight,
                    cost: round3(step.step_cost),
                });
            }

            let nodes = node_indices
                .into_iter()
                .map(|i| ctx.to_analysis_node(i))
                .collect();

            Ok(ShortestPathResult {
                found: true,
                src: src_node,
                dst: dst_node,
                max_depth,
                hops: steps.len(),
                total_cost: Some(round3(raw.total_cost)),
                weakest_confidence: weakest,
                nodes,
                steps,
            })
        })
    }

    /// Erklärt einen Knoten kompakt: Art, Titel, Themen-Cluster, Grad und Kanten
    /// gruppiert nach `relation` und `confidence`.
    pub fn explain_node(&self, actor: &Actor, id_or_name: &str) -> Result<NodeExplanation> {
        let hidden = self.hidden(actor)?;
        self.store.read(|repo| {
            let ctx = GraphContext::load(
                repo,
                actor,
                Some(&|l, w| self.assign_groups(l, w)),
                hidden.as_ref(),
            )?;
            let idx = ctx.resolve_node(repo, actor, id_or_name, "id_or_name")?;
            let node = ctx.to_analysis_node(idx);
            let target_id = node.id;

            let mut grouped: HashMap<(String, EdgeConfidence), Vec<ExplainedEdge>> = HashMap::new();
            let mut total_edges = 0usize;

            for e in ctx.edges() {
                let (other_id, direction) = if e.src_id == target_id && e.dst_id != target_id {
                    (e.dst_id, "out")
                } else if e.dst_id == target_id && e.src_id != target_id {
                    (e.src_id, "in")
                } else {
                    continue;
                };
                let Some(&other_idx) = ctx.index.get(&other_id) else {
                    continue;
                };
                total_edges += 1;
                let conf = EdgeConfidence::from_edge(&e.relation, e.origin);
                grouped
                    .entry((e.relation.clone(), conf))
                    .or_default()
                    .push(ExplainedEdge {
                        direction: direction.into(),
                        weight: e.weight,
                        node: ctx.to_analysis_node(other_idx),
                    });
            }

            let (raw_groups, truncated) = group_explained_edges(grouped, |a, b| {
                b.weight
                    .total_cmp(&a.weight)
                    .then_with(|| b.node.degree.cmp(&a.node.degree))
                    .then_with(|| a.node.label.cmp(&b.node.label))
            });
            let groups = raw_groups
                .into_iter()
                .map(|g| EdgeGroup {
                    relation: g.relation,
                    confidence: g.confidence,
                    count: g.count,
                    edges: g.edges,
                })
                .collect();

            Ok(NodeExplanation {
                node,
                total_edges,
                truncated,
                groups,
            })
        })
    }

    /// Geschichtete Nachbarschaft über strukturelle Kanten (`links_to`, `mentions`,
    /// `relation:*`; kein `similar`/`tagged`) mit Hub-Dämpfung.
    pub fn affected(
        &self,
        actor: &Actor,
        seed: &str,
        max_depth: Option<u8>,
    ) -> Result<AffectedResult> {
        let max_depth = max_depth
            .unwrap_or(DEFAULT_AFFECTED_DEPTH)
            .clamp(1, MAX_AFFECTED_DEPTH);
        let hidden = self.hidden(actor)?;
        self.store.read(|repo| {
            let ctx = GraphContext::load(
                repo,
                actor,
                Some(&|l, w| self.assign_groups(l, w)),
                hidden.as_ref(),
            )?;
            let seed_idx = ctx.resolve_node(repo, actor, seed, "seed")?;
            let seed_node = ctx.to_analysis_node(seed_idx);

            let adj = build_adj(&ctx, |e| is_structural_relation(&e.relation));
            let degrees: Vec<u32> = ctx.nodes().iter().map(|n| n.degree).collect();
            let labels: Vec<&str> = ctx.nodes().iter().map(|n| n.label.as_str()).collect();
            let id_strings: Vec<String> = ctx.nodes().iter().map(|n| n.id.to_string()).collect();
            let keys: Vec<&str> = id_strings.iter().map(String::as_str).collect();

            let raw = layered_affected(&adj, &degrees, &labels, &keys, seed_idx, max_depth);
            let mut layers = Vec::with_capacity(raw.layers.len());
            for (depth, items) in raw.layers {
                let mut nodes: Vec<AffectedNode> = items
                    .into_iter()
                    .map(|item| {
                        let e = &ctx.edges()[item.edge_idx];
                        AffectedNode {
                            node: ctx.to_analysis_node(item.node),
                            via_relation: e.relation.clone(),
                            via_direction: if item.outgoing { "out" } else { "in" }.into(),
                            confidence: EdgeConfidence::from_edge(&e.relation, e.origin),
                            via_node_id: ctx.nodes()[item.via_node].id,
                            damped: item.damped,
                        }
                    })
                    .collect();
                nodes.sort_by(|a, b| {
                    b.confidence
                        .cmp(&a.confidence)
                        .then_with(|| b.node.degree.cmp(&a.node.degree))
                        .then_with(|| a.node.label.cmp(&b.node.label))
                });
                layers.push(AffectedLayer { depth, nodes });
            }

            Ok(AffectedResult {
                seed: seed_node,
                max_depth,
                total_affected: raw.total_affected,
                truncated: raw.truncated,
                layers,
            })
        })
    }

    /// Zentrale Knoten (ohne Besitzer-Entität und Tags) sowie Cross-Topic-Brücken zwischen
    /// Louvain-Clustern.
    pub fn graph_insights(&self, actor: &Actor) -> Result<GraphInsights> {
        let hidden = self.hidden(actor)?;
        self.store.read(|repo| {
            let ctx = GraphContext::load(
                repo,
                actor,
                Some(&|l, w| self.assign_groups(l, w)),
                hidden.as_ref(),
            )?;
            let owner_ids = owner_entity_ids(repo, actor, &ctx)?;

            let mut explicit_deg = vec![0u32; ctx.nodes().len()];
            let mut non_tag_deg = vec![0u32; ctx.nodes().len()];
            for e in ctx.edges() {
                if e.relation == "tagged" {
                    continue;
                }
                let (Some(&a), Some(&b)) = (ctx.index.get(&e.src_id), ctx.index.get(&e.dst_id))
                else {
                    continue;
                };
                if ctx.nodes()[a].kind == NodeKind::Tag || ctx.nodes()[b].kind == NodeKind::Tag {
                    continue;
                }
                non_tag_deg[a] += 1;
                non_tag_deg[b] += 1;
                if is_structural_relation(&e.relation) {
                    explicit_deg[a] += 1;
                    explicit_deg[b] += 1;
                }
            }

            let mut central: Vec<(usize, u32, u32)> = ctx
                .nodes()
                .iter()
                .enumerate()
                .filter(|(i, n)| {
                    n.kind != NodeKind::Tag && !owner_ids.contains(&n.id) && non_tag_deg[*i] > 0
                })
                .map(|(i, _)| (i, explicit_deg[i], non_tag_deg[i]))
                .collect();
            central.sort_by(|a, b| {
                b.1.cmp(&a.1)
                    .then_with(|| b.2.cmp(&a.2))
                    .then_with(|| ctx.nodes()[a.0].label.cmp(&ctx.nodes()[b.0].label))
                    .then_with(|| ctx.nodes()[a.0].id.cmp(&ctx.nodes()[b.0].id))
            });
            central.truncate(MAX_CENTRAL_NODES);
            let central_nodes = central
                .into_iter()
                .map(|(i, exp, _)| CentralNode {
                    node: ctx.to_analysis_node(i),
                    explicit_degree: exp,
                })
                .collect();

            let mut seen_bridges: HashSet<(usize, usize, String)> = HashSet::new();
            let mut bridges: Vec<TopicBridge> = Vec::new();
            for e in ctx.edges() {
                if e.relation == "tagged" {
                    continue;
                }
                let (Some(&a), Some(&b)) = (ctx.index.get(&e.src_id), ctx.index.get(&e.dst_id))
                else {
                    continue;
                };
                let na = &ctx.nodes()[a];
                let nb = &ctx.nodes()[b];
                if na.kind == NodeKind::Tag
                    || nb.kind == NodeKind::Tag
                    || owner_ids.contains(&na.id)
                    || owner_ids.contains(&nb.id)
                {
                    continue;
                }
                let (Some(ca), Some(cb)) = (na.cluster, nb.cluster) else {
                    continue;
                };
                if ca == cb {
                    continue;
                }
                let pair = if a < b { (a, b) } else { (b, a) };
                if !seen_bridges.insert((pair.0, pair.1, e.relation.clone())) {
                    continue;
                }
                let (Some(c_src), Some(c_dst)) = (ctx.clusters.get(&ca), ctx.clusters.get(&cb))
                else {
                    continue;
                };
                bridges.push(TopicBridge {
                    src: ctx.to_analysis_node(a),
                    src_cluster: ClusterRef {
                        id: c_src.id,
                        label: c_src.label.clone(),
                    },
                    dst: ctx.to_analysis_node(b),
                    dst_cluster: ClusterRef {
                        id: c_dst.id,
                        label: c_dst.label.clone(),
                    },
                    relation: e.relation.clone(),
                    confidence: EdgeConfidence::from_edge(&e.relation, e.origin),
                    weight: e.weight,
                });
            }

            bridges.sort_by(|a, b| {
                b.confidence
                    .cmp(&a.confidence)
                    .then_with(|| b.weight.total_cmp(&a.weight))
                    .then_with(|| a.src.label.cmp(&b.src.label))
                    .then_with(|| a.dst.label.cmp(&b.dst.label))
            });
            bridges.truncate(MAX_BRIDGES);

            Ok(GraphInsights {
                total_nodes: ctx.nodes().len(),
                total_edges: ctx.edges().len(),
                clusters: ctx.loaded.graph.clusters,
                central_nodes,
                bridges,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blossom_domain::{EntityRef, NewKnowledge, NewNote, Scope, now};
    use blossom_store::Store;

    fn setup_actor(svc: &Service, email: &str) -> Actor {
        let owner = svc.ensure_owner(email).unwrap();
        Actor {
            owner_id: owner,
            client_id: None,
            source: Source::Agent,
            scopes: vec![
                Scope::NotesRead,
                Scope::NotesWrite,
                Scope::KnowledgeRead,
                Scope::KnowledgeWrite,
            ],
            rights: Default::default(),
        }
    }

    fn mk_note(svc: &Service, actor: &Actor, title: &str, links: &[&str], tags: &[&str]) -> Id {
        svc.create_note(
            actor,
            NewNote {
                title: title.into(),
                body_md: format!("Inhalt zu {title}"),
                tags: tags.iter().map(|t| (*t).into()).collect(),
                links: links.iter().map(|l| (*l).into()).collect(),
                ..NewNote::default()
            },
        )
        .unwrap()
        .id
    }

    #[test]
    fn confidence_derivation_rules() {
        assert_eq!(
            EdgeConfidence::from_edge(REL_SIMILAR, EdgeOrigin::System),
            EdgeConfidence::Semantic
        );
        assert_eq!(
            EdgeConfidence::from_edge(REL_LINKS_TO, EdgeOrigin::System),
            EdgeConfidence::Extracted
        );
        assert_eq!(
            EdgeConfidence::from_edge(REL_LINKS_TO, EdgeOrigin::Agent),
            EdgeConfidence::Extracted
        );
        assert_eq!(
            EdgeConfidence::from_edge("tagged", EdgeOrigin::System),
            EdgeConfidence::Extracted
        );
        assert_eq!(
            EdgeConfidence::from_edge("mentions", EdgeOrigin::System),
            EdgeConfidence::Extracted
        );
        assert_eq!(
            EdgeConfidence::from_edge("mentions", EdgeOrigin::Agent),
            EdgeConfidence::Stated
        );
        assert_eq!(
            EdgeConfidence::from_edge("works_on", EdgeOrigin::User),
            EdgeConfidence::Stated
        );
        assert_eq!(
            EdgeConfidence::from_edge("works_on", EdgeOrigin::Llm),
            EdgeConfidence::Stated
        );
        assert!(EdgeConfidence::Semantic < EdgeConfidence::Extracted);
        assert!(EdgeConfidence::Extracted < EdgeConfidence::Stated);
    }

    #[test]
    fn shortest_path_hub_penalty_picks_detour_over_hub() {
        let svc = Service::new(Store::open_in_memory().unwrap());
        let a = setup_actor(&svc, "jakob@example.com");

        // Hub ist mit 10 Knoten verbunden; direkter Weg A - Hub - B hat 2 Hops,
        // Umweg A - C - D - B hat 3 Hops über Grad-2-Knoten.
        svc.link(&a, "A", "Hub", "rel").unwrap();
        svc.link(&a, "Hub", "B", "rel").unwrap();
        for i in 0..8 {
            svc.link(&a, "Hub", &format!("Leaf{i}"), "rel").unwrap();
        }
        svc.link(&a, "A", "C", "rel").unwrap();
        svc.link(&a, "C", "D", "rel").unwrap();
        svc.link(&a, "D", "B", "rel").unwrap();

        let res = svc.shortest_path(&a, "A", "B", Some(6)).unwrap();
        assert!(res.found);
        let labels: Vec<&str> = res.nodes.iter().map(|n| n.label.as_str()).collect();
        assert_eq!(labels, vec!["A", "C", "D", "B"]);
        assert_eq!(res.hops, 3);
        assert_eq!(res.weakest_confidence, Some(EdgeConfidence::Stated));
    }

    #[test]
    fn shortest_path_reports_weakest_confidence() {
        let svc = Service::new(Store::open_in_memory().unwrap());
        let a = setup_actor(&svc, "jakob@example.com");

        let n1 = mk_note(&svc, &a, "NoteOne", &[], &[]);
        let n2 = mk_note(&svc, &a, "NoteTwo", &["Inbox/NoteOne.md"], &[]);
        // n2 --links_to(extracted)--> n1, und n2 --mentions(stated)--> Entity "Target"
        svc.link(&a, &n2.to_string(), "Target", "mentions").unwrap();
        // Noch eine similar-Kante: n1 --similar(semantic)--> n3
        let n3 = mk_note(&svc, &a, "NoteThree", &[], &[]);
        svc.store
            .write(|repo| {
                repo.insert_edge(
                    a.owner_id,
                    &Edge {
                        id: Id::new(),
                        src_kind: NodeKind::Note,
                        src_id: n1,
                        dst_kind: NodeKind::Note,
                        dst_id: n3,
                        relation: REL_SIMILAR.into(),
                        weight: 0.88,
                        origin: EdgeOrigin::System,
                        created_at: now(),
                    },
                )
            })
            .unwrap();

        // Target -> n2 (stated) -> n1 (extracted)
        let r1 = svc.shortest_path(&a, "Target", "NoteOne", None).unwrap();
        assert!(r1.found);
        assert_eq!(r1.weakest_confidence, Some(EdgeConfidence::Extracted));

        // Target -> n2 (stated) -> n1 (extracted) -> n3 (semantic)
        let r2 = svc.shortest_path(&a, "Target", "NoteThree", None).unwrap();
        assert!(r2.found);
        assert_eq!(r2.weakest_confidence, Some(EdgeConfidence::Semantic));
    }

    #[test]
    fn owner_isolation_across_actors() {
        let svc = Service::new(Store::open_in_memory().unwrap());
        let alice = setup_actor(&svc, "alice@example.com");
        let bob = setup_actor(&svc, "bob@example.com");

        let alice_note = mk_note(&svc, &alice, "GeheimAlice", &[], &["privat"]);
        svc.link(&alice, "GeheimAlice", "ProjektX", "about")
            .unwrap();
        mk_note(&svc, &bob, "BobNotiz", &[], &[]);

        assert!(matches!(
            svc.explain_node(&bob, &alice_note.to_string()),
            Err(Error::NotFound)
        ));
        assert!(matches!(
            svc.explain_node(&bob, "ProjektX"),
            Err(Error::NotFound)
        ));
        assert!(matches!(
            svc.shortest_path(&bob, "BobNotiz", "ProjektX", None),
            Err(Error::NotFound)
        ));
        assert!(matches!(
            svc.affected(&bob, "GeheimAlice", None),
            Err(Error::NotFound)
        ));
        let bob_insights = svc.graph_insights(&bob).unwrap();
        assert_eq!(bob_insights.total_nodes, 1);
        assert!(bob_insights.central_nodes.is_empty());
    }

    #[test]
    fn affected_applies_hub_damping_and_skips_similar() {
        let svc = Service::new(Store::open_in_memory().unwrap());
        let a = setup_actor(&svc, "jakob@example.com");

        // Seed -> Mid (deg 2) -> LeafA
        // Seed -> BigHub (deg 8 > 6) -> HiddenBehindHub (darf nicht mehr erreicht werden)
        // Seed --similar--> SimilarOnly (darf nicht in affected erscheinen)
        let seed = mk_note(&svc, &a, "Seed", &[], &[]);
        let _mid = mk_note(&svc, &a, "Mid", &["Inbox/Seed.md"], &[]);
        let leaf_a = mk_note(&svc, &a, "LeafA", &["Inbox/Mid.md"], &[]);
        let sim_only = mk_note(&svc, &a, "SimilarOnly", &[], &[]);

        svc.link(&a, &seed.to_string(), "BigHub", "about").unwrap();
        for i in 0..7 {
            svc.link(&a, "BigHub", &format!("HubChild{i}"), "rel")
                .unwrap();
        }
        svc.store
            .write(|repo| {
                repo.insert_edge(
                    a.owner_id,
                    &Edge {
                        id: Id::new(),
                        src_kind: NodeKind::Note,
                        src_id: seed,
                        dst_kind: NodeKind::Note,
                        dst_id: sim_only,
                        relation: REL_SIMILAR.into(),
                        weight: 0.91,
                        origin: EdgeOrigin::System,
                        created_at: now(),
                    },
                )
            })
            .unwrap();

        let res = svc.affected(&a, &seed.to_string(), Some(3)).unwrap();
        assert_eq!(res.layers.len(), 2);

        let l1: HashMap<&str, bool> = res.layers[0]
            .nodes
            .iter()
            .map(|n| (n.node.label.as_str(), n.damped))
            .collect();
        assert_eq!(l1.get("Mid"), Some(&false));
        assert_eq!(l1.get("BigHub"), Some(&true));
        assert!(!l1.contains_key("SimilarOnly"));

        let l2: Vec<&str> = res.layers[1]
            .nodes
            .iter()
            .map(|n| n.node.label.as_str())
            .collect();
        assert_eq!(l2, vec!["LeafA"]);
        let _ = leaf_a;
    }

    #[test]
    fn insights_exclude_owner_and_tags_and_find_bridges() {
        let svc = Service::new(Store::open_in_memory().unwrap());
        let a = setup_actor(&svc, "jakob@example.com");

        // Zwei getrennte Louvain-Cluster (je 4 Notizen mit starken internen similar-Kanten).
        let mut cluster_a = Vec::new();
        let mut cluster_b = Vec::new();
        for i in 0..4 {
            cluster_a.push(mk_note(&svc, &a, &format!("Rust{i}"), &[], &["common"]));
            cluster_b.push(mk_note(&svc, &a, &format!("Garden{i}"), &[], &["common"]));
        }
        svc.store
            .write(|repo| {
                for group in [&cluster_a, &cluster_b] {
                    for i in 0..group.len() {
                        for j in (i + 1)..group.len() {
                            repo.insert_edge(
                                a.owner_id,
                                &Edge {
                                    id: Id::new(),
                                    src_kind: NodeKind::Note,
                                    src_id: group[i],
                                    dst_kind: NodeKind::Note,
                                    dst_id: group[j],
                                    relation: REL_SIMILAR.into(),
                                    weight: 0.92,
                                    origin: EdgeOrigin::System,
                                    created_at: now(),
                                },
                            )?;
                        }
                    }
                }
                Ok::<_, blossom_store::StoreError>(())
            })
            .unwrap();

        // Owner-Entität "Jakob" hat viele Kanten, muss aber ausgeschlossen werden.
        for id in &cluster_a {
            svc.link(&a, &id.to_string(), "Jakob", "about").unwrap();
        }
        // Echte Konzept-Entität "Blossom" hat 3 Kanten und verbindet Cluster A & B.
        svc.link(&a, &cluster_a[0].to_string(), "Blossom", "mentions")
            .unwrap();
        svc.link(&a, &cluster_a[1].to_string(), "Blossom", "mentions")
            .unwrap();
        svc.link(&a, &cluster_b[0].to_string(), "Blossom", "mentions")
            .unwrap();

        let insights = svc.graph_insights(&a).unwrap();
        assert_eq!(insights.clusters.len(), 2);
        assert!(
            insights
                .central_nodes
                .iter()
                .all(|c| c.node.kind != NodeKind::Tag && c.node.label != "Jakob")
        );
        assert_eq!(insights.central_nodes[0].node.label, "Blossom");
        assert!(
            !insights.bridges.is_empty(),
            "expected cross-topic bridge between clusters"
        );
        assert!(
            insights
                .bridges
                .iter()
                .all(|b| b.src_cluster.id != b.dst_cluster.id)
        );
    }

    #[test]
    fn explain_node_groups_by_relation_and_confidence_and_preserves_import_source() {
        let svc = Service::new(Store::open_in_memory().unwrap());
        let agent = setup_actor(&svc, "jakob@example.com");
        let importer = Actor {
            source: Source::Import,
            ..agent.clone()
        };

        let imported = svc
            .create_note(
                &importer,
                NewNote {
                    title: "Fremde Notiz".into(),
                    body_md: "Importierter Text".into(),
                    entities: vec![EntityRef {
                        name: "Blossom".into(),
                        entity_type: Some("project".into()),
                    }],
                    ..NewNote::default()
                },
            )
            .unwrap();
        svc.add_knowledge(
            &agent,
            NewKnowledge {
                content: "Blossom nutzt SQLite.".into(),
                entities: vec![EntityRef {
                    name: "Blossom".into(),
                    entity_type: Some("project".into()),
                }],
                ..NewKnowledge::default()
            },
        )
        .unwrap();

        let exp = svc.explain_node(&agent, "Blossom").unwrap();
        assert_eq!(exp.node.kind, NodeKind::Entity);
        assert_eq!(exp.total_edges, 2);
        // Eine Kante vom Agent (stated) und eine vom Import/System (extracted).
        assert_eq!(exp.groups.len(), 2);
        let imported_edge = exp
            .groups
            .iter()
            .flat_map(|g| &g.edges)
            .find(|e| e.node.id == imported.id)
            .unwrap();
        assert_eq!(imported_edge.node.source, Some(Source::Import));

        // Knowledge-Titel-/Präfixauflösung funktioniert ebenfalls.
        let k_exp = svc.explain_node(&agent, "Blossom nutzt SQLite").unwrap();
        assert_eq!(k_exp.node.kind, NodeKind::Knowledge);

        // Ohne Leserecht -> Forbidden.
        let no_scope = Actor {
            scopes: vec![],
            ..agent
        };
        assert!(matches!(
            svc.explain_node(&no_scope, "Blossom"),
            Err(Error::Forbidden(_))
        ));
    }
}
