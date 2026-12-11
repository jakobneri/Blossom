//! Import-Zuordnung (ADR 0022): Quelle + Schlüssel → importiertes Objekt.

use super::*;

#[derive(Debug, Clone, PartialEq)]
pub struct ImportMapRow {
    pub entity_id: Id,
    pub content_hash: Option<String>,
    pub entity_version: Option<i64>,
}

impl Repo<'_> {
    pub fn import_map_get(
        &self,
        owner: Id,
        source_kind: &str,
        source_key: &str,
    ) -> Result<Option<ImportMapRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT entity_id, content_hash, entity_version FROM import_map
                 WHERE owner_id = ?1 AND source_kind = ?2 AND source_key = ?3",
                params![blob(&owner), source_kind, source_key],
                |r| {
                    Ok(ImportMapRow {
                        entity_id: id_at(r, 0)?,
                        content_hash: r.get(1)?,
                        entity_version: r.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    #[allow(clippy::too_many_arguments)] // eine Zeile der Tabelle
    pub fn import_map_put(
        &self,
        owner: Id,
        source_kind: &str,
        source_key: &str,
        entity_kind: &str,
        entity_id: Id,
        content_hash: Option<&str>,
        entity_version: Option<i64>,
        ts: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO import_map (owner_id, source_kind, source_key, entity_kind, entity_id,
                                     content_hash, entity_version, imported_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (owner_id, source_kind, source_key) DO UPDATE SET
                 entity_id = excluded.entity_id, content_hash = excluded.content_hash,
                 entity_version = excluded.entity_version, imported_at = excluded.imported_at",
            params![
                blob(&owner),
                source_kind,
                source_key,
                entity_kind,
                blob(&entity_id),
                content_hash,
                entity_version,
                ts
            ],
        )?;
        Ok(())
    }
}

/// Ein Import-Auftrag (Tabelle `import_job`).
#[derive(Debug, Clone, PartialEq)]
pub struct ImportJobRow {
    pub id: Id,
    pub source_kind: String,
    pub status: String,
    pub stats: String,
    pub error: Option<String>,
    pub created_at: Timestamp,
    pub finished_at: Option<Timestamp>,
}

fn job_from_row(r: &Row<'_>) -> rusqlite::Result<ImportJobRow> {
    Ok(ImportJobRow {
        id: id_at(r, 0)?,
        source_kind: r.get(1)?,
        status: r.get(2)?,
        stats: r.get(3)?,
        error: r.get(4)?,
        created_at: r.get(5)?,
        finished_at: r.get(6)?,
    })
}

const JOB_COLS: &str = "id, source_kind, status, stats, error, created_at, finished_at";

impl Repo<'_> {
    pub fn import_job_insert(
        &self,
        owner: Id,
        id: Id,
        source_kind: &str,
        ts: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO import_job (id, owner_id, source_kind, status, created_at)
             VALUES (?1, ?2, ?3, 'running', ?4)",
            params![blob(&id), blob(&owner), source_kind, ts],
        )?;
        Ok(())
    }

    pub fn import_job_update(
        &self,
        owner: Id,
        id: Id,
        status: &str,
        stats: &str,
        error: Option<&str>,
        finished_at: Option<Timestamp>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE import_job SET status = ?3, stats = ?4, error = ?5, finished_at = ?6
             WHERE id = ?1 AND owner_id = ?2",
            params![blob(&id), blob(&owner), status, stats, error, finished_at],
        )?;
        Ok(())
    }

    pub fn import_job_get(&self, owner: Id, id: Id) -> Result<Option<ImportJobRow>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {JOB_COLS} FROM import_job WHERE id = ?1 AND owner_id = ?2"),
                params![blob(&id), blob(&owner)],
                job_from_row,
            )
            .optional()?)
    }

    pub fn import_job_list(&self, owner: Id, limit: u32) -> Result<Vec<ImportJobRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {JOB_COLS} FROM import_job WHERE owner_id = ?1
             ORDER BY created_at DESC LIMIT ?2"
        ))?;
        let rows = stmt
            .query_map(params![blob(&owner), limit], job_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}

impl Repo<'_> {
    /// Nutzer einer Datenbank mit Anzahl lebender Notizen und Wissenseinträge, größte zuerst
    /// (für den Import aus einem Backup-Snapshot).
    pub fn owners_by_content(&self) -> Result<Vec<(Id, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT u.id,
                    (SELECT count(*) FROM note n WHERE n.owner_id = u.id AND n.deleted_at IS NULL)
                  + (SELECT count(*) FROM knowledge k WHERE k.owner_id = u.id AND k.deleted_at IS NULL)
             FROM user u ORDER BY 2 DESC",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((id_at(r, 0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}
