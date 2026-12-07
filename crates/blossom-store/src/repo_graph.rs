//! Suche (Chunks + FTS5), Entitäten und Kanten.

use blossom_domain::{Edge, EdgeOrigin, Entity, NodeKind};

use super::*;

/// Treffer der Volltextsuche, ein Eintrag pro Chunk.
#[derive(Debug, Clone)]
pub struct ChunkHit {
    pub kind: NodeKind,
    pub id: Id,
    pub snippet: String,
    /// bm25: kleiner ist besser.
    pub rank: f64,
}

const ENTITY_COLS: &str = "id, name, type, aliases, summary, created_at, updated_at, version";

fn entity_from_row(row: &Row<'_>) -> rusqlite::Result<Entity> {
    let aliases: String = row.get(3)?;
    Ok(Entity {
        id: id_at(row, 0)?,
        name: row.get(1)?,
        entity_type: row.get(2)?,
        aliases: serde_json::from_str(&aliases).map_err(|e| conv_err(3, e.to_string()))?,
        summary: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
        version: row.get(7)?,
    })
}

const EDGE_COLS: &str =
    "id, src_kind, src_id, dst_kind, dst_id, relation, weight, origin, created_at";

fn edge_from_row(row: &Row<'_>) -> rusqlite::Result<Edge> {
    let kind = |idx: usize| -> rusqlite::Result<NodeKind> {
        let s: String = row.get(idx)?;
        NodeKind::parse(&s).ok_or_else(|| conv_err(idx, s))
    };
    let origin: String = row.get(7)?;
    Ok(Edge {
        id: id_at(row, 0)?,
        src_kind: kind(1)?,
        src_id: id_at(row, 2)?,
        dst_kind: kind(3)?,
        dst_id: id_at(row, 4)?,
        relation: row.get(5)?,
        weight: row.get(6)?,
        origin: EdgeOrigin::parse(&origin).ok_or_else(|| conv_err(7, origin))?,
        created_at: row.get(8)?,
    })
}

impl Repo<'_> {
    // ---- chunks / search ----------------------------------------------------

    /// Ersetzt die Chunks eines Objekts. Leere Liste entfernt es aus der Suche.
    /// Unveränderte Chunks (gleicher Hash an gleicher Stelle) bleiben stehen, damit
    /// später berechnete Embeddings nicht verloren gehen.
    pub fn replace_chunks(
        &self,
        owner: Id,
        kind: NodeKind,
        id: Id,
        chunks: &[(String, [u8; 32])],
    ) -> Result<()> {
        let mut existing = self.conn.prepare(
            "SELECT idx, content_hash FROM chunk WHERE owner_kind = ?1 AND owner_ref = ?2",
        )?;
        let current: Vec<(i64, Vec<u8>)> = existing
            .query_map(params![kind.as_str(), blob(&id)], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        self.conn.execute(
            "DELETE FROM chunk WHERE owner_kind = ?1 AND owner_ref = ?2 AND idx >= ?3",
            params![kind.as_str(), blob(&id), chunks.len() as i64],
        )?;
        for (idx, (text, hash)) in chunks.iter().enumerate() {
            let idx = idx as i64;
            if current
                .iter()
                .any(|(i, h)| *i == idx && h.as_slice() == hash.as_slice())
            {
                continue;
            }
            self.conn.execute(
                "INSERT INTO chunk (owner_id, owner_kind, owner_ref, idx, text, content_hash)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (owner_kind, owner_ref, idx)
                 DO UPDATE SET text = excluded.text, content_hash = excluded.content_hash",
                params![blob(&owner), kind.as_str(), blob(&id), idx, text, &hash[..]],
            )?;
        }
        Ok(())
    }

    /// Lebende Objekte ohne Chunks (z. B. aus der Zeit vor dem Suchindex): (Art, ID, Besitzer).
    pub fn unindexed(&self) -> Result<Vec<(NodeKind, Id, Id)>> {
        let mut stmt = self.conn.prepare(
            "SELECT 'note', id, owner_id FROM note n WHERE deleted_at IS NULL AND NOT EXISTS
                 (SELECT 1 FROM chunk WHERE owner_kind = 'note' AND owner_ref = n.id)
             UNION ALL
             SELECT 'knowledge', id, owner_id FROM knowledge k WHERE deleted_at IS NULL AND NOT EXISTS
                 (SELECT 1 FROM chunk WHERE owner_kind = 'knowledge' AND owner_ref = k.id)",
        )?;
        let rows = stmt
            .query_map([], |r| {
                let k: String = r.get(0)?;
                Ok((
                    NodeKind::parse(&k).ok_or_else(|| conv_err(0, k))?,
                    id_at(r, 1)?,
                    id_at(r, 2)?,
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// FTS5-Suche. `fts_query` muss bereits gültige FTS5-Syntax sein.
    pub fn search_chunks(
        &self,
        owner: Id,
        fts_query: &str,
        kind: Option<NodeKind>,
        limit: u32,
    ) -> Result<Vec<ChunkHit>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.owner_kind, c.owner_ref,
                    snippet(chunk_fts, 0, '**', '**', '…', 24), bm25(chunk_fts)
             FROM chunk_fts JOIN chunk c ON c.id = chunk_fts.rowid
             WHERE chunk_fts MATCH ?1 AND c.owner_id = ?2
               AND (?3 IS NULL OR c.owner_kind = ?3)
             ORDER BY bm25(chunk_fts) LIMIT ?4",
        )?;
        let rows = stmt
            .query_map(
                params![fts_query, blob(&owner), kind.map(NodeKind::as_str), limit],
                |r| {
                    let k: String = r.get(0)?;
                    Ok(ChunkHit {
                        kind: NodeKind::parse(&k).ok_or_else(|| conv_err(0, k))?,
                        id: id_at(r, 1)?,
                        snippet: r.get(2)?,
                        rank: r.get(3)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    // ---- entities -----------------------------------------------------------

    /// Exakter Treffer auf normalisierten Namen oder einen Alias (klein geschrieben).
    pub fn find_entity(&self, owner: Id, norm_name: &str) -> Result<Option<Entity>> {
        let sql = format!(
            "SELECT {ENTITY_COLS} FROM entity
             WHERE owner_id = ?1 AND deleted_at IS NULL
               AND (norm_name = ?2 OR EXISTS (
                    SELECT 1 FROM json_each(entity.aliases) WHERE lower(value) = ?2))
             ORDER BY norm_name = ?2 DESC, created_at LIMIT 1"
        );
        Ok(self
            .conn
            .query_row(&sql, params![blob(&owner), norm_name], entity_from_row)
            .optional()?)
    }

    pub fn get_entity(&self, owner: Id, id: Id) -> Result<Option<Entity>> {
        let sql = format!(
            "SELECT {ENTITY_COLS} FROM entity
             WHERE id = ?1 AND owner_id = ?2 AND deleted_at IS NULL"
        );
        Ok(self
            .conn
            .query_row(&sql, params![blob(&id), blob(&owner)], entity_from_row)
            .optional()?)
    }

    pub fn insert_entity(&self, owner: Id, e: &Entity, norm_name: &str) -> Result<()> {
        let aliases =
            serde_json::to_string(&e.aliases).map_err(|e| StoreError::Internal(e.to_string()))?;
        self.conn.execute(
            "INSERT INTO entity (id, owner_id, name, norm_name, type, aliases, summary,
                                 created_at, updated_at, version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                blob(&e.id),
                blob(&owner),
                e.name,
                norm_name,
                e.entity_type,
                aliases,
                e.summary,
                e.created_at,
                e.updated_at,
                e.version
            ],
        )?;
        Ok(())
    }

    /// Welche Art von Knoten trägt diese ID (UUIDv7 sind global eindeutig)?
    pub fn node_kind_of(&self, owner: Id, id: Id) -> Result<Option<NodeKind>> {
        let kind: Option<String> = self
            .conn
            .query_row(
                "SELECT 'note' FROM note WHERE id = ?1 AND owner_id = ?2
                 UNION ALL SELECT 'knowledge' FROM knowledge WHERE id = ?1 AND owner_id = ?2
                 UNION ALL SELECT 'entity' FROM entity
                           WHERE id = ?1 AND owner_id = ?2 AND deleted_at IS NULL
                 LIMIT 1",
                params![blob(&id), blob(&owner)],
                |r| r.get(0),
            )
            .optional()?;
        Ok(kind.as_deref().and_then(NodeKind::parse))
    }

    // ---- edges --------------------------------------------------------------

    /// Legt eine Kante an; existiert sie schon, passiert nichts. `true` = neu.
    pub fn insert_edge(&self, owner: Id, e: &Edge) -> Result<bool> {
        let n = self.conn.execute(
            "INSERT INTO edge (id, owner_id, src_kind, src_id, dst_kind, dst_id, relation,
                               weight, origin, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT DO NOTHING",
            params![
                blob(&e.id),
                blob(&owner),
                e.src_kind.as_str(),
                blob(&e.src_id),
                e.dst_kind.as_str(),
                blob(&e.dst_id),
                e.relation,
                e.weight,
                e.origin.as_str(),
                e.created_at
            ],
        )?;
        Ok(n > 0)
    }

    /// Entfernt ausgehende Kanten einer Relation (z. B. alte `mentions` vor dem Ersetzen).
    pub fn delete_edges_from(
        &self,
        owner: Id,
        src_kind: NodeKind,
        src_id: Id,
        relation: &str,
    ) -> Result<usize> {
        Ok(self.conn.execute(
            "DELETE FROM edge
             WHERE owner_id = ?1 AND src_kind = ?2 AND src_id = ?3 AND relation = ?4",
            params![blob(&owner), src_kind.as_str(), blob(&src_id), relation],
        )?)
    }

    /// Alle Kanten, die diesen Knoten berühren (ein- und ausgehend).
    pub fn edges_of(&self, owner: Id, kind: NodeKind, id: Id, limit: u32) -> Result<Vec<Edge>> {
        let sql = format!(
            "SELECT {EDGE_COLS} FROM edge
             WHERE owner_id = ?1
               AND ((src_kind = ?2 AND src_id = ?3) OR (dst_kind = ?2 AND dst_id = ?3))
             ORDER BY created_at DESC LIMIT ?4"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map(
                params![blob(&owner), kind.as_str(), blob(&id), limit],
                edge_from_row,
            )?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }
}
