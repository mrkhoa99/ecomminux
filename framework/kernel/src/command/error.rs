use std::fmt;

use sqlx::error::DatabaseError;
use sqlx::postgres::{PgDatabaseError, PgSeverity};

use super::Problems;

/// Why a command did not succeed. This call saved nothing, except perhaps with `UnknownResult`.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CommandError {
    #[error("the input is not valid")]
    Invalid(Problems),
    /// Names the missing permission, such as `catalog.edit`, or `owner` when only an owner may do it.
    #[error("not allowed: this needs \"{0}\"")]
    NotAllowed(String),
    /// The access key is unknown, expired or cancelled, or the caller is switched off. It does not say
    /// which, because that would help someone who tries keys.
    #[error("the caller is not known or no longer active")]
    UnknownCaller,
    /// Names the kind of record, such as `product`.
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("{0}")]
    Conflict(&'static str),
    /// The caller has already used this retry key for another request. Nothing was changed.
    #[error("this retry key was used for another request")]
    KeyReused,
    /// The request was done, but a newer program cannot read the saved answer.
    #[error("this request was already done, and its answer can no longer be read")]
    AlreadyDone,
    #[error("{0}, try again later")]
    Temporary(Temporary),
    #[error("the connection was lost while saving, so the change may or may not be saved")]
    UnknownResult,
    #[error("internal error")]
    Internal(Internal),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Temporary {
    #[error("it took too long")]
    TimeLimit,
    #[error("other changes were in the way")]
    Busy,
    #[error("the database is not available")]
    Unavailable,
    #[error("the file storage is not available")]
    Storage,
    #[error("too many files are being sent")]
    TooManyFiles,
    #[error("too many loads are running")]
    TooManyLoads,
    /// For work with a service that is not part of the shop.
    #[error("a service outside the shop did not answer")]
    Outside,
}

/// A mistake in our code. The text is for the log, so it must not contain personal data.
#[derive(Clone, PartialEq, Eq)]
pub struct Internal(String);

impl Internal {
    pub(crate) fn text(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Internal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// PostgreSQL refuses everything after an error, until the transaction ends.
const IGNORED: &str = "the command ignored a database error";

impl CommandError {
    /// `text` goes to the log, and callers never see it. Do not put input or personal data in it.
    pub fn internal(text: impl Into<String>) -> Self {
        Self::Internal(Internal(text.into()))
    }

    /// A stable word for the kind of error.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "invalid_input",
            Self::NotAllowed(_) => "not_allowed",
            Self::UnknownCaller => "unknown_caller",
            Self::NotFound(_) => "not_found",
            Self::Conflict(_) => "conflict",
            Self::KeyReused => "key_reused",
            Self::AlreadyDone => "already_done",
            Self::Temporary(_) => "temporary",
            Self::UnknownResult => "unknown_result",
            Self::Internal(_) => "internal",
        }
    }

    /// Did an earlier statement fail, and nobody said so?
    pub(crate) fn is_after_ignored(&self) -> bool {
        matches!(self, Self::Internal(internal) if internal.0 == IGNORED)
    }

    /// Trying again at once can help only when nothing was saved and the cause may be gone.
    pub(super) fn can_retry(&self) -> bool {
        matches!(
            self,
            Self::Temporary(Temporary::Busy | Temporary::Unavailable)
        )
    }

    /// An error while saving. A normal database error means that nothing was saved. If the connection
    /// ended, the answer was lost, and the change may be saved.
    pub(super) fn while_saving(error: sqlx::Error) -> Self {
        let ended = match &error {
            sqlx::Error::Database(error) => error
                .try_downcast_ref::<PgDatabaseError>()
                .is_none_or(|e| matches!(e.severity(), PgSeverity::Fatal | PgSeverity::Panic)),
            _ => true,
        };
        if ended {
            Self::UnknownResult
        } else {
            error.into()
        }
    }
}

impl From<sqlx::Error> for CommandError {
    fn from(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::Database(error) => from_database(&*error),
            sqlx::Error::Io(_) | sqlx::Error::PoolClosed | sqlx::Error::WorkerCrashed => {
                Self::Temporary(Temporary::Unavailable)
            }
            sqlx::Error::PoolTimedOut => Self::Temporary(Temporary::Busy),
            // The error inside can repeat the value.
            sqlx::Error::ColumnDecode { index, .. } => {
                Self::internal(format!("cannot read column {index}"))
            }
            sqlx::Error::Decode(_) => Self::internal("cannot read a value"),
            sqlx::Error::Encode(_) => Self::internal("cannot send a value"),
            other => Self::internal(other.to_string()),
        }
    }
}

fn from_database(error: &dyn DatabaseError) -> CommandError {
    let code = error.code().unwrap_or_default();
    match &*code {
        // Serialization conflict, deadlock, lock not available, too many connections.
        "40001" | "40P01" | "55P03" | "53300" => CommandError::Temporary(Temporary::Busy),
        // Transaction time limit, cancelled query.
        "25P04" | "57014" => CommandError::Temporary(Temporary::TimeLimit),
        // The server is stopping or starting, or the connection was ended.
        "57P01" | "57P02" | "57P03" => CommandError::Temporary(Temporary::Unavailable),
        "25P02" => CommandError::internal(IGNORED),
        _ => {
            let mut text = format!("database error {code}");
            if let Some(constraint) = error.constraint() {
                text += &format!(", constraint {constraint}");
            }
            // Errors in the SQL itself name tables and columns. Other messages can contain values.
            if code.starts_with("42") {
                text += &format!(": {}", error.message());
            }
            CommandError::internal(text)
        }
    }
}
