//! `/graph` für die 3D-Ansicht, Nachbarn, Merge-Vorschläge für Entitäten (Spec §8, §10).

use std::collections::{HashMap, HashSet, VecDeque};

use blossom_domain::{
    Actor, Edge, Entity, Id, NodeKind, REL_MENTIONS, REL_PART_OF, REL_SIMILAR, Scope, Timestamp,
    ValidationError, normalize_entity_name, normalize_tags, now,
};
use blossom_embed::Kind;
use blossom_store::{GraphNodeRow, Repo};
use serde::{Deserialize, Serialize};

use crate::{Error, Result, Service, require, settings};

const DEFAULT_NODES: u32 = 2000;
const MAX_NODES: u32 = 50_000;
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
    /// Tiefe der Themen-Hierarchie (1 = flach wie bisher, 2 oder 3 mit Unterthemen; ADR 0017)
    pub topic_depth: Option<u32>,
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
    /// Themen-Pfad von oben nach unten (Indizes in `Graph::clusters`); nur bei Unterthemen.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub topic_path: Vec<u32>,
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
    /// Oberthema (Index in `Graph::clusters`), `None` bei Wurzel-Themen (ADR 0017).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<u32>,
    /// 0 = Wurzel-Thema.
    pub level: u32,
    pub children_count: u32,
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
        topic_path: Vec::new(),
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
/// Ordnet Themennamen den Hauptgruppen-Wörtern zu (Name-Liste, Wort-Liste → Wort je Name).
pub(crate) type Assigner<'a> = &'a dyn Fn(&[String], &[String]) -> Vec<Option<String>>;

/// Hauptgruppen aus der Einstellung `graph.topics.groups` samt Zuordnung (ADR 0017).
struct Grouping<'a> {
    words: Vec<String>,
    assign: Assigner<'a>,
}

fn finish(
    mut nodes: Vec<GraphNode>,
    edges: Vec<Edge>,
    truncated: bool,
    root: Option<Id>,
    grouping: Option<&Grouping<'_>>,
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
    let clusters = cluster_with(&mut nodes, &out, root, grouping);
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
/// Gleichstand → kleinere Gemeinschaft. Liefert die Zuordnung je Knoten nach jeder Ebene
/// (fein → grob: der letzte Eintrag ist die gröbste). Leer, wenn nichts zusammenrückt.
fn louvain_levels(adj: &[Vec<(usize, f64)>]) -> Vec<Vec<usize>> {
    let mut levels: Vec<Vec<usize>> = Vec::new();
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
        levels.push(assignment.clone());
        graph = next;
    }
    levels
}

/// Themen-Cluster per Louvain über die (gespreizten) `similar`-Kanten und die
/// `mentions`-Kanten zu Entitäten. Setzt `cluster` an den Knoten und liefert die
/// Cluster, größte zuerst. Übrige Knoten (Tags, Notizen ohne Embedding und ohne
/// Entität) bekommen danach das häufigste Thema ihrer direkten Nachbarn.
///
/// Der Root-Knoten bleibt außen vor: Als Hub würde er sonst die Themen zusammenziehen
/// und das größte Thema nach sich benennen (ADR 0014).
#[cfg(test)]
fn cluster(nodes: &mut [GraphNode], edges: &[GraphEdge], root: Option<Id>) -> Vec<GraphCluster> {
    cluster_with(nodes, edges, root, None)
}

fn cluster_with(
    nodes: &mut [GraphNode],
    edges: &[GraphEdge],
    root: Option<Id>,
    grouping: Option<&Grouping<'_>>,
) -> Vec<GraphCluster> {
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
    let mut levels = louvain_levels(&local);
    let comm = levels.pop().unwrap_or_else(|| (0..local.len()).collect());
    // Feinere Ebene (eine unter der gröbsten) für abgeleitete Unterthemen.
    let fine = levels.pop();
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
    let group_members: Vec<Vec<usize>> = groups.clone();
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
                parent: None,
                level: 0,
                children_count: 0,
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
            parent: None,
            level: 0,
            children_count: 0,
        });
    }
    let root_cluster = (clusters.last().is_some_and(|c| c.center) && root.is_some())
        .then(|| clusters.len() as u32 - 1);
    // Übrige Knoten: häufigstes Thema der direkten Nachbarn (eine Runde, keine Ketten).
    let before: Vec<Option<u32>> = nodes.iter().map(|n| n.cluster).collect();
    let mut votes: Vec<HashMap<u32, u32>> = vec![HashMap::new(); nodes.len()];
    for e in edges
        .iter()
        .filter(|e| e.relation != REL_SIMILAR && e.relation != REL_PART_OF)
    {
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
    nest_topics(
        nodes,
        edges,
        &mut clusters,
        &group_members,
        fine.as_deref(),
        &order,
        root_cluster,
        &adj,
        &index,
        grouping,
    );
    clusters
}

const MAX_TOPIC_LEVEL: u32 = 2;

fn depth_of(clusters: &[GraphCluster], mut c: u32) -> u32 {
    let mut d = 0;
    while let Some(p) = clusters[c as usize].parent {
        d += 1;
        c = p;
        if d > 8 {
            break;
        }
    }
    d
}

/// Themen-Hierarchie (ADR 0017): erst explizite `part_of`-Kanten zwischen Entitäten
/// (Thema der Kind-Entität wird Unterthema des Themas der Eltern-Entität), dann
/// abgeleitete Unterthemen aus der feineren Louvain-Ebene für Themen ohne explizite Kinder.
/// `node.cluster` bleibt das Wurzel-Thema; `topic_path` hält den ganzen Pfad.
#[allow(clippy::too_many_arguments)]
fn nest_topics(
    nodes: &mut [GraphNode],
    edges: &[GraphEdge],
    clusters: &mut Vec<GraphCluster>,
    groups: &[Vec<usize>],
    fine: Option<&[usize]>,
    order: &[usize],
    root_cluster: Option<u32>,
    adj: &[Vec<(usize, f64)>],
    index: &HashMap<Id, usize>,
    grouping: Option<&Grouping<'_>>,
) {
    let top_of_node: Vec<Option<u32>> = nodes.iter().map(|n| n.cluster).collect();
    // Der „eigene“ (tiefste) Cluster je Knoten; startet als Wurzel-Cluster.
    let mut own: Vec<Option<u32>> = top_of_node.clone();
    // 0. Ein Oberthema ohne eigene Einträge (z. B. „Gaming“, nur als Entität angelegt) hat
    // noch keine Wolke: es bekommt eine, sobald mindestens ein Kind-Thema darunter hängt.
    let mut top_of_node = top_of_node;
    let mut ordered: Vec<(Id, Id)> = edges
        .iter()
        .filter(|e| e.relation == REL_PART_OF)
        .map(|e| (e.src, e.dst))
        .collect();
    ordered.sort();
    for (a, b) in &ordered {
        let (Some(&ia), Some(&ib)) = (index.get(a), index.get(b)) else {
            continue;
        };
        if top_of_node[ib].is_none()
            && nodes[ib].kind == NodeKind::Entity
            && top_of_node[ia].is_some_and(|c| Some(c) != root_cluster)
        {
            let id = clusters.len() as u32;
            clusters.push(GraphCluster {
                id,
                size: 1,
                label: nodes[ib].label.clone(),
                center: false,
                parent: None,
                level: 0,
                children_count: 0,
            });
            nodes[ib].cluster = Some(id);
            top_of_node[ib] = Some(id);
            own[ib] = Some(id);
        }
    }
    // 1. Explizit.
    let mut links: Vec<(Id, Id)> = edges
        .iter()
        .filter(|e| e.relation == REL_PART_OF)
        .map(|e| (e.src, e.dst))
        .collect();
    links.sort();
    let mut has_explicit = HashSet::new();
    for (a, b) in links {
        let (Some(&ia), Some(&ib)) = (index.get(&a), index.get(&b)) else {
            continue;
        };
        let (Some(ca), Some(cb)) = (top_of_node[ia], top_of_node[ib]) else {
            continue;
        };
        if ca == cb || Some(ca) == root_cluster || Some(cb) == root_cluster {
            continue;
        }
        if clusters[ca as usize].parent.is_some() {
            continue;
        }
        // Zyklus: ca darf kein Vorfahre von cb sein.
        let mut up = Some(cb);
        let mut cyc = false;
        while let Some(c) = up {
            if c == ca {
                cyc = true;
                break;
            }
            up = clusters[c as usize].parent;
        }
        let height = (0..clusters.len() as u32)
            .filter(|&x| {
                let mut u = Some(x);
                while let Some(c) = u {
                    if c == ca {
                        return true;
                    }
                    u = clusters[c as usize].parent;
                }
                false
            })
            .map(|x| depth_of(clusters, x) - depth_of(clusters, ca))
            .max()
            .unwrap_or(0);
        if cyc || depth_of(clusters, cb) + 1 + height > MAX_TOPIC_LEVEL {
            continue;
        }
        clusters[ca as usize].parent = Some(cb);
        let add = clusters[ca as usize].size;
        let mut up = Some(cb);
        while let Some(c) = up {
            clusters[c as usize].size += add;
            up = clusters[c as usize].parent;
        }
        has_explicit.insert(cb);
    }
    // 2. Abgeleitet: Unterthemen aus der feineren Ebene.
    if let Some(fine) = fine {
        let pos: HashMap<usize, usize> = order.iter().enumerate().map(|(p, &i)| (i, p)).collect();
        let mut mentioned: HashMap<usize, Vec<usize>> = HashMap::new();
        for e in edges.iter().filter(|e| e.relation == REL_MENTIONS) {
            if let (Some(&a), Some(&b)) = (index.get(&e.src), index.get(&e.dst)) {
                mentioned.entry(a).or_default().push(b);
            }
        }
        let mut taken: HashSet<String> = clusters.iter().map(|c| c.label.clone()).collect();
        for (top, members) in groups.iter().enumerate() {
            let top = top as u32;
            if has_explicit.contains(&top) || depth_of(clusters, top) + 1 > MAX_TOPIC_LEVEL {
                continue;
            }
            let mut sub: HashMap<usize, Vec<usize>> = HashMap::new();
            for &i in members {
                sub.entry(fine[pos[&i]]).or_default().push(i);
            }
            let mut subs: Vec<Vec<usize>> = sub
                .into_values()
                .filter(|m| m.len() >= MIN_CLUSTER)
                .collect();
            if subs.len() < 2 {
                continue;
            }
            subs.sort_by(|a, b| {
                b.len()
                    .cmp(&a.len())
                    .then_with(|| nodes[a[0]].id.cmp(&nodes[b[0]].id))
            });
            let level = depth_of(clusters, top) + 1;
            for m in subs {
                let id = clusters.len() as u32;
                let central = m
                    .iter()
                    .copied()
                    .max_by(|&a, &b| {
                        let wa: f64 = adj[a].iter().map(|x| x.1).sum();
                        let wb: f64 = adj[b].iter().map(|x| x.1).sum();
                        wa.total_cmp(&wb).then(nodes[b].id.cmp(&nodes[a].id))
                    })
                    .unwrap_or(m[0]);
                for &i in &m {
                    own[i] = Some(id);
                }
                // Name: häufigste Entität der Einträge (kurz, beschreibt die Gruppe), die nicht
                // schon das Oberthema heißt oder ein Geschwister benennt; sonst Notiztitel.
                let mut count: HashMap<usize, usize> = HashMap::new();
                for &i in &m {
                    for &e in mentioned.get(&i).into_iter().flatten() {
                        *count.entry(e).or_default() += 1;
                    }
                }
                let parent_label = clusters[top as usize].label.to_lowercase();
                let entity = count
                    .into_iter()
                    .filter(|&(e, c)| {
                        c >= 2.min(m.len())
                            && nodes[e].label.to_lowercase() != parent_label
                            && !taken.contains(&nodes[e].label)
                    })
                    .max_by(|a, b| {
                        a.1.cmp(&b.1)
                            .then(nodes[b.0].degree.cmp(&nodes[a.0].degree))
                            .then(nodes[b.0].label.cmp(&nodes[a.0].label))
                    })
                    .map(|(e, _)| nodes[e].label.clone());
                let label = entity.unwrap_or_else(|| nodes[central].label.clone());
                taken.insert(label.clone());
                clusters.push(GraphCluster {
                    id,
                    size: m.len() as u32,
                    label,
                    center: false,
                    parent: Some(top),
                    level,
                    children_count: 0,
                });
            }
        }
    }
    // 2b. Ähnliche Wurzel-Themen unter eine Überschrift (zweiter Louvain-Lauf über den
    // Themen-Graph, ADR 0017). Explizite Zuordnungen bleiben unangetastet.
    let degs: Vec<u32> = nodes.iter().map(|n| n.degree).collect();
    match grouping {
        Some(g) if !g.words.is_empty() => group_by_words(clusters, g, root_cluster),
        _ => group_similar_topics(edges, clusters, &top_of_node, &degs, index, root_cluster),
    }
    // 3. Ebenen, Kinderzahl, Pfade, Wurzel-Cluster je Knoten.
    for c in 0..clusters.len() as u32 {
        clusters[c as usize].level = depth_of(clusters, c);
    }
    for c in 0..clusters.len() {
        if let Some(p) = clusters[c].parent {
            clusters[p as usize].children_count += 1;
        }
    }
    for (i, n) in nodes.iter_mut().enumerate() {
        let Some(mut c) = own[i] else { continue };
        let mut path = vec![c];
        while let Some(p) = clusters[c as usize].parent {
            path.push(p);
            c = p;
        }
        path.reverse();
        n.cluster = Some(path[0]);
        if path.len() > 1 {
            n.topic_path = path;
        }
    }
}

/// Mindest-Ähnlichkeit, ab der eine `similar`-Kante im Graph erscheint und ins Clustering eingeht.
const GRAPH_MIN_SIMILAR: f64 = 0.82;

/// Gewicht der `similar`-Kanten zwischen Themen im Themen-Graph (explizite Kanten zählen 1).
const SIMILAR_TOPIC_WEIGHT: f64 = 0.15;

fn root_of(clusters: &[GraphCluster], mut c: u32) -> u32 {
    while let Some(p) = clusters[c as usize].parent {
        c = p;
    }
    c
}

/// Fasst Wurzel-Themen, die stark miteinander verbunden sind, unter einem neuen Oberthema
/// zusammen. Die Stärke ist die Kantensumme zwischen zwei Themen, geteilt durch √(Größe·Größe).
/// Das Oberthema heißt vorläufig nach seinen zwei größten Kindern („A · B“). Der Root-Cluster, Themen mit Unterbau
/// tiefer als eine Ebene und Gruppen, die fast alles schlucken würden, bleiben außen vor.
fn group_similar_topics(
    edges: &[GraphEdge],
    clusters: &mut Vec<GraphCluster>,
    top_of_node: &[Option<u32>],
    nodes_deg: &[u32],
    index: &HashMap<Id, usize>,
    root_cluster: Option<u32>,
) {
    let height = |clusters: &[GraphCluster], c: u32| -> u32 {
        (0..clusters.len() as u32)
            .filter(|&x| root_of(clusters, x) == c)
            .map(|x| depth_of(clusters, x))
            .max()
            .unwrap_or(0)
    };
    let cands: Vec<u32> = (0..clusters.len() as u32)
        .filter(|&c| {
            clusters[c as usize].parent.is_none()
                && Some(c) != root_cluster
                && !clusters[c as usize].center
                && height(clusters, c) <= 1
        })
        .collect();
    if cands.len() < 3 {
        return;
    }
    let pos: HashMap<u32, usize> = cands.iter().enumerate().map(|(i, &c)| (c, i)).collect();
    let mut sum: HashMap<(usize, usize), f64> = HashMap::new();
    for e in edges {
        let (Some(&a), Some(&b)) = (index.get(&e.src), index.get(&e.dst)) else {
            continue;
        };
        let (Some(ca), Some(cb)) = (top_of_node[a], top_of_node[b]) else {
            continue;
        };
        let (Some(&pa), Some(&pb)) = (
            pos.get(&root_of(clusters, ca)),
            pos.get(&root_of(clusters, cb)),
        ) else {
            continue;
        };
        if pa == pb {
            continue;
        }
        // Hubs (Übersichtsnotizen, die auf alles verlinken) verbinden Themen nicht
        // inhaltlich: Kantengewicht durch √(Grad·Grad) teilen.
        let hub = ((nodes_deg[a].max(1) * nodes_deg[b].max(1)) as f64).sqrt();
        let w = if e.relation == REL_SIMILAR {
            SIMILAR_TOPIC_WEIGHT * e.weight
        } else {
            1.0
        } / hub;
        *sum.entry((pa.min(pb), pa.max(pb))).or_default() += w;
    }
    // Je Thema nur die zwei stärksten Verbindungen behalten, sonst verschmilzt alles.
    let mut pairs: Vec<(usize, usize, f64)> = sum
        .iter()
        .map(|(&(a, b), &w)| {
            let norm = (clusters[cands[a] as usize].size.max(1) as f64
                * clusters[cands[b] as usize].size.max(1) as f64)
                .sqrt();
            (a, b, w / norm)
        })
        .collect();
    pairs.sort_by(|x, y| y.2.total_cmp(&x.2).then(x.0.cmp(&y.0)).then(x.1.cmp(&y.1)));
    // Zu schwache Verbindungen (unter der Hälfte des Medians) bleiben unberücksichtigt:
    // Themen ohne echte Nähe (z. B. ein Auto) bleiben allein.
    if !pairs.is_empty() {
        let mut ws: Vec<f64> = pairs.iter().map(|p| p.2).collect();
        ws.sort_by(f64::total_cmp);
        let floor = ws[ws.len() / 2] * 0.5;
        pairs.retain(|p| p.2 >= floor);
    }
    let mut used = vec![0u8; cands.len()];
    let mut adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); cands.len()];
    for (a, b, w) in pairs {
        if used[a] >= 2 || used[b] >= 2 {
            continue;
        }
        used[a] += 1;
        used[b] += 1;
        adj[a].push((b, w));
        adj[b].push((a, w));
    }
    for nb in &mut adj {
        nb.sort_by(|x, y| x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)));
    }
    let Some(comm) = louvain_levels(&adj).pop() else {
        return;
    };
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, &g) in comm.iter().enumerate() {
        groups.entry(g).or_default().push(i);
    }
    let mut groups: Vec<Vec<usize>> = groups.into_values().filter(|g| g.len() >= 2).collect();
    groups.sort_by_key(|g| g[0]);
    let max_group = (cands.len() / 2).max(2);
    for g in groups.into_iter().filter(|g| g.len() <= max_group) {
        let id = clusters.len() as u32;
        let size: u32 = g.iter().map(|&i| clusters[cands[i] as usize].size).sum();
        // Platzhalter-Name aus den zwei größten Kindern; ein Agent kann per `part_of`
        // ein benanntes Oberthema darüber setzen (ADR 0017).
        let mut kids: Vec<&GraphCluster> =
            g.iter().map(|&i| &clusters[cands[i] as usize]).collect();
        kids.sort_by(|a, b| b.size.cmp(&a.size).then(a.id.cmp(&b.id)));
        let label = kids
            .iter()
            .take(2)
            .map(|c| c.label.as_str())
            .collect::<Vec<_>>()
            .join(" · ");
        clusters.push(GraphCluster {
            id,
            size,
            label,
            center: false,
            parent: None,
            level: 0,
            children_count: 0,
        });
        for &i in &g {
            clusters[cands[i] as usize].parent = Some(id);
        }
    }
}

/// Hauptgruppen nach Wortliste: Jedes Wurzel-Thema kommt unter das semantisch nächste Wort.
/// Gibt es schon ein Wurzel-Thema mit diesem Namen (z. B. per `part_of` vom Agenten), wird es
/// zum Oberthema, sonst entsteht eins. Themen ohne passendes Wort bleiben einzeln.
fn group_by_words(clusters: &mut Vec<GraphCluster>, g: &Grouping<'_>, root_cluster: Option<u32>) {
    let height = |clusters: &[GraphCluster], c: u32| -> u32 {
        (0..clusters.len() as u32)
            .filter(|&x| root_of(clusters, x) == c)
            .map(|x| depth_of(clusters, x))
            .max()
            .unwrap_or(0)
    };
    let cands: Vec<u32> = (0..clusters.len() as u32)
        .filter(|&c| {
            clusters[c as usize].parent.is_none()
                && Some(c) != root_cluster
                && !clusters[c as usize].center
                && height(clusters, c) <= 1
        })
        .collect();
    let labels: Vec<String> = cands
        .iter()
        .map(|&c| clusters[c as usize].label.clone())
        .collect();
    let assigned = (g.assign)(&labels, &g.words);
    // Ein Thema, das selbst eines der Wörter heißt (z. B. „Projekte“ per `part_of`), ist
    // schon ein Oberthema und wandert nicht unter ein anderes Wort (z. B. „Gaming“).
    let is_word = |c: u32| {
        g.words
            .iter()
            .any(|w| clusters[c as usize].label.eq_ignore_ascii_case(w))
    };
    let word_parents: HashSet<u32> = cands.iter().copied().filter(|&c| is_word(c)).collect();
    for word in &g.words {
        let members: Vec<u32> = cands
            .iter()
            .zip(&assigned)
            .filter(|(c, a)| a.as_deref() == Some(word.as_str()) && !word_parents.contains(c))
            .map(|(&c, _)| c)
            .collect();
        let existing = cands
            .iter()
            .copied()
            .find(|&c| clusters[c as usize].label.eq_ignore_ascii_case(word));
        let parent = match existing {
            Some(p) => p,
            None if members.len() >= 2 => {
                let id = clusters.len() as u32;
                clusters.push(GraphCluster {
                    id,
                    size: 0,
                    label: word.clone(),
                    center: false,
                    parent: None,
                    level: 0,
                    children_count: 0,
                });
                id
            }
            None => continue,
        };
        for c in members {
            if c == parent || clusters[c as usize].parent.is_some() {
                continue;
            }
            // Wurzel-Thema mit tieferem Unterbau passt nicht mehr unter das Wort.
            if height(clusters, c) + 1 + depth_of(clusters, parent) > MAX_TOPIC_LEVEL {
                continue;
            }
            clusters[c as usize].parent = Some(parent);
            clusters[parent as usize].size += clusters[c as usize].size;
        }
    }
}

/// Kürzt die Hierarchie auf `depth` Ebenen (≥ 1) und nummeriert die Cluster neu.
fn limit_depth(graph: &mut Graph, depth: u32) {
    if graph.clusters.iter().all(|c| c.level < depth) {
        return;
    }
    let mut remap: HashMap<u32, u32> = HashMap::new();
    let mut kept: Vec<GraphCluster> = Vec::new();
    for c in &graph.clusters {
        if c.level < depth {
            remap.insert(c.id, kept.len() as u32);
            kept.push(c.clone());
        }
    }
    for c in &mut kept {
        c.id = remap[&c.id];
        c.parent = c.parent.and_then(|p| remap.get(&p).copied());
        c.children_count = 0;
    }
    let parents: Vec<u32> = kept.iter().filter_map(|c| c.parent).collect();
    for p in parents {
        kept[p as usize].children_count += 1;
    }
    for n in &mut graph.nodes {
        n.cluster = n.cluster.and_then(|c| remap.get(&c).copied());
        n.topic_path = n
            .topic_path
            .iter()
            .filter_map(|c| remap.get(c).copied())
            .collect();
        if n.topic_path.len() < 2 {
            n.topic_path.clear();
        }
    }
    graph.clusters = kept;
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
const GROUPS_SETTING: &str = "graph.topics.groups";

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

pub(crate) fn load_graph(
    repo: &Repo<'_>,
    actor: &Actor,
    q: &GraphQuery,
    assign: Option<Assigner<'_>>,
) -> Result<LoadedGraph> {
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
    // Das Embedding-Modell liefert für fast alle Textpaare 0,7 bis 1,0: schwache
    // `similar`-Kanten verbinden dann beliebige Themen und verwischen die Wolken.
    let mut all_edges = edges;
    all_edges.retain(|e| e.relation != REL_SIMILAR || e.weight >= GRAPH_MIN_SIMILAR);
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
                    topic_path: Vec::new(),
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
    let words: Vec<String> = settings::effective(
        repo.get_settings(actor.owner_id)?
            .as_ref()
            .map(|(t, _, _)| t.as_str()),
        GROUPS_SETTING,
    )
    .and_then(|v| v.as_str().map(|s| comma_list(Some(s))))
    .unwrap_or_default();
    let grouping = assign.map(|assign| Grouping { words, assign });
    let (mut graph, edges) = finish(nodes, all_edges, truncated, root, grouping.as_ref());
    limit_depth(&mut graph, q.topic_depth.unwrap_or(1).clamp(1, 3));
    // Ohne Root-Knoten wie bisher: das Thema des Besitzers in die Mitte (ADR 0008).
    if root.is_none()
        && let Some(u) = &user
    {
        mark_center(&mut graph.clusters, u.name.as_deref(), &u.email);
    }
    Ok(LoadedGraph { graph, edges })
}

/// Mindest-Ähnlichkeit und Abstand zum zweitbesten Wort für eine Zuordnung.
const GROUP_MIN_SIMILARITY: f32 = 0.8;
const GROUP_MIN_MARGIN: f32 = 0.015;

impl Service {
    /// Themenname → semantisch nächstes Hauptgruppen-Wort (oder `None`). Ergebnisse werden
    /// je (Name, Wortliste) gemerkt, das Embedding-Modell lädt also nur für neue Namen.
    pub(crate) fn assign_groups(&self, labels: &[String], words: &[String]) -> Vec<Option<String>> {
        let key_words = words.join(",");
        let mut out: Vec<Option<String>> = vec![None; labels.len()];
        let mut missing: Vec<usize> = Vec::new();
        {
            let cache = self.group_cache.lock().unwrap_or_else(|e| e.into_inner());
            for (i, l) in labels.iter().enumerate() {
                match cache.get(&(l.clone(), key_words.clone())) {
                    Some(v) => out[i] = v.clone(),
                    None => missing.push(i),
                }
            }
        }
        if missing.is_empty() || words.is_empty() {
            return out;
        }
        let Some(model) = self.embed.as_ref() else {
            return out;
        };
        let mut texts: Vec<&str> = words.iter().map(String::as_str).collect();
        texts.extend(missing.iter().map(|&i| labels[i].as_str()));
        let Ok(vecs) = model.embed(&texts, Kind::Query) else {
            return out;
        };
        let (wv, lv) = vecs.split_at(words.len());
        let mut cache = self.group_cache.lock().unwrap_or_else(|e| e.into_inner());
        for (k, &i) in missing.iter().enumerate() {
            let mut scores: Vec<(usize, f32)> = wv
                .iter()
                .enumerate()
                .map(|(j, w)| (j, w.iter().zip(&lv[k]).map(|(a, b)| a * b).sum()))
                .collect();
            scores.sort_by(|a, b| b.1.total_cmp(&a.1));
            let best = scores[0];
            let second = scores.get(1).map_or(0.0, |s| s.1);
            let pick = (best.1 >= GROUP_MIN_SIMILARITY && best.1 - second >= GROUP_MIN_MARGIN)
                .then(|| words[best.0].clone());
            cache.insert((labels[i].clone(), key_words.clone()), pick.clone());
            out[i] = pick;
        }
        out
    }

    pub fn graph(&self, actor: &Actor, q: &GraphQuery) -> Result<Graph> {
        crate::require_right(actor, blossom_domain::Right::Read)?;
        let hidden = self.hidden(actor)?;
        let mut graph = self
            .store
            .read(|repo| load_graph(repo, actor, q, Some(&|l, w| self.assign_groups(l, w))))
            .map(|l| l.graph)?;
        if let Some(h) = &hidden {
            // Unsichtbare Knoten und ihre Kanten gibt es für den Agenten nicht.
            let gone: std::collections::HashSet<Id> = graph
                .nodes
                .iter()
                .filter(|n| h.node(n.kind, n.id))
                .map(|n| n.id)
                .collect();
            graph.nodes.retain(|n| !gone.contains(&n.id));
            graph
                .edges
                .retain(|e| !gone.contains(&e.src) && !gone.contains(&e.dst));
        }
        Ok(graph)
    }

    /// Nachbarschaft eines Knotens bis `depth` Schritte (1 bis 3), ohne Tags.
    pub fn neighbors(&self, actor: &Actor, kind: NodeKind, id: Id, depth: u8) -> Result<Graph> {
        crate::require_right(actor, blossom_domain::Right::Read)?;
        if kind == NodeKind::Tag {
            return Err(ValidationError::new("kind", "tags have no neighbors view").into());
        }
        let depth = depth.clamp(1, 3);
        let hidden = self.hidden(actor)?;
        self.store.read(|repo| {
            if repo.node_kind_of(actor.owner_id, id)? != Some(kind) {
                return Err(Error::NotFound);
            }
            if hidden.as_ref().is_some_and(|h| h.node(kind, id)) {
                return Err(Error::NotFound);
            }
            let mut edges = repo.all_edges(actor.owner_id)?;
            if let Some(h) = &hidden {
                edges.retain(|e| !h.node(e.src_kind, e.src_id) && !h.node(e.dst_kind, e.dst_id));
            }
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
            let (graph, _) = finish(nodes, edges, truncated, None, None);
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
        let hidden = self.hidden(actor)?;
        let entities: Vec<Entity> = self.store.read(|repo| {
            repo.graph_entities(actor.owner_id, MAX_SUGGEST_ENTITIES as u32)?
                .into_iter()
                .filter(|r| !hidden.as_ref().is_some_and(|h| h.topic(r.id)))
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
        crate::require_right(actor, blossom_domain::Right::Delete)?;
        let hidden = self.hidden(actor)?;
        self.store.write(|repo| {
            let entity = match name_or_id.trim().parse::<Id>() {
                Ok(id) => repo.get_entity(actor.owner_id, id)?,
                Err(_) => crate::graph::entity_by_name(repo, actor, name_or_id)?,
            }
            .ok_or(Error::NotFound)?;
            if hidden.as_ref().is_some_and(|h| h.topic(entity.id)) {
                return Err(Error::NotFound);
            }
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
        crate::require_right(actor, blossom_domain::Right::Delete)?;
        let hidden = self.hidden(actor)?;
        self.store.write(|repo| {
            let (mut orphans, _) = repo.orphan_entities(actor.owner_id, usize::MAX >> 1)?;
            orphans.retain(|e| !hidden.as_ref().is_some_and(|h| h.topic(e.id)));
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
        let hidden = self.hidden(actor)?;
        if hidden
            .as_ref()
            .is_some_and(|h| h.topic(from) || h.topic(into))
        {
            return Err(Error::NotFound);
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
                topic_path: Vec::new(),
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
                topic_path: Vec::new(),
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
            topic_path: Vec::new(),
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
            topic_path: Vec::new(),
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
            topic_path: Vec::new(),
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

    /// Explizite `part_of`-Kanten machen aus Themen Unterthemen (ADR 0017).
    #[test]
    fn part_of_nests_topics() {
        let mut nodes: Vec<GraphNode> = (0..12)
            .map(|i| gnode(NodeKind::Note, &format!("N{i}")))
            .collect();
        let ents: Vec<GraphNode> = ["Minecraft", "Star Citizen", "Gaming"]
            .iter()
            .map(|n| gnode(NodeKind::Entity, n))
            .collect();
        let mut edges: Vec<GraphEdge> = Vec::new();
        for (k, g) in [0usize, 4, 8].into_iter().enumerate() {
            for i in g..g + 4 {
                for j in (i + 1)..g + 4 {
                    edges.push(edge(&nodes[i], &nodes[j], REL_SIMILAR, 0.9));
                }
                edges.push(edge(&nodes[i], &ents[k], REL_MENTIONS, 1.0));
            }
        }
        edges.push(edge(&ents[0], &ents[2], REL_PART_OF, 1.0));
        edges.push(edge(&ents[1], &ents[2], REL_PART_OF, 1.0));
        nodes.extend(ents);
        let clusters = &mut cluster(&mut nodes, &edges, None);
        let gaming = nodes[14].cluster.unwrap();
        assert_eq!(clusters[gaming as usize].label, "Gaming");
        assert_eq!(clusters[gaming as usize].level, 0);
        assert_eq!(clusters[gaming as usize].children_count, 2);
        assert_eq!(nodes[0].cluster, Some(gaming));
        assert_eq!(nodes[0].topic_path.len(), 2);
        assert_eq!(nodes[0].topic_path[0], gaming);
        let mc = nodes[0].topic_path[1];
        assert_eq!(clusters[mc as usize].label, "Minecraft");
        assert_eq!(clusters[mc as usize].parent, Some(gaming));
        // Flache Ansicht: nur noch das Wurzel-Thema.
        let mut g = Graph {
            nodes: nodes.clone(),
            clusters: clusters.clone(),
            ..Graph::default()
        };
        limit_depth(&mut g, 1);
        assert_eq!(g.clusters.len(), 1);
        assert!(g.nodes[0].topic_path.is_empty());
        assert_eq!(g.nodes[0].cluster, Some(0));
    }

    /// Ein Oberthema, das nur als Entität existiert (ohne Einträge), bekommt eine Wolke.
    #[test]
    fn part_of_parent_without_notes_gets_cloud() {
        let mut nodes: Vec<GraphNode> = (0..8)
            .map(|i| gnode(NodeKind::Note, &format!("N{i}")))
            .collect();
        let ents: Vec<GraphNode> = ["Minecraft", "Star Citizen", "Gaming"]
            .iter()
            .map(|n| gnode(NodeKind::Entity, n))
            .collect();
        let mut edges: Vec<GraphEdge> = Vec::new();
        for (k, g) in [0usize, 4].into_iter().enumerate() {
            for i in g..g + 4 {
                for j in (i + 1)..g + 4 {
                    edges.push(edge(&nodes[i], &nodes[j], REL_SIMILAR, 0.9));
                }
                edges.push(edge(&nodes[i], &ents[k], REL_MENTIONS, 1.0));
            }
        }
        edges.push(edge(&ents[0], &ents[2], REL_PART_OF, 1.0));
        edges.push(edge(&ents[1], &ents[2], REL_PART_OF, 1.0));
        nodes.extend(ents);
        let clusters = cluster(&mut nodes, &edges, None);
        let gaming = nodes[10].cluster.unwrap();
        assert_eq!(clusters[gaming as usize].label, "Gaming");
        assert_eq!(clusters[gaming as usize].children_count, 2);
        assert_eq!(nodes[0].cluster, Some(gaming));
        assert_eq!(nodes[4].topic_path.len(), 2);
    }

    /// Stark verbundene Themen werden automatisch unter ein Oberthema gestellt.
    #[test]
    fn similar_topics_are_grouped() {
        let mut nodes: Vec<GraphNode> = (0..16)
            .map(|i| gnode(NodeKind::Note, &format!("N{i}")))
            .collect();
        let mut edges: Vec<GraphEdge> = Vec::new();
        for g in [0usize, 4, 8, 12] {
            for i in g..g + 4 {
                for j in (i + 1)..g + 4 {
                    edges.push(edge(&nodes[i], &nodes[j], REL_SIMILAR, 0.9));
                }
            }
        }
        // Gruppen 0+1 und 2+3 sind untereinander verlinkt, sonst nichts.
        for (a, b) in [(0usize, 4usize), (1, 5), (2, 6), (8, 12), (9, 13), (10, 14)] {
            edges.push(edge(&nodes[a], &nodes[b], "links_to", 1.0));
        }
        let ents: Vec<GraphNode> = ["A", "B", "C", "D"]
            .iter()
            .map(|n| gnode(NodeKind::Entity, n))
            .collect();
        for (k, g) in [0usize, 4, 8, 12].into_iter().enumerate() {
            for n in &nodes[g..g + 4] {
                edges.push(edge(n, &ents[k], REL_MENTIONS, 1.0));
            }
        }
        nodes.extend(ents);
        let clusters = cluster(&mut nodes, &edges, None);
        let parents: Vec<_> = clusters.iter().filter(|c| c.children_count > 0).collect();
        assert_eq!(parents.len(), 2, "{clusters:?}");
        assert!(
            parents
                .iter()
                .all(|c| c.children_count == 2 && c.level == 0)
        );
        assert_eq!(nodes[0].topic_path.len(), 2);
        assert_eq!(nodes[0].cluster, nodes[4].cluster);
        assert_ne!(nodes[0].cluster, nodes[8].cluster);
    }

    /// Hauptgruppen aus der Wortliste: zugeordnete Themen kommen unter ein Oberthema mit dem Wort.
    #[test]
    fn groups_topics_by_words() {
        let mut nodes: Vec<GraphNode> = (0..12)
            .map(|i| gnode(NodeKind::Note, &format!("N{i}")))
            .collect();
        let ents: Vec<GraphNode> = ["A", "B", "C"]
            .iter()
            .map(|n| gnode(NodeKind::Entity, n))
            .collect();
        let mut edges: Vec<GraphEdge> = Vec::new();
        for (k, g) in [0usize, 4, 8].into_iter().enumerate() {
            for i in g..g + 4 {
                for j in (i + 1)..g + 4 {
                    edges.push(edge(&nodes[i], &nodes[j], REL_SIMILAR, 0.9));
                }
            }
            for n in &nodes[g..g + 4] {
                edges.push(edge(n, &ents[k], REL_MENTIONS, 1.0));
            }
        }
        nodes.extend(ents);
        let assign = |labels: &[String], _: &[String]| -> Vec<Option<String>> {
            labels
                .iter()
                .map(|l| match l.as_str() {
                    "A" | "B" => Some("Arbeit".to_string()),
                    "C" => Some("Projekte".to_string()),
                    _ => None,
                })
                .collect()
        };
        let g = Grouping {
            words: vec!["Arbeit".into(), "Projekte".into()],
            assign: &assign,
        };
        let clusters = cluster_with(&mut nodes, &edges, None, Some(&g));
        let arbeit = clusters.iter().find(|c| c.label == "Arbeit").unwrap();
        assert_eq!(arbeit.children_count, 2);
        assert_eq!(nodes[0].cluster, nodes[4].cluster);
        assert_ne!(nodes[0].cluster, nodes[8].cluster);
        // Ein einzelnes Thema bekommt kein eigenes Oberthema.
        assert!(clusters.iter().all(|c| c.label != "Projekte"));
    }

    /// Ein Thema, das selbst ein Gruppenwort ist, bleibt oben, auch wenn das Embedding es
    /// einem anderen Wort zuordnet.
    #[test]
    fn word_topic_is_not_nested_under_other_word() {
        let mut nodes: Vec<GraphNode> = (0..8)
            .map(|i| gnode(NodeKind::Note, &format!("N{i}")))
            .collect();
        let ents: Vec<GraphNode> = ["Projekte", "Gaming"]
            .iter()
            .map(|n| gnode(NodeKind::Entity, n))
            .collect();
        let mut edges: Vec<GraphEdge> = Vec::new();
        for (k, g) in [0usize, 4].into_iter().enumerate() {
            for i in g..g + 4 {
                for j in (i + 1)..g + 4 {
                    edges.push(edge(&nodes[i], &nodes[j], REL_SIMILAR, 0.9));
                }
                edges.push(edge(&nodes[i], &ents[k], REL_MENTIONS, 1.0));
            }
        }
        nodes.extend(ents);
        let assign = |labels: &[String], _: &[String]| -> Vec<Option<String>> {
            labels.iter().map(|_| Some("Gaming".to_string())).collect()
        };
        let g = Grouping {
            words: vec!["Projekte".into(), "Gaming".into()],
            assign: &assign,
        };
        let clusters = cluster_with(&mut nodes, &edges, None, Some(&g));
        let p = clusters.iter().find(|c| c.label == "Projekte").unwrap();
        assert!(p.parent.is_none());
    }

    /// Ein Zyklus in `part_of` wird ignoriert, nichts hängt sich selbst auf.
    #[test]
    fn part_of_cycle_is_ignored() {
        let mut nodes: Vec<GraphNode> = (0..8)
            .map(|i| gnode(NodeKind::Note, &format!("N{i}")))
            .collect();
        let ents: Vec<GraphNode> = ["A", "B"]
            .iter()
            .map(|n| gnode(NodeKind::Entity, n))
            .collect();
        let mut edges: Vec<GraphEdge> = Vec::new();
        for (k, g) in [0usize, 4].into_iter().enumerate() {
            for i in g..g + 4 {
                for j in (i + 1)..g + 4 {
                    edges.push(edge(&nodes[i], &nodes[j], REL_SIMILAR, 0.9));
                }
                edges.push(edge(&nodes[i], &ents[k], REL_MENTIONS, 1.0));
            }
        }
        edges.push(edge(&ents[0], &ents[1], REL_PART_OF, 1.0));
        edges.push(edge(&ents[1], &ents[0], REL_PART_OF, 1.0));
        nodes.extend(ents);
        let clusters = cluster(&mut nodes, &edges, None);
        assert_eq!(clusters.iter().filter(|c| c.parent.is_none()).count(), 1);
        assert_eq!(clusters.iter().map(|c| c.children_count).sum::<u32>(), 1);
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
            parent: None,
            level: 0,
            children_count: 0,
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
