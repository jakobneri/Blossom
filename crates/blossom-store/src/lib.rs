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
    AuditRow, CallRow, ChunkHit, ClientRow, CodeRow, CodeSymbolSearchRow, EntityBrief, EntityKind,
    EntryFilter, EntryRow, FontRow, FullPlacement, GraphNodeRow, ImportJobRow, ImportMapRow,
    InviteRow, KnowledgeFilter, MemberRow, MembershipRow, MessageRow, MetricDailyRow, MetricRow,
    NewToken, NewestRow, NoteFilter, OAuthClientRow, PasskeyRow, PendingChunk, PlacementCount,
    ProposalRow, RemoteAgentGrantRow, RemoteInstanceRow, Repo, ReshapeRow, RevisionRow, RuleRow,
    SessionRow, TextRow, ThreadAgentRow, ThreadRow, TokenRow, TopicRow, UserRow, VecHit, Visible,
    WakeHookRow, WorkspaceRow,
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

/// Registriert `sqlite-vec` für alle danach geöffneten Verbindungen (einmal pro Prozess).
fn register_sqlite_vec() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // SAFETY: sqlite3_vec_init hat die Signatur eines SQLite-Extension-Einstiegspunkts
        // (sqlite3_loadext_entry); sqlite-vec ist gegen dieselbe, eingebettete SQLite gebaut.
        // auto_extension wird vor dem Öffnen jeder Verbindung einmalig gesetzt.
        #[allow(unsafe_code)]
        unsafe {
            rusqlite::ffi::sqlite3_auto_extension(Some(std::mem::transmute::<
                *const (),
                unsafe extern "C" fn(
                    *mut rusqlite::ffi::sqlite3,
                    *mut *mut std::os::raw::c_char,
                    *const rusqlite::ffi::sqlite3_api_routines,
                ) -> std::os::raw::c_int,
            >(
                sqlite_vec::sqlite3_vec_init as *const (),
            )));
        }
    });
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
        register_sqlite_vec();
        let conn = Connection::open(path)?;
        // WAL: Leser blockieren Schreiber nicht; NORMAL ist im WAL-Modus crash-sicher.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::init(conn)
    }

    /// Prüft eine Datenbankdatei (`PRAGMA integrity_check`) mit der eingebauten SQLite samt
    /// sqlite-vec, ohne Migration und ohne Schreibzugriff. Gibt `Ok(())` nur bei "ok" zurück,
    /// sonst die Meldungen von SQLite (Strukturhinweise, keine Eintragsinhalte).
    pub fn verify_file(path: &Path) -> Result<()> {
        register_sqlite_vec();
        let conn = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let mut stmt = conn.prepare("PRAGMA integrity_check")?;
        let lines: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<_, _>>()?;
        if lines.len() == 1 && lines[0] == "ok" {
            // Eine leere, gültige SQLite-Datei (falscher Pfad) besteht die Prüfung ebenfalls.
            if migrate::user_version(&conn)? == 0 {
                return Err(StoreError::Internal(
                    "database has no schema (user_version 0)".into(),
                ));
            }
            Ok(())
        } else {
            let shown: Vec<_> = lines.iter().take(20).cloned().collect();
            Err(StoreError::Internal(format!(
                "integrity_check reported problems: {}",
                shown.join("; ")
            )))
        }
    }

    /// Flüchtige Datenbank für Tests.
    pub fn open_in_memory() -> Result<Self> {
        register_sqlite_vec();
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        migrate::run(&mut conn)?;
        // Ein Import, der beim Beenden noch lief, wurde unterbrochen (ADR 0022).
        conn.execute(
            "UPDATE import_job SET status = 'failed', error = 'interrupted by restart'
             WHERE status = 'running'",
            [],
        )?;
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
