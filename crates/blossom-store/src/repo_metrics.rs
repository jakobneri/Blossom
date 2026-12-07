//! Statistik (ADR 0005): Rohwerte schreiben, verdichten, lesen.

use super::*;

/// Ein Messwert. `kind`: `http`, `mcp`, `search`, `embed_load`, `embed_unload`, `embed_batch`.
#[derive(Debug, Clone, PartialEq)]
pub struct MetricRow {
    pub owner_id: Option<Id>,
    pub ts: Timestamp,
    pub kind: String,
    pub name: String,
    pub client_id: Option<Id>,
    pub duration_us: i64,
    pub ok: bool,
    /// Suche: Treffer; Embedding-Batch: Abschnitte.
    pub hits: Option<i64>,
    /// Suche: Länge der Anfrage in Zeichen; Embedding: RSS in Bytes.
    pub size: Option<i64>,
    /// Suche: Treffer nur aus Vektoren (`-1`: ohne Vektoren gesucht).
    pub extra: Option<i64>,
    /// Suche: Suchtext (falls `metrics.store_queries`).
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MetricDailyRow {
    pub day: i64,
    pub kind: String,
    pub name: String,
    pub client_id: Option<Id>,
    pub count: i64,
    pub errors: i64,
    pub duration_sum_us: i64,
    pub duration_max_us: i64,
}

impl MetricRow {
    /// Neuer Messwert ohne Zusatzfelder.
    pub fn new(kind: &str, name: impl Into<String>, duration_us: i64, ok: bool) -> Self {
        Self {
            owner_id: None,
            ts: blossom_domain::now(),
            kind: kind.to_owned(),
            name: name.into(),
            client_id: None,
            duration_us,
            ok,
            hits: None,
            size: None,
            extra: None,
            text: None,
        }
    }

    pub fn by(mut self, actor: Option<(Id, Option<Id>)>) -> Self {
        if let Some((owner, client)) = actor {
            self.owner_id = Some(owner);
            self.client_id = client;
        }
        self
    }
}

const DAY_MS: i64 = 86_400_000;

impl Repo<'_> {
    pub fn insert_metrics(&self, rows: &[MetricRow]) -> Result<()> {
        let mut stmt = self.conn.prepare(
            "INSERT INTO metric (owner_id, ts, kind, name, client_id, duration_us, ok, hits,
                                 size, extra, text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )?;
        for r in rows {
            stmt.execute(params![
                r.owner_id.as_ref().map(blob),
                r.ts,
                r.kind,
                r.name,
                r.client_id.as_ref().map(blob),
                r.duration_us,
                r.ok,
                r.hits,
                r.size,
                r.extra,
                r.text,
            ])?;
        }
        Ok(())
    }

    /// Rohwerte vor `before` zu Tageswerten verdichten und löschen.
    pub fn compact_metrics(&self, before: Timestamp) -> Result<usize> {
        self.conn.execute(
            "INSERT INTO metric_daily (day, owner_id, kind, name, client_id, count, errors,
                                       duration_sum_us, duration_max_us)
             SELECT ts / ?2 * ?2, owner_id, kind, name, client_id, count(*), sum(ok = 0),
                    sum(duration_us), max(duration_us)
             FROM metric WHERE ts < ?1
             GROUP BY ts / ?2, owner_id, kind, name, client_id
             ON CONFLICT (day, ifnull(owner_id, x''), kind, name, ifnull(client_id, x''))
             DO UPDATE SET count = count + excluded.count, errors = errors + excluded.errors,
                           duration_sum_us = duration_sum_us + excluded.duration_sum_us,
                           duration_max_us = max(duration_max_us, excluded.duration_max_us)",
            params![before, DAY_MS],
        )?;
        Ok(self
            .conn
            .execute("DELETE FROM metric WHERE ts < ?1", params![before])?)
    }

    /// Rohwerte ab `since`; Owner `None` (z. B. Login-Anfragen) zählt mit.
    pub fn metrics_since(&self, owner: Id, since: Timestamp) -> Result<Vec<MetricRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT owner_id, ts, kind, name, client_id, duration_us, ok, hits, size, extra, text
             FROM metric WHERE ts >= ?2 AND (owner_id = ?1 OR owner_id IS NULL)
             ORDER BY ts",
        )?;
        let rows = stmt
            .query_map(params![blob(&owner), since], |r| {
                Ok(MetricRow {
                    owner_id: opt_id_at(r, 0)?,
                    ts: r.get(1)?,
                    kind: r.get(2)?,
                    name: r.get(3)?,
                    client_id: opt_id_at(r, 4)?,
                    duration_us: r.get(5)?,
                    ok: r.get(6)?,
                    hits: r.get(7)?,
                    size: r.get(8)?,
                    extra: r.get(9)?,
                    text: r.get(10)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn metrics_daily(&self, owner: Id) -> Result<Vec<MetricDailyRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT day, kind, name, client_id, count, errors, duration_sum_us, duration_max_us
             FROM metric_daily WHERE owner_id = ?1 OR owner_id IS NULL ORDER BY day",
        )?;
        let rows = stmt
            .query_map(params![blob(&owner)], |r| {
                Ok(MetricDailyRow {
                    day: r.get(0)?,
                    kind: r.get(1)?,
                    name: r.get(2)?,
                    client_id: opt_id_at(r, 3)?,
                    count: r.get(4)?,
                    errors: r.get(5)?,
                    duration_sum_us: r.get(6)?,
                    duration_max_us: r.get(7)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Neu angelegte Notizen und Wissenseinträge je Tag (UTC) ab `since`.
    pub fn created_per_day(&self, owner: Id, since: Timestamp) -> Result<Vec<(i64, i64, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT day, sum(n), sum(k) FROM (
                 SELECT created_at / ?3 * ?3 AS day, 1 AS n, 0 AS k FROM note
                 WHERE owner_id = ?1 AND created_at >= ?2
                 UNION ALL
                 SELECT created_at / ?3 * ?3, 0, 1 FROM knowledge
                 WHERE owner_id = ?1 AND created_at >= ?2
             ) GROUP BY day ORDER BY day",
        )?;
        let rows = stmt
            .query_map(params![blob(&owner), since, DAY_MS], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Bestand: Notizen, Wissen, Entitäten, Kanten (ohne Gelöschtes).
    pub fn totals(&self, owner: Id) -> Result<[i64; 4]> {
        Ok(self.conn.query_row(
            "SELECT
               (SELECT count(*) FROM note WHERE owner_id = ?1 AND deleted_at IS NULL),
               (SELECT count(*) FROM knowledge WHERE owner_id = ?1 AND deleted_at IS NULL),
               (SELECT count(*) FROM entity WHERE owner_id = ?1 AND deleted_at IS NULL),
               (SELECT count(*) FROM edge WHERE owner_id = ?1)",
            params![blob(&owner)],
            |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?]),
        )?)
    }
}
