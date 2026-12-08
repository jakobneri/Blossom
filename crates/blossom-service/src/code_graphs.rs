//! Code-Graphen importieren, auflisten, abrufen und löschen (ADR 0010).

use blossom_domain::{
    Actor, CodeGraph, Edge, EdgeOrigin, EntityRef, Id, MAX_CODE_GRAPH_META_LEN,
    MAX_CODE_GRAPH_URL_LEN, NodeKind, REL_ABOUT, Scope, ValidationError, now,
    validate_code_graph_meta, validate_code_graph_name,
};
use blossom_ingest::parse_code_graph;
use blossom_store::EntityKind;

use crate::{
    Error, Result, Service, audit::record, error::check_version, graph::resolve_entity, require,
};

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
}
