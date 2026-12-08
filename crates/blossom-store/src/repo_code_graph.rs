//! Speicherung und Abfrage von Code-Graphen (ADR 0010).

use blossom_domain::{CodeEdge, CodeGraph, CodeNode};

use super::*;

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

        let mut node_stmt = self.conn.prepare(
            "INSERT INTO code_node (graph_id, owner_id, key, label, kind, source_file,
                                    source_location, community)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?;
        for n in nodes {
            node_stmt.execute(params![
                blob(&graph_id),
                blob(&owner),
                n.key,
                n.label,
                n.kind,
                n.source_file,
                n.source_location,
                n.community,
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
}
