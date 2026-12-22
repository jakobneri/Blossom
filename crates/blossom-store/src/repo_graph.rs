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

/// Chunk ohne Vektor (Arbeit für den Embedding-Worker).
#[derive(Debug, Clone)]
pub struct PendingChunk {
    pub chunk_id: i64,
    pub owner: Id,
    pub kind: NodeKind,
    pub id: Id,
    pub text: String,
    pub content_hash: Vec<u8>,
}

/// Nächster Nachbar aus `chunk_vec`. `distance`: L2 auf int8-Vektoren.
#[derive(Debug, Clone)]
pub struct VecHit {
    pub chunk_id: i64,
    pub kind: NodeKind,
    pub id: Id,
    pub distance: f64,
}

/// Knoten für `/graph` (schlank: nur, was die 3D-Ansicht braucht).
#[derive(Debug, Clone)]
pub struct GraphNodeRow {
    pub kind: NodeKind,
    pub id: Id,
    pub label: String,
    /// Notiz: Pfad; Wissen: Art; Entität: Typ.
    pub detail: String,
    pub updated_at: Timestamp,
    /// Bei abgelaufenem Agent-Wissen `true`.
    pub expired: bool,
}

fn i8_bytes(v: &[i8]) -> Vec<u8> {
    v.iter().map(|x| x.to_ne_bytes()[0]).collect()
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
    /// Ist `valid_at` gesetzt, werden nicht-gültige Wissenseinträge in SQL ausgeschlossen.
    pub fn search_chunks(
        &self,
        owner: Id,
        fts_query: &str,
        kind: Option<NodeKind>,
        valid_at: Option<Timestamp>,
        limit: u32,
    ) -> Result<Vec<ChunkHit>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.owner_kind, c.owner_ref,
                    snippet(chunk_fts, 0, '**', '**', '…', 24), bm25(chunk_fts)
             FROM chunk_fts
             JOIN chunk c ON c.id = chunk_fts.rowid
             LEFT JOIN knowledge k
               ON c.owner_kind = 'knowledge' AND k.id = c.owner_ref AND k.owner_id = c.owner_id
             WHERE chunk_fts MATCH ?1 AND c.owner_id = ?2
               AND (?3 IS NULL OR c.owner_kind = ?3)
               AND (?4 IS NULL OR c.owner_kind <> 'knowledge' OR (
                   k.id IS NOT NULL
                   AND k.deleted_at IS NULL
                   AND (k.valid_from IS NULL OR k.valid_from <= ?4)
                   AND (k.valid_to IS NULL OR k.valid_to > ?4)
               ))
             ORDER BY bm25(chunk_fts) LIMIT ?5",
        )?;
        let rows = stmt
            .query_map(
                params![
                    fts_query,
                    blob(&owner),
                    kind.map(NodeKind::as_str),
                    valid_at,
                    limit
                ],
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

    // ---- vectors ------------------------------------------------------------

    /// Chunks ohne Vektor, älteste zuerst.
    pub fn pending_chunks(&self, limit: u32) -> Result<Vec<PendingChunk>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.id, c.owner_id, c.owner_kind, c.owner_ref, c.text, c.content_hash FROM chunk c
             WHERE NOT EXISTS (SELECT 1 FROM chunk_vec v WHERE v.rowid = c.id)
             ORDER BY c.id LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit], |r| {
                let k: String = r.get(2)?;
                Ok(PendingChunk {
                    chunk_id: r.get(0)?,
                    owner: id_at(r, 1)?,
                    kind: NodeKind::parse(&k).ok_or_else(|| conv_err(2, k))?,
                    id: id_at(r, 3)?,
                    text: r.get(4)?,
                    content_hash: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Schreibt Vektoren `(chunk_id, content_hash, vektor)`. Chunks, die inzwischen
    /// gelöscht oder geändert wurden (anderer Hash), werden übersprungen.
    pub fn insert_vectors(&self, vectors: &[(i64, &[u8], Vec<i8>)]) -> Result<usize> {
        let mut n = 0;
        for (chunk_id, hash, v) in vectors {
            let current: bool = self.conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM chunk WHERE id = ?1 AND content_hash = ?2)
                    AND NOT EXISTS (SELECT 1 FROM chunk_vec WHERE rowid = ?1)",
                params![chunk_id, hash],
                |r| r.get(0),
            )?;
            if current {
                n += self.conn.execute(
                    "INSERT INTO chunk_vec (rowid, embedding) VALUES (?1, vec_int8(?2))",
                    params![chunk_id, i8_bytes(v)],
                )?;
            }
        }
        Ok(n)
    }

    /// Die `k` nächsten Chunks zu einem Vektor. `k` gilt vor dem Besitzer-Filter
    /// (bei einem Nutzer egal; bei mehreren später Partitionierung nach Besitzer).
    pub fn nearest_chunks(&self, owner: Id, v: &[i8], k: u32) -> Result<Vec<VecHit>> {
        self.nearest_chunks_at(owner, v, k, None)
    }

    /// Wie `nearest_chunks`; mit `valid_at` werden nicht-gültige Wissenseinträge in SQL
    /// ausgeschlossen (mit leicht vergrößertem inneren KNN-Abruf, damit gültige Treffer nicht
    /// verdrängt werden).
    pub fn nearest_chunks_at(
        &self,
        owner: Id,
        v: &[i8],
        k: u32,
        valid_at: Option<Timestamp>,
    ) -> Result<Vec<VecHit>> {
        let inner_k = if valid_at.is_some() {
            k.saturating_mul(4).max(k)
        } else {
            k
        };
        let mut stmt = self.conn.prepare(
            "SELECT n.rowid, c.owner_kind, c.owner_ref, n.distance
             FROM (SELECT rowid, distance FROM chunk_vec
                   WHERE embedding MATCH vec_int8(?1) AND k = ?2) n
             JOIN chunk c ON c.id = n.rowid
             LEFT JOIN knowledge k
               ON c.owner_kind = 'knowledge' AND k.id = c.owner_ref AND k.owner_id = c.owner_id
             WHERE c.owner_id = ?3
               AND (?4 IS NULL OR c.owner_kind <> 'knowledge' OR (
                   k.id IS NOT NULL
                   AND k.deleted_at IS NULL
                   AND (k.valid_from IS NULL OR k.valid_from <= ?4)
                   AND (k.valid_to IS NULL OR k.valid_to > ?4)
               ))
             ORDER BY n.distance
             LIMIT ?5",
        )?;
        let rows = stmt
            .query_map(
                params![i8_bytes(v), inner_k, blob(&owner), valid_at, k],
                |r| {
                    let kind: String = r.get(1)?;
                    Ok(VecHit {
                        chunk_id: r.get(0)?,
                        kind: NodeKind::parse(&kind).ok_or_else(|| conv_err(1, kind))?,
                        id: id_at(r, 2)?,
                        distance: r.get(3)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Vektoren aller Chunks eines Objekts.
    pub fn vectors_of(&self, kind: NodeKind, id: Id) -> Result<Vec<Vec<i8>>> {
        let mut stmt = self.conn.prepare(
            "SELECT v.embedding FROM chunk c JOIN chunk_vec v ON v.rowid = c.id
             WHERE c.owner_kind = ?1 AND c.owner_ref = ?2 ORDER BY c.idx",
        )?;
        let rows = stmt
            .query_map(params![kind.as_str(), blob(&id)], |r| {
                let b: Vec<u8> = r.get(0)?;
                Ok(b.into_iter().map(|x| i8::from_ne_bytes([x])).collect())
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Anzahl Chunks und davon mit Vektor (für /health).
    pub fn vector_progress(&self) -> Result<(i64, i64)> {
        Ok(self.conn.query_row(
            "SELECT (SELECT count(*) FROM chunk), (SELECT count(*) FROM chunk_vec)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    // ---- graph --------------------------------------------------------------

    /// Lebende Notizen, optional unter einem Pfad-Präfix und ab einem Zeitpunkt.
    pub fn graph_notes(
        &self,
        owner: Id,
        prefix: Option<&str>,
        since: Option<Timestamp>,
        limit: u32,
    ) -> Result<Vec<GraphNodeRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, path, updated_at FROM note
             WHERE owner_id = ?1 AND deleted_at IS NULL
               AND (?2 IS NULL OR path LIKE ?2 ESCAPE '\\')
               AND (?3 IS NULL OR updated_at >= ?3)
             ORDER BY updated_at DESC LIMIT ?4",
        )?;
        let like = prefix.map(super::like_prefix);
        let rows = stmt
            .query_map(params![blob(&owner), like, since, limit], |r| {
                Ok(GraphNodeRow {
                    kind: NodeKind::Note,
                    id: id_at(r, 0)?,
                    label: r.get(1)?,
                    detail: r.get(2)?,
                    updated_at: r.get(3)?,
                    expired: false,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn graph_knowledge(
        &self,
        owner: Id,
        since: Option<Timestamp>,
        now: Timestamp,
        limit: u32,
    ) -> Result<Vec<GraphNodeRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, substr(content, 1, 120), kind, updated_at,
                    (valid_to IS NOT NULL AND valid_to <= ?3)
             FROM knowledge
             WHERE owner_id = ?1 AND deleted_at IS NULL AND (?2 IS NULL OR updated_at >= ?2)
             ORDER BY updated_at DESC LIMIT ?4",
        )?;
        let rows = stmt
            .query_map(params![blob(&owner), since, now, limit], |r| {
                Ok(GraphNodeRow {
                    kind: NodeKind::Knowledge,
                    id: id_at(r, 0)?,
                    label: r.get(1)?,
                    detail: r.get(2)?,
                    updated_at: r.get(3)?,
                    expired: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn graph_entities(&self, owner: Id, limit: u32) -> Result<Vec<GraphNodeRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, type, updated_at FROM entity
             WHERE owner_id = ?1 AND deleted_at IS NULL ORDER BY updated_at DESC LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![blob(&owner), limit], |r| {
                Ok(GraphNodeRow {
                    kind: NodeKind::Entity,
                    id: id_at(r, 0)?,
                    label: r.get(1)?,
                    detail: r.get(2)?,
                    updated_at: r.get(3)?,
                    expired: false,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Alle Tag-Zuordnungen lebender Notizen: (Notiz, Tag-ID, Tag-Name).
    pub fn graph_note_tags(&self, owner: Id) -> Result<Vec<(Id, Id, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT nt.note_id, t.id, t.name FROM note_tag nt
             JOIN tag t ON t.id = nt.tag_id JOIN note n ON n.id = nt.note_id
             WHERE nt.owner_id = ?1 AND n.deleted_at IS NULL",
        )?;
        let rows = stmt
            .query_map(params![blob(&owner)], |r| {
                Ok((id_at(r, 0)?, id_at(r, 1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn all_edges(&self, owner: Id) -> Result<Vec<Edge>> {
        let sql = format!("SELECT {EDGE_COLS} FROM edge WHERE owner_id = ?1");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params![blob(&owner)], edge_from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Herkunft aller lebenden Notizen: (ID, Source).
    pub fn graph_note_sources(&self, owner: Id) -> Result<Vec<(Id, Source)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, source FROM note WHERE owner_id = ?1 AND deleted_at IS NULL")?;
        let rows = stmt
            .query_map(params![blob(&owner)], |r| {
                let s: String = r.get(1)?;
                let source = Source::parse(&s).ok_or_else(|| conv_err(1, s))?;
                Ok((id_at(r, 0)?, source))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    // ---- entity merge -------------------------------------------------------

    /// Hängt alle Kanten von `from` auf `into` um (Duplikate fallen weg), übernimmt Name
    /// und Aliase als Aliase und löscht `from` (soft).
    pub fn merge_entity(
        &self,
        owner: Id,
        from: &Entity,
        into: &Entity,
        ts: Timestamp,
    ) -> Result<()> {
        for (col_kind, col_id) in [("src_kind", "src_id"), ("dst_kind", "dst_id")] {
            self.conn.execute(
                &format!(
                    "UPDATE OR IGNORE edge SET {col_id} = ?3
                     WHERE owner_id = ?1 AND {col_kind} = 'entity' AND {col_id} = ?2"
                ),
                params![blob(&owner), blob(&from.id), blob(&into.id)],
            )?;
            self.conn.execute(
                &format!(
                    "DELETE FROM edge WHERE owner_id = ?1 AND {col_kind} = 'entity' AND {col_id} = ?2"
                ),
                params![blob(&owner), blob(&from.id)],
            )?;
        }
        // Selbstkanten, die durch das Umhängen entstanden sind.
        self.conn.execute(
            "DELETE FROM edge WHERE owner_id = ?1 AND src_kind = 'entity' AND dst_kind = 'entity'
               AND src_id = ?2 AND dst_id = ?2",
            params![blob(&owner), blob(&into.id)],
        )?;
        let mut aliases = into.aliases.clone();
        for a in std::iter::once(&from.name).chain(&from.aliases) {
            if !a.eq_ignore_ascii_case(&into.name)
                && !aliases.iter().any(|x| x.eq_ignore_ascii_case(a))
            {
                aliases.push(a.clone());
            }
        }
        let aliases =
            serde_json::to_string(&aliases).map_err(|e| StoreError::Internal(e.to_string()))?;
        self.conn.execute(
            "UPDATE entity SET aliases = ?3, updated_at = ?4, version = version + 1
             WHERE id = ?2 AND owner_id = ?1",
            params![blob(&owner), blob(&into.id), aliases, ts],
        )?;
        self.conn.execute(
            "UPDATE entity SET deleted_at = ?3, updated_at = ?3, version = version + 1
             WHERE id = ?2 AND owner_id = ?1",
            params![blob(&owner), blob(&from.id), ts],
        )?;
        Ok(())
    }

    /// Entität soft-löschen; ihre Kanten werden entfernt. Liefert die Zahl entfernter Kanten.
    pub fn delete_entity(&self, owner: Id, id: Id, ts: Timestamp) -> Result<usize> {
        let mut removed = 0;
        for (col_kind, col_id) in [("src_kind", "src_id"), ("dst_kind", "dst_id")] {
            removed += self.conn.execute(
                &format!(
                    "DELETE FROM edge WHERE owner_id = ?1 AND {col_kind} = 'entity' AND {col_id} = ?2"
                ),
                params![blob(&owner), blob(&id)],
            )?;
        }
        self.conn.execute(
            "UPDATE entity SET deleted_at = ?3, updated_at = ?3, version = version + 1
             WHERE id = ?2 AND owner_id = ?1",
            params![blob(&owner), blob(&id), ts],
        )?;
        Ok(removed)
    }

    // ---- entities -----------------------------------------------------------

    /// Alle Entitäten mit diesem normalisierten Namen, älteste zuerst. Aliasnamen (klein
    /// geschrieben) zählen nur, wenn keine Entität wirklich so heißt.
    pub fn find_entities(&self, owner: Id, norm_name: &str) -> Result<Vec<Entity>> {
        for matches in [
            "norm_name = ?2",
            "EXISTS (SELECT 1 FROM json_each(entity.aliases) WHERE lower(value) = ?2)",
        ] {
            let found = self
                .conn
                .prepare(&format!(
                    "SELECT {ENTITY_COLS} FROM entity
                     WHERE owner_id = ?1 AND deleted_at IS NULL AND {matches}
                     ORDER BY created_at, id"
                ))?
                .query_map(params![blob(&owner), norm_name], entity_from_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            if !found.is_empty() {
                return Ok(found);
            }
        }
        Ok(Vec::new())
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
                 UNION ALL SELECT 'code' FROM code_graph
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

    /// Wie `delete_edges_from`, aber nur Kanten einer Herkunft (z. B. abgeleitete `[[Links]]`).
    pub fn delete_edges_from_origin(
        &self,
        owner: Id,
        src_kind: NodeKind,
        src_id: Id,
        relation: &str,
        origin: EdgeOrigin,
    ) -> Result<usize> {
        Ok(self.conn.execute(
            "DELETE FROM edge
             WHERE owner_id = ?1 AND src_kind = ?2 AND src_id = ?3 AND relation = ?4
               AND origin = ?5",
            params![
                blob(&owner),
                src_kind.as_str(),
                blob(&src_id),
                relation,
                origin.as_str()
            ],
        )?)
    }

    /// Notizen, deren Text `needle` enthält (für eingehende `[[Links]]` auf neue Notizen).
    pub fn notes_containing(&self, owner: Id, needle: &str, limit: u32) -> Result<Vec<Note>> {
        let sql = format!(
            "SELECT {NOTE_COLS} FROM note
             WHERE owner_id = ?1 AND deleted_at IS NULL AND instr(body_md, ?2) > 0
             LIMIT ?3"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params![blob(&owner), needle, limit], note_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Eine Kante löschen, optional nur bei passender Herkunft.
    pub fn delete_edge(
        &self,
        owner: Id,
        src: (NodeKind, Id),
        dst: (NodeKind, Id),
        relation: &str,
        origin: Option<EdgeOrigin>,
    ) -> Result<bool> {
        let n = self.conn.execute(
            "DELETE FROM edge
             WHERE owner_id = ?1 AND src_kind = ?2 AND src_id = ?3 AND dst_kind = ?4
               AND dst_id = ?5 AND relation = ?6 AND (?7 IS NULL OR origin = ?7)",
            params![
                blob(&owner),
                src.0.as_str(),
                blob(&src.1),
                dst.0.as_str(),
                blob(&dst.1),
                relation,
                origin.map(EdgeOrigin::as_str)
            ],
        )?;
        Ok(n > 0)
    }

    /// Ziel eines `[[Namens]]` ohne Ordner: Dateiname `<name>.md` in beliebigem Ordner
    /// (kürzester Pfad gewinnt), sonst gleicher Titel (Groß-/Kleinschreibung egal).
    pub fn note_id_by_link_name(&self, owner: Id, name: &str) -> Result<Option<Id>> {
        let file = format!("{name}.md");
        let in_folder = format!("/{file}");
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM note
                 WHERE owner_id = ?1 AND deleted_at IS NULL
                   AND (path = ?2 OR substr(path, -length(?3)) = ?3 OR title = ?4 COLLATE NOCASE)
                 ORDER BY (path = ?2 OR substr(path, -length(?3)) = ?3) DESC, length(path)
                 LIMIT 1",
                params![blob(&owner), file, in_folder, name],
                |r| id_at(r, 0),
            )
            .optional()?)
    }

    /// Entfernt alle Kanten im Hauptgraph, die diesen Knoten berühren.
    pub fn delete_edges_for_node(&self, owner: Id, kind: NodeKind, id: Id) -> Result<usize> {
        Ok(self.conn.execute(
            "DELETE FROM edge
             WHERE owner_id = ?1
               AND ((src_kind = ?2 AND src_id = ?3) OR (dst_kind = ?2 AND dst_id = ?3))",
            params![blob(&owner), kind.as_str(), blob(&id)],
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

    /// Liefert `supersedes` und `superseded_by` als `(id, content)` zu einem Wissenseintrag.
    pub fn knowledge_supersedes_links(
        &self,
        owner: Id,
        id: Id,
    ) -> Result<[Option<(Id, String)>; 2]> {
        let supersedes = self
            .conn
            .query_row(
                "SELECT k.id, k.content
                 FROM edge e
                 JOIN knowledge k ON k.id = e.dst_id AND k.owner_id = ?1
                 WHERE e.owner_id = ?1
                   AND e.src_kind = 'knowledge' AND e.src_id = ?2
                   AND e.dst_kind = 'knowledge' AND e.relation = 'supersedes'
                   AND k.deleted_at IS NULL
                 ORDER BY e.created_at DESC
                 LIMIT 1",
                params![blob(&owner), blob(&id)],
                |r| Ok((id_at(r, 0)?, r.get(1)?)),
            )
            .optional()?;
        let superseded_by = self
            .conn
            .query_row(
                "SELECT k.id, k.content
                 FROM edge e
                 JOIN knowledge k ON k.id = e.src_id AND k.owner_id = ?1
                 WHERE e.owner_id = ?1
                   AND e.dst_kind = 'knowledge' AND e.dst_id = ?2
                   AND e.src_kind = 'knowledge' AND e.relation = 'supersedes'
                   AND k.deleted_at IS NULL
                 ORDER BY e.created_at DESC
                 LIMIT 1",
                params![blob(&owner), blob(&id)],
                |r| Ok((id_at(r, 0)?, r.get(1)?)),
            )
            .optional()?;
        Ok([supersedes, superseded_by])
    }

    // ---- maintenance --------------------------------------------------------

    /// `similar`-Kanten zwischen gültigen Wissenseinträgen ab `min_weight`.
    pub fn valid_knowledge_similar_edges(
        &self,
        owner: Id,
        min_weight: f64,
        now: Timestamp,
    ) -> Result<Vec<(Id, Id, f64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT e.src_id, e.dst_id, e.weight
             FROM edge e
             JOIN knowledge ka ON ka.id = e.src_id AND ka.owner_id = ?1
             JOIN knowledge kb ON kb.id = e.dst_id AND kb.owner_id = ?1
             WHERE e.owner_id = ?1
               AND e.relation = 'similar'
               AND e.src_kind = 'knowledge'
               AND e.dst_kind = 'knowledge'
               AND e.src_id <> e.dst_id
               AND e.weight >= ?2
               AND ka.deleted_at IS NULL
               AND (ka.valid_from IS NULL OR ka.valid_from <= ?3)
               AND (ka.valid_to IS NULL OR ka.valid_to > ?3)
               AND kb.deleted_at IS NULL
               AND (kb.valid_from IS NULL OR kb.valid_from <= ?3)
               AND (kb.valid_to IS NULL OR kb.valid_to > ?3)",
        )?;
        let rows = stmt
            .query_map(params![blob(&owner), min_weight, now], |r| {
                Ok((id_at(r, 0)?, id_at(r, 1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Alle `supersedes`-Kanten zwischen Wissenseinträgen als `(src_id, dst_id)`.
    pub fn knowledge_supersedes_pairs(&self, owner: Id) -> Result<Vec<(Id, Id)>> {
        let mut stmt = self.conn.prepare(
            "SELECT src_id, dst_id FROM edge
             WHERE owner_id = ?1
               AND src_kind = 'knowledge'
               AND dst_kind = 'knowledge'
               AND relation = 'supersedes'",
        )?;
        let rows = stmt
            .query_map(params![blob(&owner)], |r| Ok((id_at(r, 0)?, id_at(r, 1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Alle `mentions`-Kanten von Wissen auf lebende Entitäten: `(knowledge_id, entity_id, entity_name)`.
    pub fn knowledge_entity_mentions(&self, owner: Id) -> Result<Vec<(Id, Id, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT e.src_id, ent.id, ent.name
             FROM edge e
             JOIN entity ent ON ent.id = e.dst_id AND ent.owner_id = ?1 AND ent.deleted_at IS NULL
             WHERE e.owner_id = ?1
               AND e.src_kind = 'knowledge'
               AND e.dst_kind = 'entity'
               AND e.relation = 'mentions'",
        )?;
        let rows = stmt
            .query_map(params![blob(&owner)], |r| {
                Ok((id_at(r, 0)?, id_at(r, 1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Entitäten ohne jede Kante (ein- oder ausgehend), neueste zuerst, samt Gesamtanzahl.
    pub fn orphan_entities(&self, owner: Id, limit: usize) -> Result<(Vec<Entity>, usize)> {
        let total: i64 = self.conn.query_row(
            "SELECT count(*) FROM entity e
             WHERE e.owner_id = ?1 AND e.deleted_at IS NULL
               AND NOT EXISTS (
                 SELECT 1 FROM edge ed
                 WHERE ed.owner_id = ?1 AND ed.src_kind = 'entity' AND ed.src_id = e.id
               )
               AND NOT EXISTS (
                 SELECT 1 FROM edge ed
                 WHERE ed.owner_id = ?1 AND ed.dst_kind = 'entity' AND ed.dst_id = e.id
               )",
            params![blob(&owner)],
            |r| r.get(0),
        )?;
        let cols = ENTITY_COLS
            .split(", ")
            .map(|c| format!("e.{c}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT {cols} FROM entity e
             WHERE e.owner_id = ?1 AND e.deleted_at IS NULL
               AND NOT EXISTS (
                 SELECT 1 FROM edge ed
                 WHERE ed.owner_id = ?1 AND ed.src_kind = 'entity' AND ed.src_id = e.id
               )
               AND NOT EXISTS (
                 SELECT 1 FROM edge ed
                 WHERE ed.owner_id = ?1 AND ed.dst_kind = 'entity' AND ed.dst_id = e.id
               )
             ORDER BY e.updated_at DESC, e.id DESC
             LIMIT ?2"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params![blob(&owner), limit as i64], entity_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((rows, total.max(0) as usize))
    }
}
