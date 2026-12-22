//! Eigene Schriften je Nutzer (S1b).

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontRow {
    pub id: Id,
    pub name: String,
    pub format: String,
    pub size: i64,
    pub created_at: Timestamp,
}

impl Repo<'_> {
    /// Schriften eines Nutzers ohne Dateiinhalt, älteste zuerst.
    pub fn list_fonts(&self, owner: Id) -> Result<Vec<FontRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, format, size, created_at FROM font
             WHERE owner_id = ?1 ORDER BY created_at, id",
        )?;
        let rows = stmt.query_map([blob(&owner)], font_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Anzahl der Schriften des Nutzers und Gesamtgröße aller Schriften der Instanz.
    pub fn font_usage(&self, owner: Id) -> Result<(i64, i64)> {
        Ok(self.conn.query_row(
            "SELECT (SELECT count(*) FROM font WHERE owner_id = ?1),
                    (SELECT coalesce(sum(size), 0) FROM font)",
            [blob(&owner)],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    /// Ob es den Schlüssel (Name ohne Groß-/Kleinschreibung) beim Nutzer schon gibt.
    pub fn font_name_taken(&self, owner: Id, name_key: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM font WHERE owner_id = ?1 AND name_key = ?2)",
            params![blob(&owner), name_key],
            |r| r.get(0),
        )?)
    }

    #[allow(clippy::too_many_arguments)] // eine Zeile der Tabelle
    pub fn insert_font(
        &self,
        id: Id,
        owner: Id,
        name: &str,
        name_key: &str,
        format: &str,
        data: &[u8],
        now: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO font (id, owner_id, name, name_key, format, size, data, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                blob(&id),
                blob(&owner),
                name,
                name_key,
                format,
                data.len() as i64,
                data,
                now
            ],
        )?;
        Ok(())
    }

    /// Eine Schrift mit Dateiinhalt.
    pub fn font_with_data(&self, owner: Id, id: Id) -> Result<Option<(FontRow, Vec<u8>)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, name, format, size, created_at, data FROM font
                 WHERE owner_id = ?1 AND id = ?2",
                params![blob(&owner), blob(&id)],
                |r| Ok((font_row(r)?, r.get(5)?)),
            )
            .optional()?)
    }

    pub fn font_exists(&self, owner: Id, id: Id) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM font WHERE owner_id = ?1 AND id = ?2)",
            params![blob(&owner), blob(&id)],
            |r| r.get(0),
        )?)
    }

    /// `true`, wenn es die Schrift gab.
    pub fn delete_font(&self, owner: Id, id: Id) -> Result<bool> {
        let n = self.conn.execute(
            "DELETE FROM font WHERE owner_id = ?1 AND id = ?2",
            params![blob(&owner), blob(&id)],
        )?;
        Ok(n > 0)
    }
}

fn font_row(r: &Row<'_>) -> rusqlite::Result<FontRow> {
    Ok(FontRow {
        id: id_at(r, 0)?,
        name: r.get(1)?,
        format: r.get(2)?,
        size: r.get(3)?,
        created_at: r.get(4)?,
    })
}
