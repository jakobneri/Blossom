//! SQLite-Zugriff, Migrationen, FTS5, VectorStore-Trait + sqlite-vec-Implementierung.

mod migrate;
mod repo;

use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

use rusqlite::Connection;

pub use migrate::SCHEMA_VERSION;
pub use repo::{
    AuditRow, ChunkHit, ClientRow, CodeRow, EntityKind, KnowledgeFilter, NewToken, NoteFilter,
    OAuthClientRow, Repo, RevisionRow, SessionRow, TokenRow, UserRow,
};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("migration {version} ({name}) failed: {source}")]
    Migration {
        version: u32,
        name: &'static str,
        source: rusqlite::Error,
    },
    #[error(
        "database schema version {found} is newer than this blossomd supports ({supported}); refusing to start"
    )]
    SchemaTooNew { found: u32, supported: u32 },
    #[error("database connection poisoned by a panic")]
    Poisoned,
    #[error("row not found")]
    NotFound,
    #[error("{0}")]
    Internal(String),
}

impl StoreError {
    /// UNIQUE-, CHECK- oder Fremdschlüssel-Verletzung.
    pub fn is_constraint(&self) -> bool {
        matches!(
            self,
            StoreError::Sqlite(rusqlite::Error::SqliteFailure(e, _))
                if e.code == rusqlite::ErrorCode::ConstraintViolation
        )
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Zugriff auf die SQLite-Datei. Eine Verbindung genügt für einen Nutzer;
/// Aufrufer aus async-Code nutzen `spawn_blocking` für längere Abfragen.
#[derive(Debug)]
pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    /// Öffnet (oder erzeugt) die Datenbank und bringt das Schema auf den neuesten Stand.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        // WAL: Leser blockieren Schreiber nicht; NORMAL ist im WAL-Modus crash-sicher.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::init(conn)
    }

    /// Flüchtige Datenbank für Tests.
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        migrate::run(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn schema_version(&self) -> Result<u32> {
        migrate::user_version(&*self.conn()?)
    }

    /// Konsistente Kopie der Datenbank (`VACUUM INTO`), auch während der Server läuft.
    /// Die Zieldatei darf noch nicht existieren.
    pub fn snapshot(&self, dest: &Path) -> Result<()> {
        let dest = dest
            .to_str()
            .ok_or_else(|| StoreError::Internal("snapshot path is not valid UTF-8".into()))?;
        self.conn()?.execute("VACUUM INTO ?1", [dest])?;
        Ok(())
    }

    /// Leichter Lebenszeichen-Check für `/health`.
    pub fn ping(&self) -> Result<()> {
        self.conn()?.query_row("SELECT 1", [], |_| Ok(()))?;
        Ok(())
    }

    /// Lesezugriff ohne Transaktion.
    pub fn read<T, E: From<StoreError>>(
        &self,
        f: impl FnOnce(&Repo<'_>) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        let conn = self.conn()?;
        f(&Repo { conn: &conn })
    }

    /// Schreibzugriff in einer Transaktion: Commit bei `Ok`, Rollback bei `Err`.
    pub fn write<T, E: From<StoreError>>(
        &self,
        f: impl FnOnce(&Repo<'_>) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        let mut conn = self.conn()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(StoreError::from)?;
        let out = f(&Repo { conn: &tx })?;
        tx.commit().map_err(StoreError::from)?;
        Ok(out)
    }

    fn conn(&self) -> Result<MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| StoreError::Poisoned)
    }
}
