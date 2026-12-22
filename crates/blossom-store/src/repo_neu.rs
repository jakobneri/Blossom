//! Felder, Themen und Gelesen-Marken der neuen Oberfläche (ADR 0026).

use super::*;

/// Gemeinsamer Teil der Zählungen: alle nicht gelöschten Einträge des Workspace mit der
/// Angabe, ob sie für den Nutzer neu sind. Parameter: `?1` Workspace, `?2` Nutzer,
/// `?3` Grenze für „Bestand“, `?4` Notizen zählen, `?5` Wissen zählen.
///
/// Neu ist ein Eintrag, wenn ein Agent oder Import seine aktuelle Version geschrieben hat,
/// er nach der Grenze geändert wurde und der Nutzer diese Version nicht gelesen hat.
const ENTRIES: &str = "
WITH e AS (
    SELECT 'note' AS kind, id, updated_at, version, (source = 'import' AND version = 1) AS imp
      FROM note WHERE owner_id = ?1 AND deleted_at IS NULL AND ?4
    UNION ALL
    SELECT 'knowledge', id, updated_at, version, 0
      FROM knowledge WHERE owner_id = ?1 AND deleted_at IS NULL AND ?5
), n AS (
    SELECT e.kind, e.id, e.updated_at,
           (e.updated_at >= ?3
            AND (e.imp OR EXISTS (
                SELECT 1 FROM revision rv JOIN client c ON c.id = rv.client_id
                 WHERE rv.entity_kind = e.kind AND rv.entity_id = e.id
                   AND rv.version = e.version AND c.kind = 'agent'))
            AND NOT EXISTS (
                SELECT 1 FROM entry_read r
                 WHERE r.user_id = ?2 AND r.kind = e.kind AND r.entry_id = e.id
                   AND r.version >= e.version)) AS is_new
      FROM e
)";

/// Zahlen zu einer Zuordnung (Thema oder direkt im Feld).
#[derive(Debug, Clone, PartialEq)]
pub struct PlacementCount {
    pub topic_id: Option<Id>,
    /// Feld des Themas oder das direkt gesetzte Feld; `None` bei einem Thema ohne Feld.
    pub field_id: Option<String>,
    pub entries: i64,
    pub new_entries: i64,
    /// Letzte Änderung eines Eintrags dort.
    pub newest: Timestamp,
}

/// Ein Thema mit seinem Feld.
#[derive(Debug, Clone, PartialEq)]
pub struct TopicRow {
    pub id: Id,
    pub name: String,
    pub field_id: String,
    pub updated_at: Timestamp,
    pub version: i64,
}

/// Kurzfassung einer Entität für die Ableitung.
#[derive(Debug, Clone, PartialEq)]
pub struct EntityBrief {
    pub id: Id,
    pub name: String,
    pub norm_name: String,
}

/// Ein neuer, zugeordneter Eintrag für die Zeile unter dem Feldnamen.
#[derive(Debug, Clone, PartialEq)]
pub struct NewestRow {
    pub field_id: String,
    pub kind: String,
    pub id: Id,
    /// Titel der Notiz oder Anfang des Wissens.
    pub title: String,
    pub updated_at: Timestamp,
}

impl Repo<'_> {
    /// Zeitpunkt, vor dem Geänderte als gelesen gelten.
    pub fn read_baseline(&self) -> Result<Timestamp> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM neu_meta WHERE key = 'read_baseline'",
                [],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0))
    }

    /// Der Nutzer hinter einem Client (Web, Android, Agent); sonst `fallback`.
    pub fn client_user(&self, client: Id, fallback: Id) -> Result<Id> {
        Ok(self
            .conn
            .query_row(
                "SELECT owner_id FROM client WHERE id = ?1",
                params![blob(&client)],
                |r| id_at(r, 0),
            )
            .optional()?
            .unwrap_or(fallback))
    }

    /// Eintragszahlen je Zuordnung.
    pub fn placement_counts(
        &self,
        ws: Id,
        user: Id,
        baseline: Timestamp,
        notes: bool,
        knowledge: bool,
    ) -> Result<Vec<PlacementCount>> {
        let sql = format!(
            "{ENTRIES}
             SELECT p.topic_id, COALESCE(p.field_id, tf.field_id), COUNT(*),
                    COALESCE(SUM(n.is_new), 0), MAX(n.updated_at)
               FROM n
               JOIN entry_placement p ON p.kind = n.kind AND p.entry_id = n.id
               LEFT JOIN topic_field tf ON tf.topic_id = p.topic_id
              GROUP BY 1, 2"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(
            params![blob(&ws), blob(&user), baseline, notes, knowledge],
            |r| {
                Ok(PlacementCount {
                    topic_id: opt_id_at(r, 0)?,
                    field_id: r.get(1)?,
                    entries: r.get(2)?,
                    new_entries: r.get(3)?,
                    newest: r.get(4)?,
                })
            },
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Die neuesten neuen Einträge, die einem Feld zugeordnet sind, neueste zuerst
    /// (höchstens `limit` insgesamt; der Aufrufer nimmt davon je Feld die ersten).
    pub fn newest_new(
        &self,
        ws: Id,
        user: Id,
        baseline: Timestamp,
        notes: bool,
        knowledge: bool,
        limit: i64,
    ) -> Result<Vec<NewestRow>> {
        let sql = format!(
            "{ENTRIES}
             SELECT COALESCE(p.field_id, tf.field_id), n.kind, n.id,
                    CASE n.kind
                      WHEN 'note' THEN (SELECT title FROM note WHERE id = n.id)
                      ELSE (SELECT substr(content, 1, 400) FROM knowledge WHERE id = n.id)
                    END,
                    n.updated_at
               FROM n
               JOIN entry_placement p ON p.kind = n.kind AND p.entry_id = n.id
               LEFT JOIN topic_field tf ON tf.topic_id = p.topic_id
              WHERE n.is_new AND COALESCE(p.field_id, tf.field_id) IS NOT NULL
              ORDER BY n.updated_at DESC, n.id DESC
              LIMIT ?6"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(
            params![blob(&ws), blob(&user), baseline, notes, knowledge, limit],
            |r| {
                Ok(NewestRow {
                    field_id: r.get(0)?,
                    kind: r.get(1)?,
                    id: id_at(r, 2)?,
                    title: r.get(3)?,
                    updated_at: r.get(4)?,
                })
            },
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Alle Einträge und davon neue, zugeordnet oder nicht.
    pub fn entry_totals(
        &self,
        ws: Id,
        user: Id,
        baseline: Timestamp,
        notes: bool,
        knowledge: bool,
    ) -> Result<(i64, i64)> {
        let sql = format!("{ENTRIES} SELECT COUNT(*), COALESCE(SUM(is_new), 0) FROM n");
        Ok(self.conn.query_row(
            &sql,
            params![blob(&ws), blob(&user), baseline, notes, knowledge],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    /// Themen des Workspace mit Feld, nicht gelöschte.
    pub fn list_topics(&self, ws: Id) -> Result<Vec<TopicRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT e.id, e.name, tf.field_id, e.updated_at, e.version
               FROM topic_field tf JOIN entity e ON e.id = tf.topic_id
              WHERE tf.owner_id = ?1 AND e.deleted_at IS NULL
              ORDER BY e.name COLLATE NOCASE, e.id",
        )?;
        let rows = stmt.query_map(params![blob(&ws)], |r| {
            Ok(TopicRow {
                id: id_at(r, 0)?,
                name: r.get(1)?,
                field_id: r.get(2)?,
                updated_at: r.get(3)?,
                version: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Wie viele zugeordnete Einträge der Nutzer seit `since` geöffnet hat, je Feld.
    pub fn opened_by_field(
        &self,
        ws: Id,
        user: Id,
        since: Timestamp,
    ) -> Result<Vec<(String, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT COALESCE(p.field_id, tf.field_id), COUNT(*)
               FROM entry_read r
               JOIN entry_placement p
                 ON p.kind = r.kind AND p.entry_id = r.entry_id AND p.owner_id = ?1
               LEFT JOIN topic_field tf ON tf.topic_id = p.topic_id
              WHERE r.user_id = ?2 AND r.read_at >= ?3
              GROUP BY 1",
        )?;
        let rows = stmt.query_map(params![blob(&ws), blob(&user), since], |r| {
            Ok((r.get::<_, Option<String>>(0)?, r.get(1)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            if let (Some(field), n) = row? {
                out.push((field, n));
            }
        }
        Ok(out)
    }

    /// Merkt die gelesene Version. Eine ältere Version als die gemerkte ändert nichts, eine
    /// neuere als die aktuelle zählt als die aktuelle, Unbekanntes wird übergangen.
    pub fn mark_read(
        &self,
        ws: Id,
        user: Id,
        kind: &str,
        entry: Id,
        version: i64,
        ts: Timestamp,
    ) -> Result<()> {
        let table = match kind {
            "note" => "note",
            "knowledge" => "knowledge",
            _ => return Ok(()),
        };
        let sql = format!(
            "INSERT INTO entry_read (user_id, kind, entry_id, version, read_at)
             SELECT ?1, ?2, id, MIN(?4, version), ?5 FROM {table} WHERE id = ?3 AND owner_id = ?6
             ON CONFLICT (user_id, kind, entry_id) DO UPDATE
                SET version = excluded.version, read_at = excluded.read_at
              WHERE excluded.version >= entry_read.version"
        );
        self.conn.execute(
            &sql,
            params![blob(&user), kind, blob(&entry), version, ts, blob(&ws)],
        )?;
        Ok(())
    }

    /// Themen und Einträge (nicht gelöschte), die in einem Feld liegen; zum Prüfen vor dem
    /// Entfernen des Felds.
    pub fn field_usage(&self, ws: Id, field: &str) -> Result<(i64, i64)> {
        let topics: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM topic_field tf JOIN entity e ON e.id = tf.topic_id
              WHERE tf.owner_id = ?1 AND tf.field_id = ?2 AND e.deleted_at IS NULL",
            params![blob(&ws), field],
            |r| r.get(0),
        )?;
        let entries: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM entry_placement p
               LEFT JOIN topic_field tf ON tf.topic_id = p.topic_id
              WHERE p.owner_id = ?1 AND COALESCE(p.field_id, tf.field_id) = ?2
                AND ((p.kind = 'note' AND EXISTS (
                        SELECT 1 FROM note x WHERE x.id = p.entry_id AND x.deleted_at IS NULL))
                  OR (p.kind = 'knowledge' AND EXISTS (
                        SELECT 1 FROM knowledge x WHERE x.id = p.entry_id AND x.deleted_at IS NULL)))",
            params![blob(&ws), field],
            |r| r.get(0),
        )?;
        Ok((topics, entries))
    }

    /// Ordnet ein Thema einem Feld zu (neu oder verschoben).
    pub fn set_topic_field(&self, ws: Id, topic: Id, field: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO topic_field (topic_id, owner_id, field_id) VALUES (?1, ?2, ?3)
             ON CONFLICT (topic_id) DO UPDATE SET field_id = excluded.field_id",
            params![blob(&topic), blob(&ws), field],
        )?;
        Ok(())
    }

    /// Ordnet einen Eintrag einem Thema oder direkt einem Feld zu, genau eines von beiden.
    #[allow(clippy::too_many_arguments)] // alles Spalten einer Zeile
    pub fn set_placement(
        &self,
        ws: Id,
        kind: &str,
        entry: Id,
        target: (Option<Id>, Option<&str>),
        origin: &str,
        confidence: Option<f64>,
        ts: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO entry_placement
                 (owner_id, kind, entry_id, topic_id, field_id, origin, confidence, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (kind, entry_id) DO UPDATE SET
                 topic_id = excluded.topic_id, field_id = excluded.field_id,
                 origin = excluded.origin, confidence = excluded.confidence,
                 updated_at = excluded.updated_at",
            params![
                blob(&ws),
                kind,
                blob(&entry),
                opt_blob(&target.0),
                target.1,
                origin,
                confidence,
                ts
            ],
        )?;
        Ok(())
    }

    pub fn meta_get(&self, key: &str) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM neu_meta WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn meta_set(&self, key: &str, value: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO neu_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Nicht gelöschte Notizen (ID, Pfad), die nicht zugeordnet sind oder deren Zuordnung
    /// abgeleitet ist. Nutzer, Agenten, Regeln und Vorschläge bleiben unangetastet.
    pub fn derivable_notes(&self, ws: Id) -> Result<Vec<(Id, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT n.id, n.path FROM note n
              WHERE n.owner_id = ?1 AND n.deleted_at IS NULL
                AND NOT EXISTS (SELECT 1 FROM entry_placement p
                                 WHERE p.kind = 'note' AND p.entry_id = n.id AND p.origin <> 'derived')",
        )?;
        let rows = stmt.query_map(params![blob(&ws)], |r| Ok((id_at(r, 0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Wie [`Self::derivable_notes`] für Agent-Wissen.
    pub fn derivable_knowledge(&self, ws: Id) -> Result<Vec<Id>> {
        let mut stmt = self.conn.prepare(
            "SELECT k.id FROM knowledge k
              WHERE k.owner_id = ?1 AND k.deleted_at IS NULL
                AND NOT EXISTS (SELECT 1 FROM entry_placement p
                                 WHERE p.kind = 'knowledge' AND p.entry_id = k.id AND p.origin <> 'derived')",
        )?;
        let rows = stmt.query_map(params![blob(&ws)], |r| id_at(r, 0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Alle nicht gelöschten Entitäten.
    pub fn entity_briefs(&self, ws: Id) -> Result<Vec<EntityBrief>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, norm_name FROM entity WHERE owner_id = ?1 AND deleted_at IS NULL",
        )?;
        let rows = stmt.query_map(params![blob(&ws)], |r| {
            Ok(EntityBrief {
                id: id_at(r, 0)?,
                name: r.get(1)?,
                norm_name: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
