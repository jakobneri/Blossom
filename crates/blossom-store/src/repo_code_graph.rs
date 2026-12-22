//! Speicherung und Abfrage von Code-Graphen (ADR 0010, ADR 0011).

use std::collections::{HashMap, HashSet};

use blossom_domain::{CodeConfidence, CodeEdge, CodeGraph, CodeNode, NodeKind};

use super::*;

#[derive(Debug, Clone)]
pub struct CodeSymbolSearchRow {
    pub graph_id: Id,
    pub graph_name: String,
    pub node: CodeNode,
    pub degree: u32,
}

fn escape_like(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

const CODE_GRAPH_COLS: &str = "id, name, repo_url, built_at_commit, graphify_version, entity_id, \
    node_count, edge_count, version, created_at, updated_at, deleted_at";

fn code_graph_from_row(row: &Row<'_>) -> rusqlite::Result<CodeGraph> {
    Ok(CodeGraph {
        id: id_at(row, 0)?,
        name: row.get(1)?,
        repo_url: row.get(2)?,
        built_at_commit: row.get(3)?,
        graphify_version: row.get(4)?,
        entity_id: opt_id_at(row, 5)?,
        node_count: row.get::<_, i64>(6)?.max(0) as u32,
        edge_count: row.get::<_, i64>(7)?.max(0) as u32,
        version: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
        deleted_at: row.get(11)?,
    })
}

impl Repo<'_> {
    pub fn code_graph_by_name(&self, owner: Id, name: &str) -> Result<Option<CodeGraph>> {
        let sql = format!(
            "SELECT {CODE_GRAPH_COLS} FROM code_graph
             WHERE owner_id = ?1 AND name = ?2 AND deleted_at IS NULL"
        );
        Ok(self
            .conn
            .query_row(&sql, params![blob(&owner), name], code_graph_from_row)
            .optional()?)
    }

    pub fn get_code_graph(&self, owner: Id, id: Id) -> Result<Option<CodeGraph>> {
        let sql = format!(
            "SELECT {CODE_GRAPH_COLS} FROM code_graph
             WHERE id = ?1 AND owner_id = ?2 AND deleted_at IS NULL"
        );
        Ok(self
            .conn
            .query_row(&sql, params![blob(&id), blob(&owner)], code_graph_from_row)
            .optional()?)
    }

    pub fn list_code_graphs(&self, owner: Id) -> Result<Vec<CodeGraph>> {
        let sql = format!(
            "SELECT {CODE_GRAPH_COLS} FROM code_graph
             WHERE owner_id = ?1 AND deleted_at IS NULL
             ORDER BY updated_at DESC, created_at DESC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params![blob(&owner)], code_graph_from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn insert_code_graph(&self, owner: Id, g: &CodeGraph) -> Result<()> {
        self.conn.execute(
            "INSERT INTO code_graph (id, owner_id, name, repo_url, built_at_commit, graphify_version,
                                     entity_id, node_count, edge_count, version, created_at,
                                     updated_at, deleted_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                blob(&g.id),
                blob(&owner),
                g.name,
                g.repo_url,
                g.built_at_commit,
                g.graphify_version,
                opt_blob(&g.entity_id),
                i64::from(g.node_count),
                i64::from(g.edge_count),
                g.version,
                g.created_at,
                g.updated_at,
                g.deleted_at,
            ],
        )?;
        Ok(())
    }

    pub fn update_code_graph(&self, owner: Id, g: &CodeGraph) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE code_graph
             SET repo_url = ?3, built_at_commit = ?4, graphify_version = ?5, entity_id = ?6,
                 node_count = ?7, edge_count = ?8, version = ?9, updated_at = ?10, deleted_at = ?11
             WHERE id = ?1 AND owner_id = ?2",
            params![
                blob(&g.id),
                blob(&owner),
                g.repo_url,
                g.built_at_commit,
                g.graphify_version,
                opt_blob(&g.entity_id),
                i64::from(g.node_count),
                i64::from(g.edge_count),
                g.version,
                g.updated_at,
                g.deleted_at,
            ],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    /// Ersetzt alle Knoten und Kanten eines Code-Graphen in der laufenden Transaktion.
    pub fn replace_code_graph_contents(
        &self,
        owner: Id,
        graph_id: Id,
        nodes: &[CodeNode],
        edges: &[CodeEdge],
    ) -> Result<()> {
        self.conn.execute(
            "DELETE FROM code_edge WHERE graph_id = ?1 AND owner_id = ?2",
            params![blob(&graph_id), blob(&owner)],
        )?;
        self.conn.execute(
            "DELETE FROM code_node WHERE graph_id = ?1 AND owner_id = ?2",
            params![blob(&graph_id), blob(&owner)],
        )?;

        let node_keys: HashSet<&str> = nodes.iter().map(|n| n.key.as_str()).collect();
        let mut degrees: HashMap<&str, u32> = HashMap::with_capacity(nodes.len());
        for e in edges {
            if e.src_key != e.dst_key
                && node_keys.contains(e.src_key.as_str())
                && node_keys.contains(e.dst_key.as_str())
            {
                *degrees.entry(e.src_key.as_str()).or_default() += 1;
                *degrees.entry(e.dst_key.as_str()).or_default() += 1;
            }
        }

        let mut node_stmt = self.conn.prepare(
            "INSERT INTO code_node (graph_id, owner_id, key, label, kind, source_file,
                                    source_location, community, degree, signature, doc)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )?;
        for n in nodes {
            let deg = degrees.get(n.key.as_str()).copied().unwrap_or(0);
            node_stmt.execute(params![
                blob(&graph_id),
                blob(&owner),
                n.key,
                n.label,
                n.kind,
                n.source_file,
                n.source_location,
                n.community,
                i64::from(deg),
                n.signature,
                n.doc,
            ])?;
        }

        let mut edge_stmt = self.conn.prepare(
            "INSERT INTO code_edge (graph_id, owner_id, src_key, dst_key, relation, confidence)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        for e in edges {
            edge_stmt.execute(params![
                blob(&graph_id),
                blob(&owner),
                e.src_key,
                e.dst_key,
                e.relation,
                e.confidence.as_str(),
            ])?;
        }
        Ok(())
    }

    /// Zählt gespeicherte Knoten und Kanten eines Code-Graphen (für Tests).
    pub fn code_graph_counts(&self, owner: Id, graph_id: Id) -> Result<(i64, i64)> {
        Ok(self.conn.query_row(
            "SELECT
                (SELECT count(*) FROM code_node WHERE graph_id = ?1 AND owner_id = ?2),
                (SELECT count(*) FROM code_edge WHERE graph_id = ?1 AND owner_id = ?2)",
            params![blob(&graph_id), blob(&owner)],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    /// Lebende Code-Graphen für den Hauptgraph (`/graph`).
    pub fn graph_code_graphs(
        &self,
        owner: Id,
        since: Option<Timestamp>,
        limit: u32,
    ) -> Result<Vec<GraphNodeRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, node_count, updated_at FROM code_graph
             WHERE owner_id = ?1 AND deleted_at IS NULL AND (?2 IS NULL OR updated_at >= ?2)
             ORDER BY updated_at DESC LIMIT ?3",
        )?;
        let rows = stmt
            .query_map(params![blob(&owner), since, limit], |r| {
                let count: i64 = r.get(2)?;
                Ok(GraphNodeRow {
                    kind: NodeKind::Code,
                    id: id_at(r, 0)?,
                    label: r.get(1)?,
                    detail: format!("{count} Symbole"),
                    updated_at: r.get(3)?,
                    expired: false,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Alle Knoten eines Code-Graphen (sortiert nach Key für deterministische Ergebnisse).
    pub fn load_code_nodes(&self, owner: Id, graph_id: Id) -> Result<Vec<CodeNode>> {
        let mut stmt = self.conn.prepare(
            "SELECT key, label, kind, source_file, source_location, community, signature, doc
             FROM code_node
             WHERE graph_id = ?1 AND owner_id = ?2
             ORDER BY key",
        )?;
        let rows = stmt
            .query_map(params![blob(&graph_id), blob(&owner)], |r| {
                Ok(CodeNode {
                    key: r.get(0)?,
                    label: r.get(1)?,
                    kind: r.get(2)?,
                    source_file: r.get(3)?,
                    source_location: r.get(4)?,
                    community: r.get(5)?,
                    signature: r.get(6)?,
                    doc: r.get(7)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Alle Kanten eines Code-Graphen.
    pub fn load_code_edges(&self, owner: Id, graph_id: Id) -> Result<Vec<CodeEdge>> {
        let mut stmt = self.conn.prepare(
            "SELECT src_key, dst_key, relation, confidence
             FROM code_edge
             WHERE graph_id = ?1 AND owner_id = ?2",
        )?;
        let rows = stmt
            .query_map(params![blob(&graph_id), blob(&owner)], |r| {
                let conf_raw: String = r.get(3)?;
                let confidence =
                    CodeConfidence::parse(&conf_raw).ok_or_else(|| conv_err(3, conf_raw))?;
                Ok(CodeEdge {
                    src_key: r.get(0)?,
                    dst_key: r.get(1)?,
                    relation: r.get(2)?,
                    confidence,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Durchsucht Symbole in lebenden Code-Graphen per `LIKE` auf `label` und `source_file`.
    pub fn search_code_symbols(
        &self,
        owner: Id,
        q: &str,
        graph_id: Option<Id>,
        limit: u32,
    ) -> Result<Vec<CodeSymbolSearchRow>> {
        let escaped = escape_like(q);
        let exact = escaped.clone();
        let prefix = format!("{escaped}%");
        let contains = format!("%{escaped}%");
        let graph_blob = opt_blob(&graph_id);

        let mut stmt = self.conn.prepare(
            "SELECT g.id, g.name, n.key, n.label, n.kind, n.source_file, n.source_location,
                    n.community, n.degree, n.signature, n.doc,
                    CASE
                        WHEN n.label LIKE ?3 ESCAPE '\\' THEN 0
                        WHEN n.label LIKE ?4 ESCAPE '\\' THEN 1
                        WHEN n.label LIKE ?5 ESCAPE '\\' THEN 2
                        ELSE 3
                    END AS match_rank
             FROM code_node n
             JOIN code_graph g ON g.id = n.graph_id AND g.owner_id = n.owner_id
             WHERE n.owner_id = ?1
               AND g.owner_id = ?1
               AND g.deleted_at IS NULL
               AND (?2 IS NULL OR g.id = ?2)
               AND (n.label LIKE ?5 ESCAPE '\\' OR n.source_file LIKE ?5 ESCAPE '\\')
             ORDER BY match_rank ASC, n.degree DESC, n.label ASC, n.key ASC
             LIMIT ?6",
        )?;
        let rows = stmt
            .query_map(
                params![
                    blob(&owner),
                    graph_blob,
                    exact,
                    prefix,
                    contains,
                    i64::from(limit)
                ],
                |r| {
                    Ok(CodeSymbolSearchRow {
                        graph_id: id_at(r, 0)?,
                        graph_name: r.get(1)?,
                        node: CodeNode {
                            key: r.get(2)?,
                            label: r.get(3)?,
                            kind: r.get(4)?,
                            source_file: r.get(5)?,
                            source_location: r.get(6)?,
                            community: r.get(7)?,
                            signature: r.get(9)?,
                            doc: r.get(10)?,
                        },
                        degree: r.get::<_, i64>(8)?.max(0) as u32,
                    })
                },
            )?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }
}
