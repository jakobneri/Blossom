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

/// Verborgene Einträge (Art, ID) und Themen.
pub type HiddenSets = (Vec<(String, Id)>, Vec<Id>);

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

/// Gesperrte Einträge: (Thema, Feld, Anzahl).
pub type LockedCount = (Option<Id>, Option<String>, i64);

/// Ein Umbau von Feldern im Protokoll (ADR 0033).
#[derive(Debug, Clone, PartialEq)]
pub struct ReshapeRow {
    pub id: Id,
    pub kind: String,
    /// JSON zur Anzeige: was, warum.
    pub summary: String,
    /// JSON zum Zurücknehmen.
    pub undo: String,
    pub signature: String,
    pub created_at: Timestamp,
    pub undone_at: Option<Timestamp>,
}

/// Ein Eintrag mit seiner Zuordnung, wie sie in der Datenbank steht.
#[derive(Debug, Clone, PartialEq)]
pub struct FullPlacement {
    pub kind: String,
    pub entry_id: Id,
    pub topic_id: Option<Id>,
    pub field_id: Option<String>,
    pub origin: String,
    pub confidence: Option<f64>,
    pub updated_at: Timestamp,
}

/// Kurzfassung einer Entität für die Ableitung.
#[derive(Debug, Clone, PartialEq)]
pub struct EntityBrief {
    pub id: Id,
    pub name: String,
    pub norm_name: String,
    pub entity_type: String,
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

/// Thema, Feld und Herkunft einer Zuordnung.
pub type PlacementRow = (Option<Id>, Option<String>, String);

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

    /// Wer hinter einem Client steht, für die Anzeige: `("agent", Agentname)` oder `("user", Name)`.
    /// Der Name fehlt, wenn der Nutzer `viewer` selbst ist.
    pub fn client_author(
        &self,
        client: Id,
        viewer: Id,
    ) -> Result<Option<(String, Option<String>)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT c.kind, c.name, c.owner_id, COALESCE(NULLIF(u.name, ''),
                        CASE WHEN instr(u.email, '@') > 1 THEN substr(u.email, 1, instr(u.email, '@') - 1) END)
                   FROM client c LEFT JOIN user u ON u.id = c.owner_id WHERE c.id = ?1",
                params![blob(&client)],
                |r| {
                    let kind: String = r.get(0)?;
                    let name: String = r.get(1)?;
                    let owner = id_at(r, 2)?;
                    let user: Option<String> = r.get(3)?;
                    Ok(if kind == "agent" {
                        ("agent".to_string(), Some(name))
                    } else {
                        ("user".to_string(), if owner == viewer { None } else { user })
                    })
                },
            )
            .optional()?)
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

    /// Einträge und Themen, die ein eingeschränkter Agent nicht sieht (auch gelöschte Einträge).
    /// Ein Eintrag ist sichtbar, wenn sein Feld erlaubt ist oder er keines hat (oder ein
    /// unbekanntes) und `unassigned` gilt.
    pub fn hidden_for(
        &self,
        ws: Id,
        allowed: &[String],
        known: &[String],
        unassigned: bool,
    ) -> Result<HiddenSets> {
        let ok_field = |f: &Option<String>| match f {
            Some(f) if known.contains(f) => allowed.contains(f),
            _ => unassigned,
        };
        let mut entries = Vec::new();
        for (kind, table) in [("note", "note"), ("knowledge", "knowledge")] {
            let sql = format!(
                "SELECT x.id, COALESCE(p.field_id, tf.field_id)
                   FROM {table} x
                   LEFT JOIN entry_placement p ON p.kind = '{kind}' AND p.entry_id = x.id
                   LEFT JOIN topic_field tf ON tf.topic_id = p.topic_id
                  WHERE x.owner_id = ?1"
            );
            let mut stmt = self.conn.prepare(&sql)?;
            let rows = stmt.query_map(params![blob(&ws)], |r| {
                Ok((id_at(r, 0)?, r.get::<_, Option<String>>(1)?))
            })?;
            for row in rows {
                let (id, field) = row?;
                if !ok_field(&field) {
                    entries.push((kind.to_owned(), id));
                }
            }
        }
        let mut topics = Vec::new();
        let mut stmt = self
            .conn
            .prepare("SELECT topic_id, field_id FROM topic_field WHERE owner_id = ?1")?;
        let rows = stmt.query_map(params![blob(&ws)], |r| {
            Ok((id_at(r, 0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (id, field) = row?;
            if !(known.contains(&field) && allowed.contains(&field)) {
                topics.push(id);
            }
        }
        Ok((entries, topics))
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

    /// Notizen (ID, Pfad) ohne Feld und Thema.
    pub fn unplaced_notes(&self, ws: Id) -> Result<Vec<(Id, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT n.id, n.path FROM note n
              WHERE n.owner_id = ?1 AND n.deleted_at IS NULL
                AND NOT EXISTS (SELECT 1 FROM entry_placement p
                                 WHERE p.kind = 'note' AND p.entry_id = n.id
                                   AND (p.field_id IS NOT NULL OR p.topic_id IS NOT NULL))",
        )?;
        let rows = stmt.query_map(params![blob(&ws)], |r| Ok((id_at(r, 0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Wie [`Self::unplaced_notes`] für Agent-Wissen.
    pub fn unplaced_knowledge(&self, ws: Id) -> Result<Vec<Id>> {
        let mut stmt = self.conn.prepare(
            "SELECT k.id FROM knowledge k
              WHERE k.owner_id = ?1 AND k.deleted_at IS NULL
                AND NOT EXISTS (SELECT 1 FROM entry_placement p
                                 WHERE p.kind = 'knowledge' AND p.entry_id = k.id
                                   AND (p.field_id IS NOT NULL OR p.topic_id IS NOT NULL))",
        )?;
        let rows = stmt.query_map(params![blob(&ws)], |r| id_at(r, 0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Alle nicht gelöschten Entitäten.
    pub fn entity_briefs(&self, ws: Id) -> Result<Vec<EntityBrief>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, norm_name, type FROM entity WHERE owner_id = ?1 AND deleted_at IS NULL",
        )?;
        let rows = stmt.query_map(params![blob(&ws)], |r| {
            Ok(EntityBrief {
                id: id_at(r, 0)?,
                name: r.get(1)?,
                norm_name: r.get(2)?,
                entity_type: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Workspaces, in denen schon etwas einem Feld oder einem Thema zugeordnet ist.
    pub fn workspaces_with_placements(&self) -> Result<Vec<Id>> {
        let mut stmt = self.conn.prepare(
            "SELECT owner_id FROM entry_placement WHERE field_id IS NOT NULL OR topic_id IS NOT NULL
             UNION SELECT owner_id FROM topic_field",
        )?;
        let rows = stmt.query_map([], |r| id_at(r, 0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// Eintrag für Listen und Treffer: alles, was `EntrySummary` braucht.
#[derive(Debug, Clone, PartialEq)]
pub struct EntryRow {
    pub kind: String,
    pub id: Id,
    /// Titel der Notiz; bei Wissen leer.
    pub title: String,
    /// Text der Notiz oder des Wissens, auf 600 Zeichen gekürzt.
    pub text: String,
    pub updated_at: Timestamp,
    pub version: i64,
    pub deleted_at: Option<Timestamp>,
    /// `user`, `agent` oder `import`.
    pub author_kind: String,
    pub author_name: Option<String>,
    pub field_id: Option<String>,
    pub topic_id: Option<Id>,
    pub topic_name: Option<String>,
    pub origin: Option<String>,
    pub confidence: Option<f64>,
    pub is_new: bool,
    pub expired: bool,
}

/// Filter für [`Repo::list_entries`]. Alle gelten zusammen.
#[derive(Debug, Clone, Default)]
pub struct EntryFilter {
    pub field: Option<String>,
    pub topic: Option<Id>,
    /// Ohne Zuordnung oder mit einem Feld, das nicht in `known_fields` steht.
    pub unassigned: bool,
    pub known_fields: Vec<String>,
    pub only_new: bool,
    /// Papierkorb statt der gültigen Einträge.
    pub deleted: bool,
    pub notes: bool,
    pub knowledge: bool,
    /// Nur diese (für Suchtreffer und Einzelabruf); leer = alle.
    pub only: Vec<(String, Id)>,
    /// Sichtbarkeit eines eingeschränkten Agenten; `None` = alles sichtbar.
    pub visible: Option<Visible>,
}

/// Was ein eingeschränkter Agent sieht (S1b): die erlaubten Felder, und ob Einträge ohne
/// (gültiges) Feld dazugehören.
#[derive(Debug, Clone, Default)]
pub struct Visible {
    pub fields: Vec<String>,
    pub unassigned: bool,
}

const ENTRY_COLS: &str = "
WITH e AS (
    SELECT 'note' AS kind, id, title, substr(body_md, 1, 600) AS text, updated_at, version,
           deleted_at, source, created_by, NULL AS valid_to, (source = 'import' AND version = 1) AS imp
      FROM note WHERE owner_id = :ws AND :notes
    UNION ALL
    SELECT 'knowledge', id, '', substr(content, 1, 600), updated_at, version,
           deleted_at, 'agent', created_by, valid_to, 0
      FROM knowledge WHERE owner_id = :ws AND :knowledge
), x AS (
    SELECT e.kind, e.id, e.title, e.text, e.updated_at, e.version, e.deleted_at,
           CASE WHEN e.source = 'import' THEN 'import' WHEN c.kind = 'agent' THEN 'agent' ELSE 'user' END AS author_kind,
           CASE WHEN c.kind = 'agent' THEN c.name
                WHEN c.owner_id <> :user THEN COALESCE(NULLIF(u.name, ''), CASE WHEN instr(u.email, '@') > 1 THEN substr(u.email, 1, instr(u.email, '@') - 1) END) END AS author_name,
           COALESCE(p.field_id, tf.field_id) AS field_id, p.topic_id, te.name AS topic_name,
           p.origin, p.confidence,
           (e.deleted_at IS NULL AND e.updated_at >= :baseline
            AND (e.imp OR EXISTS (
                SELECT 1 FROM revision rv JOIN client rc ON rc.id = rv.client_id
                 WHERE rv.entity_kind = e.kind AND rv.entity_id = e.id
                   AND rv.version = e.version AND rc.kind = 'agent'))
            AND NOT EXISTS (
                SELECT 1 FROM entry_read r
                 WHERE r.user_id = :user AND r.kind = e.kind AND r.entry_id = e.id
                   AND r.version >= e.version)) AS is_new,
           (e.kind = 'knowledge' AND (
                (e.valid_to IS NOT NULL AND e.valid_to <= :now)
                OR EXISTS (SELECT 1 FROM edge sx WHERE sx.owner_id = :ws AND sx.relation = 'supersedes'
                            AND sx.dst_kind = 'knowledge' AND sx.dst_id = e.id))) AS expired
      FROM e
      LEFT JOIN client c ON c.id = e.created_by
      LEFT JOIN user u ON u.id = c.owner_id
      LEFT JOIN entry_placement p ON p.kind = e.kind AND p.entry_id = e.id
      LEFT JOIN topic_field tf ON tf.topic_id = p.topic_id
      LEFT JOIN entity te ON te.id = p.topic_id
)";

impl Repo<'_> {
    /// Einträge nach Filter, neueste Änderung zuerst. `after` ist der letzte Eintrag der
    /// vorigen Seite (Änderungszeit, ID). Liefert die Seite und die Gesamtzahl.
    #[allow(clippy::too_many_arguments)] // Parameter einer Abfrage, ein Struct brächte nichts
    pub fn list_entries(
        &self,
        ws: Id,
        user: Id,
        baseline: Timestamp,
        now: Timestamp,
        f: &EntryFilter,
        after: Option<(Timestamp, Id)>,
        limit: i64,
    ) -> Result<(Vec<EntryRow>, i64)> {
        let mut cond = vec![if f.deleted {
            "deleted_at IS NOT NULL".to_owned()
        } else {
            "deleted_at IS NULL".to_owned()
        }];
        let mut args: Vec<(String, Box<dyn rusqlite::ToSql>)> = vec![
            (":ws".into(), Box::new(blob(&ws).to_vec())),
            (":user".into(), Box::new(blob(&user).to_vec())),
            (":baseline".into(), Box::new(baseline)),
            (":now".into(), Box::new(now)),
            (":notes".into(), Box::new(f.notes)),
            (":knowledge".into(), Box::new(f.knowledge)),
        ];
        if let Some(field) = &f.field {
            cond.push("field_id = :field".into());
            args.push((":field".into(), Box::new(field.clone())));
        }
        if let Some(topic) = f.topic {
            cond.push("topic_id = :topic".into());
            args.push((":topic".into(), Box::new(blob(&topic).to_vec())));
        }
        if f.unassigned {
            if f.known_fields.is_empty() {
                cond.push("1".into());
            } else {
                let marks: Vec<String> = (0..f.known_fields.len())
                    .map(|i| format!(":k{i}"))
                    .collect();
                cond.push(format!(
                    "(field_id IS NULL OR field_id NOT IN ({}))",
                    marks.join(",")
                ));
                for (i, k) in f.known_fields.iter().enumerate() {
                    args.push((format!(":k{i}"), Box::new(k.clone())));
                }
            }
        }
        if let Some(v) = &f.visible {
            let allowed: Vec<&String> = v
                .fields
                .iter()
                .filter(|a| f.known_fields.contains(a))
                .collect();
            let in_allowed = if allowed.is_empty() {
                "0".to_owned()
            } else {
                let marks: Vec<String> = (0..allowed.len()).map(|i| format!(":va{i}")).collect();
                for (i, a) in allowed.iter().enumerate() {
                    args.push((format!(":va{i}"), Box::new((*a).clone())));
                }
                format!("field_id IN ({})", marks.join(","))
            };
            let unassigned = if !v.unassigned {
                "0".to_owned()
            } else if f.known_fields.is_empty() {
                "1".to_owned()
            } else {
                let marks: Vec<String> = (0..f.known_fields.len())
                    .map(|i| format!(":vk{i}"))
                    .collect();
                for (i, k) in f.known_fields.iter().enumerate() {
                    args.push((format!(":vk{i}"), Box::new(k.clone())));
                }
                format!(
                    "(field_id IS NULL OR field_id NOT IN ({}))",
                    marks.join(",")
                )
            };
            cond.push(format!("({in_allowed} OR {unassigned})"));
        }
        if f.only_new {
            cond.push("is_new".into());
        }
        if !f.only.is_empty() {
            let marks: Vec<String> = (0..f.only.len())
                .map(|i| format!("(kind = :ok{i} AND id = :oi{i})"))
                .collect();
            cond.push(format!("({})", marks.join(" OR ")));
            for (i, (k, id)) in f.only.iter().enumerate() {
                args.push((format!(":ok{i}"), Box::new(k.clone())));
                args.push((format!(":oi{i}"), Box::new(blob(id).to_vec())));
            }
        }
        let where_all = cond.join(" AND ");
        let mut page_cond = String::new();
        if let Some((ts, id)) = after {
            page_cond = " AND (updated_at < :a_ts OR (updated_at = :a_ts AND id < :a_id))".into();
            args.push((":a_ts".into(), Box::new(ts)));
            args.push((":a_id".into(), Box::new(blob(&id).to_vec())));
        }
        args.push((":limit".into(), Box::new(limit)));

        let named: Vec<(&str, &dyn rusqlite::ToSql)> =
            args.iter().map(|(k, v)| (k.as_str(), v.as_ref())).collect();
        let count_sql = format!("{ENTRY_COLS} SELECT COUNT(*) FROM x WHERE {where_all}");
        let used = |sql: &str| -> Vec<(&str, &dyn rusqlite::ToSql)> {
            named
                .iter()
                .filter(|(k, _)| sql.contains(*k))
                .copied()
                .collect()
        };
        let total: i64 = self
            .conn
            .query_row(&count_sql, used(&count_sql).as_slice(), |r| r.get(0))?;
        let sql = format!(
            "{ENTRY_COLS} SELECT kind, id, title, text, updated_at, version, deleted_at, author_kind,
                    author_name, field_id, topic_id, topic_name, origin, confidence, is_new, expired
               FROM x WHERE {where_all}{page_cond}
              ORDER BY updated_at DESC, id DESC LIMIT :limit"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(used(&sql).as_slice(), |r| {
            Ok(EntryRow {
                kind: r.get(0)?,
                id: id_at(r, 1)?,
                title: r.get(2)?,
                text: r.get(3)?,
                updated_at: r.get(4)?,
                version: r.get(5)?,
                deleted_at: r.get(6)?,
                author_kind: r.get(7)?,
                author_name: r.get(8)?,
                field_id: r.get(9)?,
                topic_id: opt_id_at(r, 10)?,
                topic_name: r.get(11)?,
                origin: r.get(12)?,
                confidence: r.get(13)?,
                is_new: r.get(14)?,
                expired: r.get(15)?,
            })
        })?;
        Ok((rows.collect::<rusqlite::Result<_>>()?, total))
    }
}

/// Eine feste Regel.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleRow {
    pub id: Id,
    /// JSON-Liste der Wörter.
    pub words: String,
    pub field_id: String,
    pub topic_id: Option<Id>,
    pub created_at: Timestamp,
    pub version: i64,
}

/// Titel und Text eines Eintrags, auf den Regeln und Vorschläge schauen.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRow {
    pub kind: String,
    pub id: Id,
    pub title: String,
    pub text: String,
}

fn rule_from_row(r: &Row<'_>) -> rusqlite::Result<RuleRow> {
    Ok(RuleRow {
        id: id_at(r, 0)?,
        words: r.get(1)?,
        field_id: r.get(2)?,
        topic_id: opt_id_at(r, 3)?,
        created_at: r.get(4)?,
        version: r.get(5)?,
    })
}

const RULE_COLS: &str = "id, words, field_id, topic_id, created_at, version";

impl Repo<'_> {
    pub fn list_rules(&self, ws: Id) -> Result<Vec<RuleRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {RULE_COLS} FROM placement_rule
              WHERE owner_id = ?1 AND deleted_at IS NULL ORDER BY created_at, id"
        ))?;
        let rows = stmt.query_map(params![blob(&ws)], rule_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_rule(&self, ws: Id, id: Id) -> Result<Option<RuleRow>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {RULE_COLS} FROM placement_rule
                      WHERE owner_id = ?1 AND id = ?2 AND deleted_at IS NULL"
                ),
                params![blob(&ws), blob(&id)],
                rule_from_row,
            )
            .optional()?)
    }

    pub fn insert_rule(&self, ws: Id, r: &RuleRow, ts: Timestamp) -> Result<()> {
        self.conn.execute(
            "INSERT INTO placement_rule
                 (id, owner_id, words, field_id, topic_id, created_at, updated_at, version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7)",
            params![
                blob(&r.id),
                blob(&ws),
                r.words,
                r.field_id,
                opt_blob(&r.topic_id),
                ts,
                r.version
            ],
        )?;
        Ok(())
    }

    pub fn update_rule(&self, ws: Id, r: &RuleRow, ts: Timestamp) -> Result<()> {
        self.conn.execute(
            "UPDATE placement_rule SET words = ?3, field_id = ?4, topic_id = ?5,
                    version = ?6, updated_at = ?7
              WHERE owner_id = ?1 AND id = ?2",
            params![
                blob(&ws),
                blob(&r.id),
                r.words,
                r.field_id,
                opt_blob(&r.topic_id),
                r.version,
                ts
            ],
        )?;
        Ok(())
    }

    pub fn delete_rule(&self, ws: Id, id: Id, version: i64, ts: Timestamp) -> Result<()> {
        self.conn.execute(
            "UPDATE placement_rule SET deleted_at = ?3, version = ?4, updated_at = ?3
              WHERE owner_id = ?1 AND id = ?2",
            params![blob(&ws), blob(&id), ts, version],
        )?;
        Ok(())
    }

    /// Einträge, die eine Regel neu zuordnen darf: nicht zugeordnet oder nur abgeleitet,
    /// vorgeschlagen oder per Regel zugeordnet. Nutzer und Agenten bleiben unberührt.
    pub fn rule_candidates(&self, ws: Id) -> Result<Vec<TextRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT 'note', n.id, n.title, n.body_md FROM note n
              WHERE n.owner_id = ?1 AND n.deleted_at IS NULL
                AND NOT EXISTS (SELECT 1 FROM entry_placement p WHERE p.kind = 'note'
                                AND p.entry_id = n.id AND p.origin IN ('user', 'agent'))
             UNION ALL
             SELECT 'knowledge', k.id, '', k.content FROM knowledge k
              WHERE k.owner_id = ?1 AND k.deleted_at IS NULL
                AND NOT EXISTS (SELECT 1 FROM entry_placement p WHERE p.kind = 'knowledge'
                                AND p.entry_id = k.id AND p.origin IN ('user', 'agent'))",
        )?;
        let rows = stmt.query_map(params![blob(&ws)], |r| {
            Ok(TextRow {
                kind: r.get(0)?,
                id: id_at(r, 1)?,
                title: r.get(2)?,
                text: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Ordnet ein Thema um (Feld) und liefert den Namen; für Verschieben und Zusammenlegen.
    pub fn topic_by_name_in_field(&self, ws: Id, field: &str, norm: &str) -> Result<Option<Id>> {
        Ok(self
            .conn
            .query_row(
                "SELECT e.id FROM topic_field tf JOIN entity e ON e.id = tf.topic_id
                  WHERE tf.owner_id = ?1 AND tf.field_id = ?2 AND e.norm_name = ?3
                    AND e.deleted_at IS NULL",
                params![blob(&ws), field, norm],
                |r| id_at(r, 0),
            )
            .optional()?)
    }

    /// Feld eines Themas.
    pub fn topic_field_of(&self, ws: Id, topic: Id) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT tf.field_id FROM topic_field tf JOIN entity e ON e.id = tf.topic_id
                  WHERE tf.owner_id = ?1 AND tf.topic_id = ?2 AND e.deleted_at IS NULL",
                params![blob(&ws), blob(&topic)],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Zuordnung eines Eintrags: (Thema, Feld, Herkunft).
    pub fn placement_of(&self, kind: &str, entry: Id) -> Result<Option<PlacementRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT topic_id, field_id, origin FROM entry_placement WHERE kind = ?1 AND entry_id = ?2",
                params![kind, blob(&entry)],
                |r| Ok((opt_id_at(r, 0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?)
    }

    pub fn clear_placement(&self, kind: &str, entry: Id) -> Result<()> {
        self.conn.execute(
            "DELETE FROM entry_placement WHERE kind = ?1 AND entry_id = ?2",
            params![kind, blob(&entry)],
        )?;
        Ok(())
    }
}

impl Repo<'_> {
    /// Erhöht die Version eines Eintrags, ohne `updated_at` oder den Pfad anzufassen.
    pub fn bump_entry_version(&self, ws: Id, kind: &str, entry: Id) -> Result<Option<i64>> {
        let table = match kind {
            "note" => "note",
            "knowledge" => "knowledge",
            _ => return Ok(None),
        };
        let n = self.conn.execute(
            &format!("UPDATE {table} SET version = version + 1 WHERE owner_id = ?1 AND id = ?2"),
            params![blob(&ws), blob(&entry)],
        )?;
        if n == 0 {
            return Ok(None);
        }
        Ok(Some(self.conn.query_row(
            &format!("SELECT version FROM {table} WHERE id = ?1"),
            params![blob(&entry)],
            |r| r.get(0),
        )?))
    }
}

impl Repo<'_> {
    /// Benennt eine Entität um (Name und normalisierter Name) und erhöht ihre Version.
    pub fn rename_entity(
        &self,
        ws: Id,
        id: Id,
        name: &str,
        norm: &str,
        ts: Timestamp,
    ) -> Result<i64> {
        self.conn.execute(
            "UPDATE entity SET name = ?3, norm_name = ?4, updated_at = ?5, version = version + 1
              WHERE owner_id = ?1 AND id = ?2 AND deleted_at IS NULL",
            params![blob(&ws), blob(&id), name, norm, ts],
        )?;
        Ok(self.conn.query_row(
            "SELECT version FROM entity WHERE id = ?1",
            params![blob(&id)],
            |r| r.get(0),
        )?)
    }

    /// Erhöht die Version einer Entität (Verschieben in ein anderes Feld).
    pub fn touch_entity(&self, ws: Id, id: Id, ts: Timestamp) -> Result<i64> {
        self.conn.execute(
            "UPDATE entity SET updated_at = ?3, version = version + 1
              WHERE owner_id = ?1 AND id = ?2 AND deleted_at IS NULL",
            params![blob(&ws), blob(&id), ts],
        )?;
        Ok(self.conn.query_row(
            "SELECT version FROM entity WHERE id = ?1",
            params![blob(&id)],
            |r| r.get(0),
        )?)
    }

    /// Wie viele Einträge liegen in diesem Thema?
    pub fn topic_entry_count(&self, topic: Id) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM entry_placement WHERE topic_id = ?1",
            params![blob(&topic)],
            |r| r.get(0),
        )?)
    }

    /// Feste Regeln, die auf dieses Thema zeigen, ziehen mit (neues Thema und dessen Feld).
    pub fn retarget_rules(
        &self,
        ws: Id,
        from: Id,
        into: Id,
        field: &str,
        ts: Timestamp,
    ) -> Result<usize> {
        Ok(self.conn.execute(
            "UPDATE placement_rule SET topic_id = ?3, field_id = ?4, updated_at = ?5,
                    version = version + 1
              WHERE owner_id = ?1 AND topic_id = ?2 AND deleted_at IS NULL",
            params![blob(&ws), blob(&from), blob(&into), field, ts],
        )?)
    }

    /// Setzt das Feld der Regeln eines Themas nach (Thema wurde verschoben).
    pub fn refield_rules(&self, ws: Id, topic: Id, field: &str, ts: Timestamp) -> Result<usize> {
        Ok(self.conn.execute(
            "UPDATE placement_rule SET field_id = ?3, updated_at = ?4, version = version + 1
              WHERE owner_id = ?1 AND topic_id = ?2 AND deleted_at IS NULL",
            params![blob(&ws), blob(&topic), field, ts],
        )?)
    }

    /// Alle Einträge von `from` wandern in `into`; ihre `version` bleibt. Anzahl.
    pub fn move_topic_entries(&self, from: Id, into: Id, ts: Timestamp) -> Result<usize> {
        Ok(self.conn.execute(
            "UPDATE entry_placement SET topic_id = ?2, updated_at = ?3 WHERE topic_id = ?1",
            params![blob(&from), blob(&into), ts],
        )?)
    }

    /// Entfernt die Themen-Zuordnung zum Feld (Thema wird gelöscht oder zusammengelegt).
    pub fn drop_topic_field(&self, topic: Id) -> Result<()> {
        self.conn.execute(
            "DELETE FROM topic_field WHERE topic_id = ?1",
            params![blob(&topic)],
        )?;
        Ok(())
    }
    // ---- Umbau von Feldern (ADR 0033) ----------------------------------------------------

    /// Gesperrte Einträge je Feld und Thema: (Thema, Feld, Anzahl).
    pub fn locked_by_field(&self, ws: Id) -> Result<Vec<LockedCount>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.topic_id, COALESCE(p.field_id, tf.field_id), COUNT(*)
               FROM entry_lock l
               JOIN entry_placement p ON p.kind = l.kind AND p.entry_id = l.entry_id
               LEFT JOIN topic_field tf ON tf.topic_id = p.topic_id
              WHERE l.owner_id = ?1 GROUP BY 1, 2",
        )?;
        let rows = stmt.query_map(params![blob(&ws)], |r| {
            Ok((opt_id_at(r, 0)?, r.get(1)?, r.get(2)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Welche Entitäten die Einträge eines Felds erwähnen: (Feld, Entität, Anzahl Einträge).
    pub fn field_mentions(&self, ws: Id) -> Result<Vec<(String, Id, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT COALESCE(p.field_id, tf.field_id), e.dst_id, COUNT(*)
               FROM entry_placement p
               LEFT JOIN topic_field tf ON tf.topic_id = p.topic_id
               JOIN edge e ON e.owner_id = p.owner_id AND e.src_kind = p.kind
                          AND e.src_id = p.entry_id AND e.relation = 'mentions'
                          AND e.dst_kind = 'entity'
              WHERE p.owner_id = ?1 AND COALESCE(p.field_id, tf.field_id) IS NOT NULL
              GROUP BY 1, 2",
        )?;
        let rows = stmt.query_map(params![blob(&ws)], |r| {
            Ok((r.get::<_, String>(0)?, id_at(r, 1)?, r.get::<_, i64>(2)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Die Einträge, die direkt in einem Feld liegen (nicht über ein Thema).
    pub fn direct_placements(&self, ws: Id, field: &str) -> Result<Vec<FullPlacement>> {
        let mut stmt = self.conn.prepare(
            "SELECT kind, entry_id, topic_id, field_id, origin, confidence, updated_at
               FROM entry_placement WHERE owner_id = ?1 AND field_id = ?2",
        )?;
        let rows = stmt.query_map(params![blob(&ws), field], placement_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_full_placement(
        &self,
        ws: Id,
        kind: &str,
        entry: Id,
    ) -> Result<Option<FullPlacement>> {
        Ok(self
            .conn
            .query_row(
                "SELECT kind, entry_id, topic_id, field_id, origin, confidence, updated_at
                   FROM entry_placement WHERE owner_id = ?1 AND kind = ?2 AND entry_id = ?3",
                params![blob(&ws), kind, blob(&entry)],
                placement_row,
            )
            .optional()?)
    }

    pub fn delete_placement(&self, ws: Id, kind: &str, entry: Id) -> Result<()> {
        self.conn.execute(
            "DELETE FROM entry_placement WHERE owner_id = ?1 AND kind = ?2 AND entry_id = ?3",
            params![blob(&ws), kind, blob(&entry)],
        )?;
        Ok(())
    }

    /// Schreibt eine Zuordnung genau so, wie sie war (Rücknahme eines Umbaus).
    pub fn restore_placement(&self, ws: Id, p: &FullPlacement) -> Result<()> {
        self.conn.execute(
            "INSERT INTO entry_placement
                 (owner_id, kind, entry_id, topic_id, field_id, origin, confidence, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (kind, entry_id) DO UPDATE SET topic_id = excluded.topic_id,
                 field_id = excluded.field_id, origin = excluded.origin,
                 confidence = excluded.confidence, updated_at = excluded.updated_at",
            params![
                blob(&ws),
                p.kind,
                blob(&p.entry_id),
                p.topic_id.map(|t| blob(&t).to_vec()),
                p.field_id,
                p.origin,
                p.confidence,
                p.updated_at
            ],
        )?;
        Ok(())
    }

    /// Feste Regeln, die auf ein Feld oder eines seiner Themen zeigen (Anzahl).
    pub fn field_rule_count(&self, ws: Id, field: &str) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM placement_rule
              WHERE owner_id = ?1 AND field_id = ?2 AND deleted_at IS NULL",
            params![blob(&ws), field],
            |r| r.get(0),
        )?)
    }

    pub fn insert_reshape(&self, ws: Id, r: &ReshapeRow) -> Result<()> {
        self.conn.execute(
            "INSERT INTO field_reshape (id, owner_id, kind, summary, undo, signature, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                blob(&r.id),
                blob(&ws),
                r.kind,
                r.summary,
                r.undo,
                r.signature,
                r.created_at
            ],
        )?;
        Ok(())
    }

    /// Die letzten Umbauten, neueste zuerst.
    pub fn list_reshapes(&self, ws: Id, limit: i64) -> Result<Vec<ReshapeRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, summary, undo, signature, created_at, undone_at
               FROM field_reshape WHERE owner_id = ?1
              ORDER BY created_at DESC, id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![blob(&ws), limit], reshape_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_reshape(&self, ws: Id, id: Id) -> Result<Option<ReshapeRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, kind, summary, undo, signature, created_at, undone_at
                   FROM field_reshape WHERE owner_id = ?1 AND id = ?2",
                params![blob(&ws), blob(&id)],
                reshape_row,
            )
            .optional()?)
    }

    pub fn mark_reshape_undone(&self, ws: Id, id: Id, ts: Timestamp) -> Result<()> {
        self.conn.execute(
            "UPDATE field_reshape SET undone_at = ?3 WHERE owner_id = ?1 AND id = ?2",
            params![blob(&ws), blob(&id), ts],
        )?;
        Ok(())
    }
}

fn placement_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<FullPlacement> {
    Ok(FullPlacement {
        kind: r.get(0)?,
        entry_id: id_at(r, 1)?,
        topic_id: opt_id_at(r, 2)?,
        field_id: r.get(3)?,
        origin: r.get(4)?,
        confidence: r.get(5)?,
        updated_at: r.get(6)?,
    })
}

fn reshape_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ReshapeRow> {
    Ok(ReshapeRow {
        id: id_at(r, 0)?,
        kind: r.get(1)?,
        summary: r.get(2)?,
        undo: r.get(3)?,
        signature: r.get(4)?,
        created_at: r.get(5)?,
        undone_at: r.get(6)?,
    })
}

impl Repo<'_> {
    /// Entfernt einen schon gelöschten Eintrag endgültig samt Text, Suchindex, Vektoren,
    /// Kanten, Revisionen und Zuordnung. Das Audit-Protokoll behält nur die ID.
    /// `false`, wenn es den Eintrag nicht gibt oder er nicht gelöscht ist.
    pub fn purge_entry(&self, ws: Id, kind: &str, id: Id) -> Result<bool> {
        let table = match kind {
            "note" => "note",
            "knowledge" => "knowledge",
            _ => return Ok(false),
        };
        let live: i64 = self.conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM {table} WHERE owner_id = ?1 AND id = ?2 AND deleted_at IS NOT NULL"
            ),
            params![blob(&ws), blob(&id)],
            |r| r.get(0),
        )?;
        if live == 0 {
            return Ok(false);
        }
        let (w, i) = (blob(&ws), blob(&id));
        self.conn.execute(
            "DELETE FROM chunk_vec WHERE rowid IN
                 (SELECT id FROM chunk WHERE owner_kind = ?1 AND owner_ref = ?2)",
            params![kind, i],
        )?;
        self.conn.execute(
            "DELETE FROM chunk WHERE owner_kind = ?1 AND owner_ref = ?2",
            params![kind, i],
        )?;
        for (k, c) in [("src_kind", "src_id"), ("dst_kind", "dst_id")] {
            self.conn.execute(
                &format!("DELETE FROM edge WHERE owner_id = ?1 AND {k} = ?2 AND {c} = ?3"),
                params![w, kind, i],
            )?;
        }
        self.conn.execute(
            "DELETE FROM revision WHERE owner_id = ?1 AND entity_kind = ?2 AND entity_id = ?3",
            params![w, kind, i],
        )?;
        self.conn.execute(
            "DELETE FROM entry_placement WHERE kind = ?1 AND entry_id = ?2",
            params![kind, i],
        )?;
        self.conn.execute(
            "DELETE FROM entry_read WHERE kind = ?1 AND entry_id = ?2",
            params![kind, i],
        )?;
        self.conn.execute(
            "DELETE FROM import_map WHERE owner_id = ?1 AND entity_id = ?2",
            params![w, i],
        )?;
        if table == "note" {
            self.conn
                .execute("DELETE FROM note_tag WHERE note_id = ?1", params![i])?;
        }
        self.conn.execute(
            &format!("DELETE FROM {table} WHERE owner_id = ?1 AND id = ?2"),
            params![w, i],
        )?;
        Ok(true)
    }
}

impl Repo<'_> {
    /// Alle Einträge in einem Thema als (Art, ID).
    pub fn topic_entries(&self, topic: Id) -> Result<Vec<(String, Id)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT kind, entry_id FROM entry_placement WHERE topic_id = ?1")?;
        let rows = stmt.query_map(params![blob(&topic)], |r| Ok((r.get(0)?, id_at(r, 1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
