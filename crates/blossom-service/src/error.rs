use blossom_domain::{Scope, ValidationError};
use blossom_store::StoreError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not found")]
    NotFound,
    #[error("missing or invalid credentials")]
    Unauthorized,
    #[error("this account is not allowed to sign in")]
    AccountNotAllowed,
    /// Versionskonflikt oder belegter Pfad. `current_version` hilft dem Client beim Neuladen.
    #[error("conflict: {message}")]
    Conflict {
        message: String,
        current_version: Option<i64>,
    },
    #[error("invalid input: {0}")]
    Validation(#[from] ValidationError),
    #[error("missing scope {}", .0.as_str())]
    Forbidden(Scope),
    #[error(transparent)]
    Store(StoreError),
}

impl From<StoreError> for Error {
    fn from(e: StoreError) -> Self {
        match e {
            StoreError::NotFound => Error::NotFound,
            other => Error::Store(other),
        }
    }
}

impl Error {
    pub(crate) fn conflict(message: impl Into<String>, current_version: Option<i64>) -> Self {
        Self::Conflict {
            message: message.into(),
            current_version,
        }
    }

    /// Für Aufrufer außerhalb des Service (z. B. abgebrochene Tasks).
    pub fn internal_task(message: impl std::fmt::Display) -> Self {
        Self::internal(message)
    }

    pub(crate) fn internal(message: impl std::fmt::Display) -> Self {
        Self::Store(StoreError::Internal(message.to_string()))
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Optimistic Locking: eine angegebene Version muss der aktuellen entsprechen.
pub(crate) fn check_version(expected: Option<i64>, current: i64) -> Result<()> {
    match expected {
        Some(v) if v != current => Err(Error::conflict(
            format!("version {v} is stale, current version is {current}"),
            Some(current),
        )),
        _ => Ok(()),
    }
}
