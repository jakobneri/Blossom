//! Code-Graphen importieren, auflisten, abrufen und löschen (ADR 0010).

use std::collections::{HashMap, HashSet};

use blossom_domain::{
    Actor, CodeConfidence, CodeEdge, CodeGraph, CodeNode, Edge, EdgeOrigin, EntityRef, Id,
    MAX_CODE_GRAPH_META_LEN, MAX_CODE_GRAPH_URL_LEN, NodeKind, REL_ABOUT, Scope, Source,
    ValidationError, now, validate_code_graph_meta, validate_code_graph_name,
};
use blossom_ingest::parse_code_graph;
use blossom_store::{EntityKind, Repo};
use serde::{Deserialize, Serialize};

use crate::{
    Error, GraphCluster, Result, Service,
    audit::record,
    error::check_version,
    graph::resolve_entity,
    graph_analysis::{
        AdjEdge, DEFAULT_AFFECTED_DEPTH, DEFAULT_PATH_DEPTH, MAX_AFFECTED_DEPTH, MAX_PATH_DEPTH,
        dijkstra_shortest_path, group_explained_edges, layered_affected, round3,
    },
    require,
};

pub const MAX_CODE_VIEW_NODES: u32 = 50_000;
pub const DEFAULT_CODE_SYMBOL_LIMIT: u32 = 20;
pub const MAX_CODE_SYMBOL_LIMIT: u32 = 50;
pub const MIN_CODE_SYMBOL_QUERY_LEN: usize = 2;
pub const MAX_CODE_SYMBOL_QUERY_LEN: usize = 100;

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CodeGraphViewQuery {
    /// Höchstzahl Symbol-Knoten (Standard und Maximum 50000, nach Grad gefiltert).
    pub limit: Option<u32>,
    /// Optionaler Symbol-Key: bleibt samt direkten Nachbarn auch bei Kürzung enthalten.
    pub focus: Option<String>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct CodeSymbolHit {
    pub graph_id: Id,
    pub graph_name: String,
    pub key: String,
    pub label: String,
    /// Kanonische Symbolart: `file`, `class`, `struct`, `function`, `method`, `docs`, `other`.
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_location: Option<String>,
    /// Signatur des Symbols; `null`, wenn der Graph sie nicht kennt.
    pub signature: Option<String>,
    /// Erste Zeile der Dokumentation; `null`, wenn der Graph sie nicht kennt.
    pub doc: Option<String>,
    pub degree: u32,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct CodeGraphViewNode {
    pub id: String,
    /// Kanonische Symbolart: `file`, `class`, `struct`, `function`, `method`, `docs`, `other`.
    pub kind: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_location: Option<String>,
    pub degree: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cluster: Option<u32>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct CodeGraphViewEdge {
    pub src: String,
    pub dst: String,
    pub relation: String,
    pub confidence: CodeConfidence,
    pub weight: f64,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct CodeGraphView {
    pub graph: CodeGraph,
    pub nodes: Vec<CodeGraphViewNode>,
    pub edges: Vec<CodeGraphViewEdge>,
    pub truncated: bool,
    pub clusters: Vec<GraphCluster>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodeGraphRef {
    pub id: Id,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub built_at_commit: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodeSymbol {
    pub id: String,
    pub label: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub community: Option<i64>,
    pub degree: u32,
    /// Markiert Symbolnamen und Dateipfade als fremde Daten (Prompt-Injection).
    pub source: Source,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodeExplainedEdge {
    pub direction: String,
    pub symbol: CodeSymbol,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodeEdgeGroup {
    pub relation: String,
    pub confidence: CodeConfidence,
    pub count: usize,
    pub edges: Vec<CodeExplainedEdge>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodeExplainResult {
    pub graph: CodeGraphRef,
    pub symbol: CodeSymbol,
    pub total_edges: usize,
    pub truncated: bool,
    pub groups: Vec<CodeEdgeGroup>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodePathStep {
    pub from: String,
    pub to: String,
    pub relation: String,
    pub direction: String,
    pub confidence: CodeConfidence,
    pub cost: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodePathResult {
    pub graph: CodeGraphRef,
    pub found: bool,
    pub src: CodeSymbol,
    pub dst: CodeSymbol,
    pub max_depth: u8,
    pub hops: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_cost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weakest_confidence: Option<CodeConfidence>,
    pub symbols: Vec<CodeSymbol>,
    pub steps: Vec<CodePathStep>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodeAffectedSymbol {
    pub symbol: CodeSymbol,
    pub via_relation: String,
    pub via_direction: String,
    pub confidence: CodeConfidence,
    pub via_symbol_id: String,
    pub damped: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodeAffectedLayer {
    pub depth: u8,
    pub symbols: Vec<CodeAffectedSymbol>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodeAffectedResult {
    pub graph: CodeGraphRef,
    pub seed: CodeSymbol,
    pub max_depth: u8,
    pub total_affected: usize,
    pub truncated: bool,
    pub layers: Vec<CodeAffectedLayer>,
}

#[derive(Debug, Clone, Copy)]
pub struct ImportCodeGraph<'a> {
    pub name: &'a str,
    pub repo_url: Option<&'a str>,
    pub project: Option<&'a str>,
    pub built_at_commit: Option<&'a str>,
    pub json: &'a [u8],
}

impl Service {
    /// Importiert eine Graphify-`graph.json` in einen benannten Code-Graph.
    /// Existiert für denselben Besitzer bereits ein lebender Graph gleichen Namens,
    /// wird sein Inhalt in einer Transaktion ersetzt (`version` + 1).
    pub fn import_code_graph(
        &self,
        actor: &Actor,
        input: ImportCodeGraph<'_>,
    ) -> Result<CodeGraph> {
        require(actor, Scope::NotesWrite)?;

        let name = validate_code_graph_name(input.name)?;
        let repo_url =
            validate_code_graph_meta("repo_url", input.repo_url, MAX_CODE_GRAPH_URL_LEN)?;
        let commit_override = validate_code_graph_meta(
            "built_at_commit",
            input.built_at_commit,
            MAX_CODE_GRAPH_META_LEN,
        )?;
        let project = input
            .project
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        let parsed = parse_code_graph(input.json)
            .map_err(|e| Error::Validation(ValidationError::new("graph", e.to_string())))?;
        let built_at_commit = commit_override.or(parsed.built_at_commit);
        let node_count = u32::try_from(parsed.nodes.len())
            .map_err(|_| ValidationError::new("nodes", "too many nodes"))?;
        let edge_count = u32::try_from(parsed.edges.len())
            .map_err(|_| ValidationError::new("edges", "too many edges"))?;

        self.store.write(|repo| {
            let ts = now();
            let existing =
                find_existing_code_graph(repo, actor.owner_id, &name, repo_url.as_deref())?;

            let entity_id = match project.as_deref() {
                Some(project_name) => {
                    let project = EntityRef {
                        name: project_name.to_owned(),
                        entity_type: Some("project".to_owned()),
                    };
                    match resolve_entity(repo, actor, &project, ts) {
                        Ok(e) => Some(e.id),
                        // Der Import kann nicht nachfragen: vorhandene Verknüpfung behalten.
                        Err(Error::Ambiguous { .. }) => {
                            existing.as_ref().and_then(|prev| prev.entity_id)
                        }
                        Err(e) => return Err(e),
                    }
                }
                None => None,
            };

            let (mut graph, action) = match existing {
                Some(mut prev) => {
                    if repo_url.is_some() {
                        prev.repo_url = repo_url;
                    }
                    prev.built_at_commit = built_at_commit;
                    prev.graphify_version = parsed.graphify_version;
                    prev.entity_id = entity_id;
                    prev.node_count = node_count;
                    prev.edge_count = edge_count;
                    prev.version += 1;
                    prev.updated_at = ts;
                    repo.update_code_graph(actor.owner_id, &prev)?;
                    repo.delete_edges_from(actor.owner_id, NodeKind::Code, prev.id, REL_ABOUT)?;
                    (prev, "update")
                }
                None => {
                    let g = CodeGraph {
                        id: Id::new(),
                        name,
                        repo_url,
                        built_at_commit,
                        graphify_version: parsed.graphify_version,
                        entity_id,
                        node_count,
                        edge_count,
                        version: 1,
                        created_at: ts,
                        updated_at: ts,
                        deleted_at: None,
                    };
                    repo.insert_code_graph(actor.owner_id, &g)?;
                    (g, "create")
                }
            };

            repo.replace_code_graph_contents(
                actor.owner_id,
                graph.id,
                &parsed.nodes,
                &parsed.edges,
            )?;

            if let Some(eid) = graph.entity_id {
                repo.insert_edge(
                    actor.owner_id,
                    &Edge {
                        id: Id::new(),
                        src_kind: NodeKind::Code,
                        src_id: graph.id,
                        dst_kind: NodeKind::Entity,
                        dst_id: eid,
                        relation: REL_ABOUT.into(),
                        weight: 1.0,
                        origin: EdgeOrigin::User,
                        created_at: ts,
                    },
                )?;
            }

            // Für den Fall eines Re-Imports sicherstellen, dass deleted_at None ist.
            graph.deleted_at = None;
            record(
                repo,
                actor,
                EntityKind::CodeGraph,
                graph.id,
                graph.version,
                &graph,
                action,
                ts,
            )?;

            Ok(graph)
        })
    }

    /// Klont ein GitHub-Repository, baut den Code-Graph (Graphify) und importiert ihn
    /// (ADR 0019). Läuft synchron und dauert je nach Repo Sekunden bis Minuten.
    pub fn import_code_repo(
        &self,
        actor: &Actor,
        repo: &str,
        name: Option<&str>,
        project: Option<&str>,
    ) -> Result<CodeGraph> {
        require(actor, Scope::NotesWrite)?;
        let importer = self.repo_importer.as_ref().ok_or_else(|| {
            ValidationError::new(
                "code",
                "repo import is disabled (set [code] enabled = true)",
            )
        })?;
        let _guard = self
            .repo_import_lock
            .try_lock()
            .map_err(|_| Error::Conflict {
                message: "another repo import is already running".into(),
                current_version: None,
            })?;
        let built = importer
            .build(repo)
            .map_err(|e| ValidationError::new("repo", e.to_string()))?;
        let name = name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&built.repo_name);
        self.import_code_graph(
            actor,
            ImportCodeGraph {
                name,
                repo_url: Some(&built.url),
                project,
                built_at_commit: built.commit.as_deref(),
                json: &built.json,
            },
        )
    }

    pub fn list_code_graphs(&self, actor: &Actor) -> Result<Vec<CodeGraph>> {
        require(actor, Scope::NotesRead)?;
        Ok(self
            .store
            .read(|repo| repo.list_code_graphs(actor.owner_id))?)
    }

    pub fn get_code_graph(&self, actor: &Actor, id: Id) -> Result<CodeGraph> {
        require(actor, Scope::NotesRead)?;
        self.store
            .read(|repo| repo.get_code_graph(actor.owner_id, id))?
            .ok_or(Error::NotFound)
    }

    /// Löscht einen Code-Graphen per Name (case-insensitiv) oder ID.
    pub fn delete_code_graph_by_query(&self, actor: &Actor, query: &str) -> Result<CodeGraph> {
        require(actor, Scope::NotesWrite)?;
        crate::require_right(actor, blossom_domain::Right::Delete)?;
        let g = self
            .store
            .read(|repo| resolve_code_graph(repo, actor.owner_id, query))?;
        self.delete_code_graph(actor, g.id, None)
    }

    /// Soft-Delete des Code-Graphen inklusive Entfernen seiner Kanten im Hauptgraph.
    pub fn delete_code_graph(
        &self,
        actor: &Actor,
        id: Id,
        version: Option<i64>,
    ) -> Result<CodeGraph> {
        require(actor, Scope::NotesWrite)?;
        crate::require_right(actor, blossom_domain::Right::Delete)?;
        self.store.write(|repo| {
            let mut graph = repo
                .get_code_graph(actor.owner_id, id)?
                .ok_or(Error::NotFound)?;
            check_version(version, graph.version)?;
            let ts = now();
            graph.version += 1;
            graph.updated_at = ts;
            graph.deleted_at = Some(ts);
            repo.update_code_graph(actor.owner_id, &graph)?;
            repo.delete_edges_for_node(actor.owner_id, NodeKind::Code, id)?;
            record(
                repo,
                actor,
                EntityKind::CodeGraph,
                graph.id,
                graph.version,
                &graph,
                "delete",
                ts,
            )?;
            Ok(graph)
        })
    }

    /// Durchsucht Symbol-Labels und Dateipfade in eigenen Code-Graphen (ADR 0011).
    pub fn search_code_symbols(
        &self,
        actor: &Actor,
        q: &str,
        graph: Option<Id>,
        limit: Option<u32>,
    ) -> Result<Vec<CodeSymbolHit>> {
        require(actor, Scope::NotesRead)?;
        let q = q.trim();
        let len = q.chars().count();
        if !(MIN_CODE_SYMBOL_QUERY_LEN..=MAX_CODE_SYMBOL_QUERY_LEN).contains(&len) {
            return Err(ValidationError::new(
                "q",
                format!(
                    "must be between {MIN_CODE_SYMBOL_QUERY_LEN} and {MAX_CODE_SYMBOL_QUERY_LEN} characters"
                ),
            )
            .into());
        }
        let limit = limit
            .unwrap_or(DEFAULT_CODE_SYMBOL_LIMIT)
            .clamp(1, MAX_CODE_SYMBOL_LIMIT);

        let rows = self
            .store
            .read(|repo| repo.search_code_symbols(actor.owner_id, q, graph, limit))?;

        Ok(rows
            .into_iter()
            .map(|r| CodeSymbolHit {
                graph_id: r.graph_id,
                graph_name: r.graph_name,
                kind: canonical_symbol_kind(&r.node),
                key: r.node.key,
                label: r.node.label,
                source_file: r.node.source_file,
                source_location: r.node.source_location,
                signature: r.node.signature,
                doc: r.node.doc,
                degree: r.degree,
            })
            .collect())
    }

    /// Liefert Knoten, Kanten und Community-Cluster eines Code-Graphen für `/code/{id}`.
    /// Bei mehr als `limit` Knoten (max. 50000) bleiben die Knoten mit dem höchsten Grad
    /// stehen (`truncated = true`); ein angegebener `focus`-Key bleibt samt direkten Nachbarn
    /// immer enthalten.
    pub fn code_graph_view(
        &self,
        actor: &Actor,
        id: Id,
        limit: Option<u32>,
        focus: Option<&str>,
    ) -> Result<CodeGraphView> {
        require(actor, Scope::NotesRead)?;
        let limit = limit
            .unwrap_or(MAX_CODE_VIEW_NODES)
            .clamp(1, MAX_CODE_VIEW_NODES) as usize;
        let focus_key = focus.map(str::trim).filter(|s| !s.is_empty());

        let (graph, raw_nodes, raw_edges) = self.store.read(|repo| {
            let graph = repo
                .get_code_graph(actor.owner_id, id)?
                .ok_or(Error::NotFound)?;
            let nodes = repo.load_code_nodes(actor.owner_id, id)?;
            let edges = repo.load_code_edges(actor.owner_id, id)?;
            Ok::<_, Error>((graph, nodes, edges))
        })?;

        let mut focus_neighbors: HashSet<&str> = HashSet::new();
        if let Some(fk) = focus_key {
            if !raw_nodes.iter().any(|n| n.key == fk) {
                return Err(Error::NotFound);
            }
            for e in &raw_edges {
                if e.src_key == fk && e.dst_key != fk {
                    focus_neighbors.insert(e.dst_key.as_str());
                } else if e.dst_key == fk && e.src_key != fk {
                    focus_neighbors.insert(e.src_key.as_str());
                }
            }
        }

        let mut total_deg: HashMap<&str, u32> = HashMap::with_capacity(raw_nodes.len());
        for e in &raw_edges {
            *total_deg.entry(e.src_key.as_str()).or_default() += 1;
            *total_deg.entry(e.dst_key.as_str()).or_default() += 1;
        }

        let truncated = raw_nodes.len() > limit;
        let kept_nodes: Vec<&CodeNode> = if truncated {
            let mut order: Vec<usize> = (0..raw_nodes.len()).collect();
            order.sort_by(|&a, &b| {
                let key_a = raw_nodes[a].key.as_str();
                let key_b = raw_nodes[b].key.as_str();
                let pin_a = match focus_key {
                    Some(fk) if key_a == fk => 2u8,
                    Some(_) if focus_neighbors.contains(key_a) => 1u8,
                    _ => 0u8,
                };
                let pin_b = match focus_key {
                    Some(fk) if key_b == fk => 2u8,
                    Some(_) if focus_neighbors.contains(key_b) => 1u8,
                    _ => 0u8,
                };
                let da = total_deg.get(key_a).copied().unwrap_or(0);
                let db = total_deg.get(key_b).copied().unwrap_or(0);
                pin_b
                    .cmp(&pin_a)
                    .then_with(|| db.cmp(&da))
                    .then_with(|| key_a.cmp(key_b))
            });
            order.truncate(limit);
            order.into_iter().map(|i| &raw_nodes[i]).collect()
        } else {
            raw_nodes.iter().collect()
        };

        let kept_keys: HashSet<&str> = kept_nodes.iter().map(|n| n.key.as_str()).collect();
        let mut visible_deg: HashMap<&str, u32> = HashMap::with_capacity(kept_nodes.len());
        let mut edges = Vec::new();
        for e in &raw_edges {
            if kept_keys.contains(e.src_key.as_str()) && kept_keys.contains(e.dst_key.as_str()) {
                *visible_deg.entry(e.src_key.as_str()).or_default() += 1;
                *visible_deg.entry(e.dst_key.as_str()).or_default() += 1;
                edges.push(CodeGraphViewEdge {
                    src: e.src_key.clone(),
                    dst: e.dst_key.clone(),
                    relation: e.relation.clone(),
                    confidence: e.confidence,
                    weight: confidence_weight(e.confidence),
                });
            }
        }

        let (cluster_map, clusters) = build_community_clusters(&kept_nodes);
        let nodes = kept_nodes
            .into_iter()
            .map(|n| CodeGraphViewNode {
                id: n.key.clone(),
                kind: canonical_symbol_kind(n),
                label: n.label.clone(),
                source_file: n.source_file.clone(),
                source_location: n.source_location.clone(),
                degree: visible_deg.get(n.key.as_str()).copied().unwrap_or(0),
                cluster: n.community.and_then(|c| cluster_map.get(&c).copied()),
            })
            .collect();

        Ok(CodeGraphView {
            graph,
            nodes,
            edges,
            truncated,
            clusters,
        })
    }

    /// Erklärt ein Symbol in einem Code-Graph kompakt mit nach Relation und Konfidenz
    /// gruppierten Kanten.
    pub fn code_explain(
        &self,
        actor: &Actor,
        graph_query: &str,
        symbol_query: &str,
    ) -> Result<CodeExplainResult> {
        require(actor, Scope::NotesRead)?;
        let ctx = self.load_code_context(actor, graph_query)?;
        let idx = ctx.resolve_symbol(symbol_query, "symbol")?;
        let symbol = ctx.symbol(idx);
        let target_key = ctx.nodes[idx].key.as_str();

        let mut grouped: HashMap<(String, CodeConfidence), Vec<CodeExplainedEdge>> = HashMap::new();
        let mut total_edges = 0usize;

        for e in &ctx.edges {
            let (other_key, direction) = if e.src_key == target_key && e.dst_key != target_key {
                (e.dst_key.as_str(), "out")
            } else if e.dst_key == target_key && e.src_key != target_key {
                (e.src_key.as_str(), "in")
            } else {
                continue;
            };
            let Some(&other_idx) = ctx.index.get(other_key) else {
                continue;
            };
            total_edges += 1;
            grouped
                .entry((e.relation.clone(), e.confidence))
                .or_default()
                .push(CodeExplainedEdge {
                    direction: direction.into(),
                    symbol: ctx.symbol(other_idx),
                });
        }

        let (raw_groups, truncated) = group_explained_edges(grouped, |a, b| {
            b.symbol
                .degree
                .cmp(&a.symbol.degree)
                .then_with(|| a.symbol.label.cmp(&b.symbol.label))
                .then_with(|| a.symbol.id.cmp(&b.symbol.id))
        });
        let groups = raw_groups
            .into_iter()
            .map(|g| CodeEdgeGroup {
                relation: g.relation,
                confidence: g.confidence,
                count: g.count,
                edges: g.edges,
            })
            .collect();

        Ok(CodeExplainResult {
            graph: ctx.graph_ref(),
            symbol,
            total_edges,
            truncated,
            groups,
        })
    }

    /// Kürzester Pfad zwischen zwei Symbolen in einem Code-Graph (Dijkstra mit Hub-Penalty
    /// und schwächster Konfidenz).
    pub fn code_path(
        &self,
        actor: &Actor,
        graph_query: &str,
        src_query: &str,
        dst_query: &str,
        max_depth: Option<u8>,
    ) -> Result<CodePathResult> {
        require(actor, Scope::NotesRead)?;
        let max_depth = max_depth
            .unwrap_or(DEFAULT_PATH_DEPTH)
            .clamp(1, MAX_PATH_DEPTH);
        let ctx = self.load_code_context(actor, graph_query)?;
        let src_idx = ctx.resolve_symbol(src_query, "src")?;
        let dst_idx = ctx.resolve_symbol(dst_query, "dst")?;
        let src = ctx.symbol(src_idx);
        let dst = ctx.symbol(dst_idx);

        if src_idx == dst_idx {
            return Ok(CodePathResult {
                graph: ctx.graph_ref(),
                found: true,
                src: src.clone(),
                dst,
                max_depth,
                hops: 0,
                total_cost: Some(0.0),
                weakest_confidence: None,
                symbols: vec![src],
                steps: Vec::new(),
            });
        }

        let adj = ctx.build_adj();
        let Some(raw) = dijkstra_shortest_path(&adj, &ctx.degrees, src_idx, dst_idx, max_depth)
        else {
            return Ok(CodePathResult {
                graph: ctx.graph_ref(),
                found: false,
                src,
                dst,
                max_depth,
                hops: 0,
                total_cost: None,
                weakest_confidence: None,
                symbols: Vec::new(),
                steps: Vec::new(),
            });
        };

        let mut symbol_indices = Vec::with_capacity(raw.steps.len() + 1);
        symbol_indices.push(src_idx);
        let mut weakest: Option<CodeConfidence> = None;
        let mut steps = Vec::with_capacity(raw.steps.len());

        for step in raw.steps {
            let e = &ctx.edges[step.edge_idx];
            weakest = Some(weakest.map_or(e.confidence, |w| w.min(e.confidence)));
            symbol_indices.push(step.to);
            steps.push(CodePathStep {
                from: ctx.nodes[step.from].key.clone(),
                to: ctx.nodes[step.to].key.clone(),
                relation: e.relation.clone(),
                direction: if step.outgoing { "out" } else { "in" }.into(),
                confidence: e.confidence,
                cost: round3(step.step_cost),
            });
        }

        let symbols = symbol_indices.into_iter().map(|i| ctx.symbol(i)).collect();
        Ok(CodePathResult {
            graph: ctx.graph_ref(),
            found: true,
            src,
            dst,
            max_depth,
            hops: steps.len(),
            total_cost: Some(round3(raw.total_cost)),
            weakest_confidence: weakest,
            symbols,
            steps,
        })
    }

    /// Geschichteter Auswirkungsradius eines Symbols in einem Code-Graph mit Hub-Dämpfung.
    pub fn code_affected(
        &self,
        actor: &Actor,
        graph_query: &str,
        symbol_query: &str,
        max_depth: Option<u8>,
    ) -> Result<CodeAffectedResult> {
        require(actor, Scope::NotesRead)?;
        let max_depth = max_depth
            .unwrap_or(DEFAULT_AFFECTED_DEPTH)
            .clamp(1, MAX_AFFECTED_DEPTH);
        let ctx = self.load_code_context(actor, graph_query)?;
        let seed_idx = ctx.resolve_symbol(symbol_query, "symbol")?;
        let seed = ctx.symbol(seed_idx);

        let adj = ctx.build_adj();
        let labels: Vec<&str> = ctx.nodes.iter().map(|n| n.label.as_str()).collect();
        let keys: Vec<&str> = ctx.nodes.iter().map(|n| n.key.as_str()).collect();
        let raw = layered_affected(&adj, &ctx.degrees, &labels, &keys, seed_idx, max_depth);

        let mut layers = Vec::with_capacity(raw.layers.len());
        for (depth, items) in raw.layers {
            let mut symbols: Vec<CodeAffectedSymbol> = items
                .into_iter()
                .map(|item| {
                    let e = &ctx.edges[item.edge_idx];
                    CodeAffectedSymbol {
                        symbol: ctx.symbol(item.node),
                        via_relation: e.relation.clone(),
                        via_direction: if item.outgoing { "out" } else { "in" }.into(),
                        confidence: e.confidence,
                        via_symbol_id: ctx.nodes[item.via_node].key.clone(),
                        damped: item.damped,
                    }
                })
                .collect();
            symbols.sort_by(|a, b| {
                b.confidence
                    .cmp(&a.confidence)
                    .then_with(|| b.symbol.degree.cmp(&a.symbol.degree))
                    .then_with(|| a.symbol.label.cmp(&b.symbol.label))
            });
            layers.push(CodeAffectedLayer { depth, symbols });
        }

        Ok(CodeAffectedResult {
            graph: ctx.graph_ref(),
            seed,
            max_depth,
            total_affected: raw.total_affected,
            truncated: raw.truncated,
            layers,
        })
    }

    fn load_code_context(&self, actor: &Actor, graph_query: &str) -> Result<CodeContext> {
        let q = graph_query.trim();
        if q.is_empty() {
            return Err(ValidationError::new("graph", "must not be empty").into());
        }
        self.store.read(|repo| {
            let graph = resolve_code_graph(repo, actor.owner_id, q)?;
            let nodes = repo.load_code_nodes(actor.owner_id, graph.id)?;
            let edges = repo.load_code_edges(actor.owner_id, graph.id)?;
            Ok(CodeContext::new(graph, nodes, edges))
        })
    }
}

struct CodeContext {
    graph: CodeGraph,
    nodes: Vec<CodeNode>,
    edges: Vec<CodeEdge>,
    index: HashMap<String, usize>,
    degrees: Vec<u32>,
}

impl CodeContext {
    fn new(graph: CodeGraph, nodes: Vec<CodeNode>, edges: Vec<CodeEdge>) -> Self {
        let index: HashMap<String, usize> = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.key.clone(), i))
            .collect();
        let mut degrees = vec![0u32; nodes.len()];
        for e in &edges {
            if let (Some(&a), Some(&b)) = (index.get(&e.src_key), index.get(&e.dst_key))
                && a != b
            {
                degrees[a] += 1;
                degrees[b] += 1;
            }
        }
        Self {
            graph,
            nodes,
            edges,
            index,
            degrees,
        }
    }

    fn graph_ref(&self) -> CodeGraphRef {
        CodeGraphRef {
            id: self.graph.id,
            name: self.graph.name.clone(),
            built_at_commit: self.graph.built_at_commit.clone(),
        }
    }

    fn symbol(&self, idx: usize) -> CodeSymbol {
        let n = &self.nodes[idx];
        CodeSymbol {
            id: n.key.clone(),
            label: n.label.clone(),
            kind: canonical_symbol_kind(n),
            source_file: n.source_file.clone(),
            source_location: n.source_location.clone(),
            community: n.community,
            degree: self.degrees[idx],
            source: Source::Import,
        }
    }

    fn build_adj(&self) -> Vec<Vec<AdjEdge>> {
        let mut adj = vec![Vec::new(); self.nodes.len()];
        for (edge_idx, e) in self.edges.iter().enumerate() {
            let (Some(&a), Some(&b)) = (self.index.get(&e.src_key), self.index.get(&e.dst_key))
            else {
                continue;
            };
            if a == b {
                continue;
            }
            let base_cost = code_confidence_cost(e.confidence);
            let conf_rank = code_confidence_rank(e.confidence);
            adj[a].push(AdjEdge {
                to: b,
                edge_idx,
                outgoing: true,
                base_cost,
                conf_rank,
            });
            adj[b].push(AdjEdge {
                to: a,
                edge_idx,
                outgoing: false,
                base_cost,
                conf_rank,
            });
        }
        adj
    }

    fn resolve_symbol(&self, raw: &str, field: &'static str) -> Result<usize> {
        let q = raw.trim();
        if q.is_empty() {
            return Err(ValidationError::new(field, "must not be empty").into());
        }
        if let Some(&idx) = self.index.get(q) {
            return Ok(idx);
        }
        let lower = q.to_lowercase();
        let mut exact = Vec::new();
        let mut prefix = Vec::new();
        let mut substr = Vec::new();

        for (i, n) in self.nodes.iter().enumerate() {
            let label = n.label.to_lowercase();
            if label == lower {
                exact.push(i);
            } else if label.starts_with(&lower) {
                prefix.push(i);
            } else if label.contains(&lower) {
                substr.push(i);
            }
        }

        let mut matches = if !exact.is_empty() {
            exact
        } else if !prefix.is_empty() {
            prefix
        } else if !substr.is_empty() {
            substr
        } else {
            return Err(Error::NotFound);
        };

        if matches.len() == 1 {
            return Ok(matches[0]);
        }

        matches.sort_by(|&a, &b| {
            self.degrees[b]
                .cmp(&self.degrees[a])
                .then_with(|| self.nodes[a].label.cmp(&self.nodes[b].label))
                .then_with(|| self.nodes[a].key.cmp(&self.nodes[b].key))
        });
        let total = matches.len();
        let listed: Vec<String> = matches
            .into_iter()
            .take(5)
            .map(|i| {
                let n = &self.nodes[i];
                let loc = match (&n.source_file, &n.source_location) {
                    (Some(f), Some(l)) => format!(", {f}:{l}"),
                    (Some(f), None) => format!(", {f}"),
                    _ => String::new(),
                };
                format!("{} (key={}{loc})", n.label, n.key)
            })
            .collect();
        Err(ValidationError::new(
            field,
            format!(
                "ambiguous symbol {q:?} ({total} matches; top {}): {}",
                listed.len(),
                listed.join("; ")
            ),
        )
        .into())
    }
}

fn normalize_repo_url(u: &str) -> String {
    let u = u.trim().trim_end_matches('/').to_ascii_lowercase();
    u.strip_suffix(".git").unwrap_or(&u).to_owned()
}

/// Findet den Graphen, den ein Import ersetzen soll: gleicher Name (erst exakt, dann
/// case-insensitiv), sonst gleiche Repo-URL.
fn find_existing_code_graph(
    repo: &Repo<'_>,
    owner: Id,
    name: &str,
    repo_url: Option<&str>,
) -> Result<Option<CodeGraph>> {
    if let Some(g) = repo.code_graph_by_name(owner, name)? {
        return Ok(Some(g));
    }
    let all = repo.list_code_graphs(owner)?;
    if let Some(i) = all.iter().position(|g| g.name.eq_ignore_ascii_case(name)) {
        return Ok(all.into_iter().nth(i));
    }
    let Some(url) = repo_url.map(normalize_repo_url) else {
        return Ok(None);
    };
    Ok(all
        .into_iter()
        .find(|g| g.repo_url.as_deref().map(normalize_repo_url).as_deref() == Some(url.as_str())))
}

fn resolve_code_graph(repo: &Repo<'_>, owner: Id, query: &str) -> Result<CodeGraph> {
    if let Ok(id) = query.parse::<Id>() {
        return repo.get_code_graph(owner, id)?.ok_or(Error::NotFound);
    }
    if let Some(g) = repo.code_graph_by_name(owner, query)? {
        return Ok(g);
    }
    repo.list_code_graphs(owner)?
        .into_iter()
        .find(|g| g.name.eq_ignore_ascii_case(query))
        .ok_or(Error::NotFound)
}

fn code_confidence_cost(confidence: CodeConfidence) -> f64 {
    match confidence {
        CodeConfidence::Extracted => 1.0,
        CodeConfidence::Inferred => 1.15,
        CodeConfidence::Ambiguous => 1.35,
    }
}

fn code_confidence_rank(confidence: CodeConfidence) -> u8 {
    match confidence {
        CodeConfidence::Extracted => 2,
        CodeConfidence::Inferred => 1,
        CodeConfidence::Ambiguous => 0,
    }
}

fn confidence_weight(confidence: CodeConfidence) -> f64 {
    match confidence {
        CodeConfidence::Extracted => 1.0,
        CodeConfidence::Inferred => 0.7,
        CodeConfidence::Ambiguous => 0.4,
    }
}

fn canonical_symbol_kind(node: &CodeNode) -> String {
    match node.kind.trim().to_ascii_lowercase().as_str() {
        "file" | "module" | "package" | "crate" => "file",
        "class" => "class",
        "struct" | "trait" | "interface" | "enum" | "type" => "struct",
        "function" | "fn" => "function",
        "method" => "method",
        "code" => {
            if node.source_location.is_none()
                && node
                    .source_file
                    .as_deref()
                    .is_some_and(|f| node.key == f || node.label == f)
            {
                "file"
            } else {
                "function"
            }
        }
        "doc" | "docs" | "document" | "markdown" | "rationale" | "comment" => "docs",
        _ => "other",
    }
    .to_owned()
}

/// Tiefster Verzeichnis-Präfix, den alle Quelldateien gemeinsam haben.
/// Nur der Verzeichnisteil zählt, der Dateiname nicht. Leer, wenn es keinen gibt.
fn common_dir_prefix(nodes: &[&CodeNode]) -> String {
    let mut common: Option<Vec<&str>> = None;
    for n in nodes {
        let Some(path) = n.source_file.as_deref().map(str::trim) else {
            continue;
        };
        if path.is_empty() {
            continue;
        }
        let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
        let segments: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
        common = Some(match common {
            None => segments,
            Some(prev) => prev
                .iter()
                .zip(segments.iter())
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| *a)
                .collect(),
        });
    }
    common.map(|c| c.join("/")).unwrap_or_default()
}

fn build_community_clusters(nodes: &[&CodeNode]) -> (HashMap<i64, u32>, Vec<GraphCluster>) {
    let prefix = common_dir_prefix(nodes);
    let mut groups: HashMap<i64, Vec<&CodeNode>> = HashMap::new();
    for &n in nodes {
        if let Some(c) = n.community {
            groups.entry(c).or_default().push(n);
        }
    }
    let mut ordered: Vec<(i64, Vec<&CodeNode>)> = groups.into_iter().collect();
    ordered.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));

    let mut id_map = HashMap::with_capacity(ordered.len());
    let mut clusters = Vec::with_capacity(ordered.len());
    for (idx, (community, members)) in ordered.into_iter().enumerate() {
        let cluster_id = idx as u32;
        id_map.insert(community, cluster_id);
        clusters.push(GraphCluster {
            id: cluster_id,
            size: members.len() as u32,
            label: community_label(community, &members, &prefix),
            center: false,
            parent: None,
            level: 0,
            children_count: 0,
        });
    }
    (id_map, clusters)
}

/// Bezeichnet einen Cluster nach dem häufigsten Bereich seiner Dateien.
/// `prefix` ist das gemeinsame Verzeichnis aller Dateien und wird vor der
/// Bereichsbestimmung abgeschnitten. Liegt eine Datei direkt im Präfix, dient
/// ihr Dateiname ohne Endung als Bereich.
fn community_label(community: i64, members: &[&CodeNode], prefix: &str) -> String {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for m in members {
        let Some(path) = m.source_file.as_deref().map(str::trim) else {
            continue;
        };
        if path.is_empty() {
            continue;
        }
        let rel = if prefix.is_empty() {
            path
        } else {
            path.strip_prefix(prefix)
                .and_then(|r| r.strip_prefix('/'))
                .unwrap_or(path)
        };
        let area = match rel.rsplit_once('/') {
            Some((dir, _)) if !dir.is_empty() => dir,
            _ if prefix.is_empty() => rel,
            _ => file_stem(rel),
        };
        *counts.entry(area).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(label, _)| label.to_owned())
        .unwrap_or_else(|| format!("Bereich {community}"))
}

/// Dateiname ohne Endung (`src/store.rs` -> `store`). Dotfiles bleiben ganz.
fn file_stem(rel: &str) -> &str {
    let file = rel.rsplit('/').next().unwrap_or(rel);
    match file.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => file,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(file: &str, community: i64) -> CodeNode {
        CodeNode {
            key: format!("{file}::{community}"),
            label: file.to_owned(),
            kind: "code".to_owned(),
            source_file: Some(file.to_owned()),
            source_location: None,
            community: Some(community),
            signature: None,
            doc: None,
        }
    }

    #[test]
    fn common_prefix_uses_directory_part_only() {
        let a = node("src/a.rs", 1);
        let b = node("src/b/x.rs", 2);
        assert_eq!(common_dir_prefix(&[&a, &b]), "src");

        let c = node("src/store/mod.rs", 3);
        let d = node("src/store/x.rs", 3);
        assert_eq!(common_dir_prefix(&[&c, &d]), "src/store");

        let root = node("README.md", 4);
        assert_eq!(common_dir_prefix(&[&a, &root]), "");
    }

    #[test]
    fn labels_strip_common_prefix_and_name_direct_files_by_stem() {
        let a = node("src/a.rs", 1);
        let b = node("src/b/x.rs", 2);
        let (_, clusters) = build_community_clusters(&[&a, &b]);
        let mut labels: Vec<&str> = clusters.iter().map(|c| c.label.as_str()).collect();
        labels.sort_unstable();
        assert_eq!(labels, vec!["a", "b"]);
    }

    #[test]
    fn without_common_prefix_labels_stay_as_before() {
        let a = node("src/a.rs", 1);
        let b = node("src/b.rs", 1);
        let c = node("docs/x.md", 1);
        assert_eq!(community_label(1, &[&a, &b, &c], ""), "src");

        let root = node("README.md", 1);
        assert_eq!(community_label(1, &[&root], ""), "README.md");

        let empty = node("", 7);
        assert_eq!(community_label(7, &[&empty], ""), "Bereich 7");
    }

    #[test]
    fn single_file_graph_is_labeled_by_stem() {
        let main = node("src/main.rs", 1);
        let (_, clusters) = build_community_clusters(&[&main]);
        assert_eq!(clusters.len(), 1);
        assert_eq!(clusters[0].label, "main");
    }
}
