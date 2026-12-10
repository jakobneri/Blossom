//! `/graph` für die 3D-Ansicht, Nachbarn, Merge-Vorschläge für Entitäten (Spec §8, §10).

use std::collections::{HashMap, HashSet, VecDeque};

use blossom_domain::{
    Actor, Edge, Entity, Id, NodeKind, REL_MENTIONS, REL_SIMILAR, Scope, Timestamp,
    ValidationError, normalize_entity_name, normalize_tags, now,
};
use blossom_embed::Kind;
use blossom_store::{GraphNodeRow, Repo};
use serde::{Deserialize, Serialize};

use crate::{Error, Result, Service, require, settings};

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
    /// Kommagetrennt: notes, knowledge, entities, code, tags (Standard: notes,knowledge,entities,code)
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
    /// Themen-Cluster (Index in `Graph::clusters`). Notizen und Wissen über `similar`,
    /// übrige Knoten über das häufigste Thema ihrer Nachbarn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cluster: Option<u32>,
    /// `true`, wenn der Wissenseintrag abgelaufen ist (`valid_to <= now`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expired: Option<bool>,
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
    /// Root-Knoten (Entität aus `graph.topics.root`, sonst die mit dem Namen des
    /// Besitzers): liegt fest in der Mitte und gehört zu keinem Thema (ADR 0014).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<Id>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct GraphCluster {
    pub id: u32,
    pub size: u32,
    /// Häufigste Entität der Mitglieder, sonst das zentralste Mitglied.
    pub label: String,
    /// Thema des Besitzers (benannt nach ihm): liegt im Layout in der Mitte.
    pub center: bool,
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
        expired: r.expired.then_some(true),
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
fn finish(
    mut nodes: Vec<GraphNode>,
    edges: Vec<Edge>,
    truncated: bool,
    root: Option<Id>,
) -> (Graph, Vec<Edge>) {
    let index: HashMap<Id, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
    let mut out = Vec::new();
    let mut raw = Vec::new();
    for e in edges {
        let (Some(&a), Some(&b)) = (index.get(&e.src_id), index.get(&e.dst_id)) else {
            continue;
        };
        nodes[a].degree += 1;
        nodes[b].degree += 1;
        out.push(GraphEdge {
            src: e.src_id,
            dst: e.dst_id,
            relation: e.relation.clone(),
            weight: e.weight,
        });
        raw.push(e);
    }
    let clusters = cluster(&mut nodes, &out, root);
    (
        Graph {
            nodes,
            edges: out,
            truncated,
            clusters,
            root,
        },
        raw,
    )
}

/// Mindestgröße eines Themen-Clusters.
const MIN_CLUSTER: usize = 3;
const MAX_MOVE_ROUNDS: usize = 20;
const MAX_LEVELS: usize = 10;
/// Grundgewicht jeder `similar`-Kante nach dem Spreizen (siehe [`sharpen`]).
const BASE_WEIGHT: f64 = 0.05;
/// Gewicht einer `mentions`-Kante im Clustering: so stark wie die engste
/// Ähnlichkeit, damit von Agenten oder Jakob gesetzte Entitäten ein Thema bilden.
const MENTION_WEIGHT: f64 = 1.0;

/// Spreizt die Ähnlichkeiten auf 0..1 relativ zum Graphen. Modelle wie e5 liefern
/// für fast alle Texte 0,75 bis 0,9; ohne Spreizen sieht alles gleich ähnlich aus
/// und die Themen verschmelzen zu einem.
fn sharpen(weights: &[f64]) -> impl Fn(f64) -> f64 + use<> {
    let lo = weights.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = weights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = hi - lo;
    move |w| {
        if span < 1e-9 {
            1.0
        } else {
            let x = ((w - lo) / span).clamp(0.0, 1.0);
            BASE_WEIGHT + x * x
        }
    }
}

/// Louvain (Modularität, gewichtet), deterministisch: Knoten in fester Reihenfolge,
/// Gleichstand → kleinere Gemeinschaft. Liefert je Knoten eine Gemeinschafts-Nummer.
fn louvain(adj: &[Vec<(usize, f64)>]) -> Vec<usize> {
    let n = adj.len();
    let mut assignment: Vec<usize> = (0..n).collect();
    // Aktuelle Ebene: Gewichte zwischen Superknoten (inkl. Schleifen).
    let mut graph: Vec<HashMap<usize, f64>> = adj
        .iter()
        .map(|nb| {
            let mut m = HashMap::new();
            for &(j, w) in nb {
                *m.entry(j).or_insert(0.0) += w;
            }
            m
        })
        .collect();
    for _ in 0..MAX_LEVELS {
        let size = graph.len();
        let k: Vec<f64> = graph.iter().map(|m| m.values().sum()).collect();
        let m2: f64 = k.iter().sum();
        if m2 <= 0.0 {
            break;
        }
        let mut comm: Vec<usize> = (0..size).collect();
        let mut tot = k.clone();
        let mut moved_any = false;
        for _ in 0..MAX_MOVE_ROUNDS {
            let mut moved = false;
            for i in 0..size {
                let own = comm[i];
                tot[own] -= k[i];
                let mut to: HashMap<usize, f64> = HashMap::new();
                for (&j, &w) in &graph[i] {
                    if j != i {
                        *to.entry(comm[j]).or_insert(0.0) += w;
                    }
                }
                let gain = |c: usize, w: f64| w - tot[c] * k[i] / m2;
                let mut best = (own, gain(own, to.get(&own).copied().unwrap_or(0.0)));
                let mut cands: Vec<(usize, f64)> = to.into_iter().collect();
                cands.sort_by_key(|c| c.0);
                for (c, w) in cands {
                    let g = gain(c, w);
                    if g > best.1 + 1e-12 {
                        best = (c, g);
                    }
                }
                comm[i] = best.0;
                tot[best.0] += k[i];
                if best.0 != own {
                    moved = true;
                    moved_any = true;
                }
            }
            if !moved {
                break;
            }
        }
        if !moved_any {
            break;
        }
        // Gemeinschaften durchnummerieren und zur nächsten Ebene verdichten.
        let mut renum: HashMap<usize, usize> = HashMap::new();
        for &c in &comm {
            let next = renum.len();
            renum.entry(c).or_insert(next);
        }
        let mut next: Vec<HashMap<usize, f64>> = vec![HashMap::new(); renum.len()];
        for (i, m) in graph.iter().enumerate() {
            for (&j, &w) in m {
                *next[renum[&comm[i]]].entry(renum[&comm[j]]).or_insert(0.0) += w;
            }
        }
        for a in &mut assignment {
            *a = renum[&comm[*a]];
        }
        graph = next;
    }
    assignment
}

/// Themen-Cluster per Louvain über die (gespreizten) `similar`-Kanten und die
/// `mentions`-Kanten zu Entitäten. Setzt `cluster` an den Knoten und liefert die
/// Cluster, größte zuerst. Übrige Knoten (Tags, Notizen ohne Embedding und ohne
/// Entität) bekommen danach das häufigste Thema ihrer direkten Nachbarn.
///
/// Der Root-Knoten bleibt außen vor: Als Hub würde er sonst die Themen zusammenziehen
/// und das größte Thema nach sich benennen (ADR 0014).
fn cluster(nodes: &mut [GraphNode], edges: &[GraphEdge], root: Option<Id>) -> Vec<GraphCluster> {
    let mut index: HashMap<Id, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
    // Einträge, die den Root-Knoten erwähnen (Persönliches), bilden eine eigene Wolke
    // um ihn und nehmen nicht am Clustering der Themen teil.
    let mut own: Vec<usize> = Vec::new();
    if let Some(r) = root {
        index.remove(&r);
        let mut seen = HashSet::new();
        for e in edges
            .iter()
            .filter(|e| e.relation == REL_MENTIONS && e.dst == r)
        {
            if let Some(&i) = index.get(&e.src)
                && nodes[i].kind != NodeKind::Entity
                && seen.insert(i)
            {
                own.push(i);
            }
        }
        for i in &own {
            index.remove(&nodes[*i].id);
        }
    }
    let similar: Vec<(usize, usize, f64)> = edges
        .iter()
        .filter(|e| e.relation == REL_SIMILAR)
        .filter_map(|e| match (index.get(&e.src), index.get(&e.dst)) {
            (Some(&a), Some(&b)) if a != b => Some((a, b, e.weight)),
            _ => None,
        })
        .collect();
    let spread = sharpen(&similar.iter().map(|e| e.2).collect::<Vec<_>>());
    let mut adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); nodes.len()];
    for &(a, b, w) in &similar {
        let w = spread(w);
        adj[a].push((b, w));
        adj[b].push((a, w));
    }
    // Erwähnte Entitäten gehören zum Thema; wer dieselbe Entität erwähnt, rückt
    // zusammen, auch wenn die Texte sich kaum ähneln (ADR 0008).
    for e in edges.iter().filter(|e| e.relation == REL_MENTIONS) {
        if let (Some(&a), Some(&b)) = (index.get(&e.src), index.get(&e.dst))
            && a != b
        {
            adj[a].push((b, MENTION_WEIGHT));
            adj[b].push((a, MENTION_WEIGHT));
        }
    }
    let mut order: Vec<usize> = (0..nodes.len()).filter(|&i| !adj[i].is_empty()).collect();
    order.sort_by_key(|&i| nodes[i].id);
    // Louvain auf den Knoten mit Kanten, in fester Reihenfolge.
    let pos: HashMap<usize, usize> = order.iter().enumerate().map(|(p, &i)| (i, p)).collect();
    let local: Vec<Vec<(usize, f64)>> = order
        .iter()
        .map(|&i| {
            let mut nb: Vec<(usize, f64)> = adj[i].iter().map(|&(j, w)| (pos[&j], w)).collect();
            nb.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            nb
        })
        .collect();
    let comm = louvain(&local);
    let mut label: Vec<usize> = (0..nodes.len()).collect();
    for (p, &i) in order.iter().enumerate() {
        label[i] = comm[p];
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
    let mut clusters: Vec<GraphCluster> = groups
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
            // Kleine Themen (ein, zwei Einträge) dürfen auch nach einer einzigen
            // Erwähnung heißen; bei Gleichstand gewinnt die allgemeinere Entität.
            let members = m
                .iter()
                .filter(|&&i| nodes[i].kind != NodeKind::Entity)
                .count();
            let need = members.clamp(1, 2);
            let entity = count
                .into_iter()
                .filter(|(_, c)| *c >= need)
                .max_by(|a, b| {
                    a.1.cmp(&b.1)
                        .then(nodes[a.0].degree.cmp(&nodes[b.0].degree))
                        .then(nodes[b.0].label.cmp(&nodes[a.0].label))
                })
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
                center: false,
            }
        })
        .collect();
    // Root-Wolke: der Root-Knoten mit seinen persönlichen Einträgen, in der Mitte.
    if let Some(r) = root
        && !own.is_empty()
    {
        let id = clusters.len() as u32;
        let mut size = own.len() as u32;
        for &i in &own {
            nodes[i].cluster = Some(id);
        }
        let mut label = String::new();
        if let Some(n) = nodes.iter_mut().find(|n| n.id == r) {
            n.cluster = Some(id);
            label = n.label.clone();
            size += 1;
        }
        clusters.push(GraphCluster {
            id,
            size,
            label,
            center: true,
        });
    }
    // Übrige Knoten: häufigstes Thema der direkten Nachbarn (eine Runde, keine Ketten).
    let before: Vec<Option<u32>> = nodes.iter().map(|n| n.cluster).collect();
    let mut votes: Vec<HashMap<u32, u32>> = vec![HashMap::new(); nodes.len()];
    for e in edges.iter().filter(|e| e.relation != REL_SIMILAR) {
        if let (Some(&a), Some(&b)) = (index.get(&e.src), index.get(&e.dst)) {
            if let (None, Some(c)) = (before[a], before[b]) {
                *votes[a].entry(c).or_default() += 1;
            }
            if let (Some(c), None) = (before[a], before[b]) {
                *votes[b].entry(c).or_default() += 1;
            }
        }
    }
    for (i, v) in votes.into_iter().enumerate() {
        if let Some((c, _)) = v
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
        {
            nodes[i].cluster = Some(c);
            clusters[c as usize].size += 1;
        }
    }
    clusters
}

/// Markiert das Thema, das nach dem Besitzer heißt: voller Name, Vorname oder
/// (falls das Konto keinen Namen hat oder er nicht passt) der erste Teil der
/// E-Mail-Adresse vor `.`, `_`, `-` oder `+`.
fn mark_center(clusters: &mut [GraphCluster], name: Option<&str>, email: &str) {
    let keys = owner_names(name, email);
    if let Some(c) = clusters
        .iter_mut()
        .find(|c| keys.contains(&c.label.trim().to_lowercase()))
    {
        c.center = true;
    }
}

/// Einstellung für den Root-Knoten (Katalog, ADR 0014).
const ROOT_SETTING: &str = "graph.topics.root";

/// Namen des Besitzers in Kleinbuchstaben, wichtigster zuerst: voller Name,
/// Vorname, erster Teil der E-Mail-Adresse vor `.`, `_`, `-` oder `+`.
fn owner_names(name: Option<&str>, email: &str) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    if let Some(full) = name
        .map(|n| n.trim().to_lowercase())
        .filter(|n| !n.is_empty())
    {
        let first = full.split_whitespace().next().map(str::to_owned);
        keys.push(full);
        keys.extend(first);
    }
    let local = email.split('@').next().unwrap_or_default().to_lowercase();
    if let Some(first) = local
        .split(['.', '_', '-', '+'])
        .next()
        .filter(|s| !s.is_empty())
    {
        keys.push(first.to_owned());
    }
    keys.dedup();
    keys
}

/// Erste Entität, deren Name (ohne Groß-/Kleinschreibung) einem der Namen entspricht,
/// in der Reihenfolge der Namen.
fn find_root(nodes: &[GraphNode], names: &[String]) -> Option<Id> {
    names.iter().find_map(|name| {
        nodes
            .iter()
            .find(|n| n.kind == NodeKind::Entity && n.label.trim().to_lowercase() == *name)
            .map(|n| n.id)
    })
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

pub(crate) struct LoadedGraph {
    pub graph: Graph,
    pub edges: Vec<Edge>,
}

pub(crate) fn load_graph(repo: &Repo<'_>, actor: &Actor, q: &GraphQuery) -> Result<LoadedGraph> {
    let mut layers: HashSet<String> = comma_list(q.layers.as_deref()).into_iter().collect();
    if layers.is_empty() {
        layers = ["notes", "knowledge", "entities", "code"]
            .map(String::from)
            .into();
    }
    if let Some(bad) = layers
        .iter()
        .find(|l| !["notes", "knowledge", "entities", "tags", "code"].contains(&l.as_str()))
    {
        return Err(ValidationError::new("layers", format!("unknown layer {bad:?}")).into());
    }
    let notes_ok = layers.contains("notes") && actor.has(Scope::NotesRead);
    let knowledge_ok = layers.contains("knowledge") && actor.has(Scope::KnowledgeRead);
    let entities_ok = layers.contains("entities")
        && (actor.has(Scope::NotesRead) || actor.has(Scope::KnowledgeRead));
    let tags_ok = layers.contains("tags") && actor.has(Scope::NotesRead);
    let code_ok = layers.contains("code") && actor.has(Scope::NotesRead);
    if !(notes_ok || knowledge_ok || entities_ok || tags_ok || code_ok) {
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
            repo.graph_knowledge(actor.owner_id, q.since, now(), MAX_NODES)?
                .into_iter()
                .filter(|r| keep(&r.id))
                .map(node),
        );
    }
    if code_ok {
        nodes.extend(
            repo.graph_code_graphs(actor.owner_id, q.since, MAX_NODES)?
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
                    expired: None,
                });
            }
        }
        all_edges.extend(tag_edges(&note_tags));
    }
    let truncated = nodes.len() > limit as usize;
    nodes.truncate(limit as usize);
    let user = repo.user_by_id(actor.owner_id)?;
    let setting = settings::effective(
        repo.get_settings(actor.owner_id)?
            .as_ref()
            .map(|(t, _, _)| t.as_str()),
        ROOT_SETTING,
    );
    let root_names = match setting.as_ref().and_then(|v| v.as_str()).map(str::trim) {
        Some(name) if !name.is_empty() => vec![name.to_lowercase()],
        _ => user
            .as_ref()
            .map(|u| owner_names(u.name.as_deref(), &u.email))
            .unwrap_or_default(),
    };
    let root = find_root(&nodes, &root_names);
    let (mut graph, edges) = finish(nodes, all_edges, truncated, root);
    // Ohne Root-Knoten wie bisher: das Thema des Besitzers in die Mitte (ADR 0008).
    if root.is_none()
        && let Some(u) = &user
    {
        mark_center(&mut graph.clusters, u.name.as_deref(), &u.email);
    }
    Ok(LoadedGraph { graph, edges })
}

impl Service {
    pub fn graph(&self, actor: &Actor, q: &GraphQuery) -> Result<Graph> {
        self.store
            .read(|repo| load_graph(repo, actor, q))
            .map(|l| l.graph)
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
            let (graph, _) = finish(nodes, edges, truncated, None);
            Ok(graph)
        })
    }

    /// Mögliche Dubletten unter den Entitäten: Namens-Embedding ≥ 0,9 (mit Modell) oder
    /// ähnliche Schreibweise (Trigramme). Kein automatisches Zusammenführen (Spec §8).
    pub fn entity_suggestions(&self, actor: &Actor) -> Result<Vec<MergeSuggestion>> {
        self.compute_entity_suggestions(actor, Some(100))
    }

    pub(crate) fn compute_entity_suggestions(
        &self,
        actor: &Actor,
        limit: Option<usize>,
    ) -> Result<Vec<MergeSuggestion>> {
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
        if let Some(limit) = limit {
            out.truncate(limit);
        }
        Ok(out)
    }

    /// Löscht eine Entität (soft). Hat sie noch Verknüpfungen, ist `force` nötig;
    /// dann werden auch ihre Kanten entfernt.
    pub fn delete_entity(&self, actor: &Actor, name_or_id: &str, force: bool) -> Result<Entity> {
        require(actor, Scope::KnowledgeWrite)?;
        self.store.write(|repo| {
            let entity = match name_or_id.trim().parse::<Id>() {
                Ok(id) => repo.get_entity(actor.owner_id, id)?,
                Err(_) => repo.find_entity(
                    actor.owner_id,
                    &blossom_domain::normalize_entity_name(name_or_id),
                )?,
            }
            .ok_or(Error::NotFound)?;
            if !force {
                let linked = repo.edges_of(actor.owner_id, NodeKind::Entity, entity.id, 1)?;
                if !linked.is_empty() {
                    return Err(Error::conflict(
                        "entity still has links; pass force=true to delete it with its links",
                        Some(entity.version),
                    ));
                }
            }
            let ts = now();
            repo.delete_entity(actor.owner_id, entity.id, ts)?;
            repo.insert_audit(
                actor.owner_id,
                actor.client_id,
                "entity.delete",
                &format!("entity:{}", entity.id),
                ts,
            )?;
            Ok(entity)
        })
    }

    /// Löscht alle Entitäten ohne Verknüpfungen; mit `dry_run` werden sie nur aufgelistet.
    pub fn cleanup_orphan_entities(&self, actor: &Actor, dry_run: bool) -> Result<Vec<Entity>> {
        require(actor, Scope::KnowledgeWrite)?;
        self.store.write(|repo| {
            let (orphans, _) = repo.orphan_entities(actor.owner_id, usize::MAX >> 1)?;
            if !dry_run {
                let ts = now();
                for e in &orphans {
                    repo.delete_entity(actor.owner_id, e.id, ts)?;
                    repo.insert_audit(
                        actor.owner_id,
                        actor.client_id,
                        "entity.delete",
                        &format!("entity:{}", e.id),
                        ts,
                    )?;
                }
            }
            Ok(orphans)
        })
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
        NodeKind::Note | NodeKind::Tag | NodeKind::Code => actor.has(Scope::NotesRead),
        NodeKind::Knowledge => actor.has(Scope::KnowledgeRead),
        NodeKind::Entity => actor.has(Scope::NotesRead) || actor.has(Scope::KnowledgeRead),
    };
    if !scope_ok {
        return Ok(None);
    }
    let ts = now();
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
                expired: None,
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
                expired: k.is_expired_at(ts).then_some(true),
            }),
        NodeKind::Entity => repo.get_entity(actor.owner_id, id)?.map(|e| GraphNode {
            id,
            kind,
            label: e.name,
            detail: Some(e.entity_type),
            updated_at: Some(e.updated_at),
            degree: 0,
            cluster: None,
            expired: None,
        }),
        NodeKind::Code => repo.get_code_graph(actor.owner_id, id)?.map(|g| GraphNode {
            id,
            kind,
            label: g.name,
            detail: g.built_at_commit,
            updated_at: Some(g.updated_at),
            degree: 0,
            cluster: None,
            expired: None,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn gnode(kind: NodeKind, label: &str) -> GraphNode {
        GraphNode {
            id: Id::new(),
            kind,
            label: label.into(),
            detail: None,
            updated_at: None,
            degree: 0,
            cluster: None,
            expired: None,
        }
    }

    fn edge(a: &GraphNode, b: &GraphNode, relation: &str, weight: f64) -> GraphEdge {
        GraphEdge {
            src: a.id,
            dst: b.id,
            relation: relation.into(),
            weight,
        }
    }

    /// Wie e5 auf echten Notizen: alles ist sich ähnlich (≥ 0,8), innerhalb eines
    /// Themas nur etwas mehr. Früher wurde daraus ein einziges Thema.
    #[test]
    fn splits_topics_when_everything_is_similar() {
        let mut nodes: Vec<GraphNode> = (0..12)
            .map(|i| gnode(NodeKind::Note, &format!("N{i}")))
            .collect();
        let mut edges = Vec::new();
        for i in 0..12 {
            for j in (i + 1)..12 {
                let same = (i < 6) == (j < 6);
                let w = if same {
                    0.88 + 0.002 * ((i + j) % 5) as f64
                } else {
                    0.82
                };
                edges.push(edge(&nodes[i], &nodes[j], REL_SIMILAR, w));
            }
        }
        let tag = gnode(NodeKind::Tag, "netzwerk");
        let ent = gnode(NodeKind::Entity, "Pi");
        edges.push(edge(&nodes[7], &tag, "tagged", 1.0));
        edges.push(edge(&nodes[8], &tag, "tagged", 1.0));
        edges.push(edge(&nodes[1], &tag, "tagged", 1.0));
        edges.push(edge(&nodes[2], &ent, REL_MENTIONS, 1.0));
        nodes.push(tag);
        nodes.push(ent);
        nodes.push(gnode(NodeKind::Entity, "allein"));

        let clusters = cluster(&mut nodes, &edges, None);
        assert_eq!(clusters.len(), 2, "{clusters:?}");
        let a = nodes[0].cluster.unwrap();
        let b = nodes[6].cluster.unwrap();
        assert_ne!(a, b);
        assert!(nodes[..6].iter().all(|n| n.cluster == Some(a)));
        assert!(nodes[6..12].iter().all(|n| n.cluster == Some(b)));
        // Tag: zwei Stimmen für b, eine für a. Entität folgt ihrer Notiz.
        assert_eq!(nodes[12].cluster, Some(b));
        assert_eq!(nodes[13].cluster, Some(a));
        assert_eq!(nodes[14].cluster, None);
        assert_eq!(clusters.iter().map(|c| c.size).sum::<u32>(), 14);
    }

    /// Ein einzelner Eintrag mit eigenen Entitäten (z. B. Star Citizen) bekommt
    /// eine eigene Wolke, auch wenn er nur schwach einem großen Thema ähnelt.
    #[test]
    fn entities_form_their_own_topic() {
        let mut nodes: Vec<GraphNode> = (0..6)
            .map(|i| gnode(NodeKind::Note, &format!("N{i}")))
            .collect();
        let mut edges = Vec::new();
        for i in 0..6 {
            for j in (i + 1)..6 {
                edges.push(edge(&nodes[i], &nodes[j], REL_SIMILAR, 0.9));
            }
        }
        let k = gnode(NodeKind::Knowledge, "spielt Star Citizen");
        let mut sc = gnode(NodeKind::Entity, "Star Citizen");
        sc.degree = 3;
        let ship = gnode(NodeKind::Entity, "Drake Corsair");
        edges.push(edge(&k, &nodes[0], REL_SIMILAR, 0.8));
        edges.push(edge(&k, &sc, REL_MENTIONS, 1.0));
        edges.push(edge(&k, &ship, REL_MENTIONS, 1.0));
        nodes.extend([k, sc, ship]);

        let clusters = cluster(&mut nodes, &edges, None);
        assert_eq!(clusters.len(), 2, "{clusters:?}");
        let own = nodes[6].cluster.unwrap();
        assert_ne!(Some(own), nodes[0].cluster);
        assert_eq!(nodes[7].cluster, Some(own));
        assert_eq!(nodes[8].cluster, Some(own));
        assert_eq!(clusters[own as usize].label, "Star Citizen");
    }

    /// Der Root-Knoten bleibt außerhalb der Themen; Einträge, die ihn erwähnen, bilden
    /// eine eigene Wolke in der Mitte (ADR 0014).
    #[test]
    fn root_gets_its_own_cloud() {
        let mut nodes: Vec<GraphNode> = (0..8)
            .map(|i| gnode(NodeKind::Note, &format!("N{i}")))
            .collect();
        let me = gnode(NodeKind::Entity, "Jakob");
        let mut edges: Vec<GraphEdge> = Vec::new();
        for g in [0, 4] {
            for i in g..g + 4 {
                for j in (i + 1)..g + 4 {
                    edges.push(edge(&nodes[i], &nodes[j], REL_SIMILAR, 0.9));
                }
            }
            edges.push(edge(&nodes[g], &me, REL_MENTIONS, 1.0));
        }
        edges.push(edge(&nodes[1], &nodes[5], REL_SIMILAR, 0.5));
        let root = me.id;
        nodes.push(me);

        let names = owner_names(Some("Jakob Neri"), "x@example.org");
        assert_eq!(names, ["jakob neri", "jakob", "x"]);
        assert_eq!(find_root(&nodes, &names), Some(root));
        assert_eq!(find_root(&nodes, &["blossom".into()]), None);

        let clusters = cluster(&mut nodes, &edges, Some(root));
        assert_eq!(clusters.len(), 3, "{clusters:?}");
        let rc = clusters.iter().find(|c| c.center).expect("root cloud");
        assert_eq!(rc.label, "Jakob");
        assert_eq!(rc.size, 3);
        assert_eq!(nodes[8].cluster, Some(rc.id));
        assert_eq!(nodes[0].cluster, Some(rc.id));
        assert_eq!(nodes[4].cluster, Some(rc.id));
        assert!(clusters.iter().filter(|c| !c.center).all(|c| c.size == 3));
        assert_ne!(nodes[1].cluster, Some(rc.id));
    }

    #[test]
    fn owner_topic_is_center() {
        let c = |id, label: &str| GraphCluster {
            id,
            size: 3,
            label: label.into(),
            center: false,
        };
        let mut clusters = vec![c(0, "Blossom"), c(1, "Jakob"), c(2, "Netzwerk")];
        mark_center(&mut clusters, Some("Jakob Neri"), "x@example.org");
        assert_eq!(
            clusters.iter().map(|c| c.center).collect::<Vec<_>>(),
            [false, true, false]
        );
        // Ohne Namen im Konto: E-Mail-Adresse.
        let mut clusters = vec![c(0, "Blossom"), c(1, "Jakob")];
        mark_center(&mut clusters, None, "jakob.n@example.org");
        assert!(clusters[1].center && !clusters[0].center);
    }
}
