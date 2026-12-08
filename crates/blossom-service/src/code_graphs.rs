//! Code-Graphen importieren, auflisten, abrufen und löschen (ADR 0010).

use std::collections::{HashMap, HashSet};

use blossom_domain::{
    Actor, CodeConfidence, CodeGraph, CodeNode, Edge, EdgeOrigin, EntityRef, Id,
    MAX_CODE_GRAPH_META_LEN, MAX_CODE_GRAPH_URL_LEN, NodeKind, REL_ABOUT, Scope, ValidationError,
    now, validate_code_graph_meta, validate_code_graph_name,
};
use blossom_ingest::parse_code_graph;
use blossom_store::EntityKind;
use serde::{Deserialize, Serialize};

use crate::{
    Error, GraphCluster, Result, Service, audit::record, error::check_version,
    graph::resolve_entity, require,
};

pub const MAX_CODE_VIEW_NODES: u32 = 5000;

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CodeGraphViewQuery {
    /// Höchstzahl Symbol-Knoten (Standard und Maximum 5000, nach Grad gefiltert).
    pub limit: Option<u32>,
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
            let existing = repo.code_graph_by_name(actor.owner_id, &name)?;

            let entity_id = match project.as_deref() {
                Some(project_name) => Some(
                    resolve_entity(
                        repo,
                        actor,
                        &EntityRef {
                            name: project_name.to_owned(),
                            entity_type: Some("project".to_owned()),
                        },
                        ts,
                    )?
                    .id,
                ),
                None => None,
            };

            let (mut graph, action) = match existing {
                Some(mut prev) => {
                    prev.repo_url = repo_url;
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

    /// Soft-Delete des Code-Graphen inklusive Entfernen seiner Kanten im Hauptgraph.
    pub fn delete_code_graph(
        &self,
        actor: &Actor,
        id: Id,
        version: Option<i64>,
    ) -> Result<CodeGraph> {
        require(actor, Scope::NotesWrite)?;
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

    /// Liefert Knoten, Kanten und Community-Cluster eines Code-Graphen für `/code/{id}`.
    /// Bei mehr als `limit` Knoten (max. 5000) bleiben die Knoten mit dem höchsten Grad
    /// stehen (`truncated = true`).
    pub fn code_graph_view(
        &self,
        actor: &Actor,
        id: Id,
        limit: Option<u32>,
    ) -> Result<CodeGraphView> {
        require(actor, Scope::NotesRead)?;
        let limit = limit
            .unwrap_or(MAX_CODE_VIEW_NODES)
            .clamp(1, MAX_CODE_VIEW_NODES) as usize;

        let (graph, raw_nodes, raw_edges) = self.store.read(|repo| {
            let graph = repo
                .get_code_graph(actor.owner_id, id)?
                .ok_or(Error::NotFound)?;
            let nodes = repo.load_code_nodes(actor.owner_id, id)?;
            let edges = repo.load_code_edges(actor.owner_id, id)?;
            Ok::<_, Error>((graph, nodes, edges))
        })?;

        let mut total_deg: HashMap<&str, u32> = HashMap::with_capacity(raw_nodes.len());
        for e in &raw_edges {
            *total_deg.entry(e.src_key.as_str()).or_default() += 1;
            *total_deg.entry(e.dst_key.as_str()).or_default() += 1;
        }

        let truncated = raw_nodes.len() > limit;
        let kept_nodes: Vec<&CodeNode> = if truncated {
            let mut order: Vec<usize> = (0..raw_nodes.len()).collect();
            order.sort_by(|&a, &b| {
                let da = total_deg
                    .get(raw_nodes[a].key.as_str())
                    .copied()
                    .unwrap_or(0);
                let db = total_deg
                    .get(raw_nodes[b].key.as_str())
                    .copied()
                    .unwrap_or(0);
                db.cmp(&da)
                    .then_with(|| raw_nodes[a].key.cmp(&raw_nodes[b].key))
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

fn build_community_clusters(nodes: &[&CodeNode]) -> (HashMap<i64, u32>, Vec<GraphCluster>) {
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
            label: community_label(community, &members),
            center: false,
        });
    }
    (id_map, clusters)
}

fn community_label(community: i64, members: &[&CodeNode]) -> String {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for m in members {
        let Some(path) = m.source_file.as_deref().map(str::trim) else {
            continue;
        };
        if path.is_empty() {
            continue;
        }
        let area = match path.rsplit_once('/') {
            Some((dir, _)) if !dir.is_empty() => dir,
            _ => path,
        };
        *counts.entry(area).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(label, _)| label.to_owned())
        .unwrap_or_else(|| format!("Bereich {community}"))
}
