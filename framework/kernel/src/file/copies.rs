//! Smaller copies of images. They are files like all others, and belong to their original.

use std::fmt;
use std::pin::Pin;

use serde::{Deserialize, Serialize};
use sqlx::postgres::PgConnection;

use super::{FileKind, KEEP_UNUSED, StoredFile};
use crate::command::{CommandError, Database, Tx};
use crate::job::Work;

/// A smaller copy of an image, always as WebP.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileCopy {
    /// Such as `/files/3f0c...`. It never changes, and never gets other bytes.
    pub address: String,
    pub width: i32,
    pub height: i32,
}

/// What [`MakeCopies::make`] returns: the IDs of the new files.
pub type Making<'a> = Pin<Box<dyn Future<Output = Result<Vec<i64>, CommandError>> + Send + 'a>>;

/// Makes smaller images. The crate `ecomminux-files` does it, and jobs use it through
/// [`Work::make_copies`].
pub trait MakeCopies: fmt::Debug + Send + Sync {
    fn make<'a>(
        &'a self,
        work: &'a Work,
        kind: &'a FileKind,
        file: i64,
        widths: &'a [u32],
    ) -> Making<'a>;
}

impl Tx {
    /// Connects copies with their original, instead of the ones before. `false` if the original is gone,
    /// and then the clean-up also removes the copies. `copies` come from [`Work::make_copies`] of the
    /// same job.
    ///
    /// Only for public kinds. A module is not asked who may read a copy.
    pub async fn connect_copies(
        &mut self,
        kind: &FileKind,
        original: i64,
        copies: &[i64],
    ) -> Result<bool, CommandError> {
        let sender = self.caller().to_string();
        // The clean-up skips a locked row, so it cannot take the original in between.
        let sql =
            "SELECT FROM kernel.file WHERE id = $1 AND kind = $2 AND state = 'sent' FOR UPDATE";
        let found = sqlx::query(sql)
            .bind(original)
            .bind(kind.name())
            .fetch_optional(self.db())
            .await?;
        if found.is_none() {
            return Ok(false);
        }
        // Somebody may still use their addresses, so they stay for a while.
        sqlx::query(
            "UPDATE kernel.file SET copy_of = NULL, uses = 0, unused_since = clock_timestamp()
             WHERE copy_of = $1",
        )
        .bind(original)
        .execute(self.db())
        .await?;
        let connected = sqlx::query(
            "UPDATE kernel.file SET copy_of = $1, uses = 1, was_used = true, unused_since = NULL
             WHERE id = ANY ($2) AND kind = $3 AND sender = $4 AND state = 'sent' AND uses = 0",
        )
        .bind(original)
        .bind(copies)
        .bind(kind.name())
        .bind(sender)
        .execute(self.db())
        .await?;
        if connected.rows_affected() != copies.len() as u64 {
            return Err(CommandError::internal("a copy of an image is gone"));
        }
        Ok(true)
    }
}

/// The clean-up has taken these originals. Their copies can go at once.
pub(super) async fn release(db: &mut PgConnection, originals: &[i64]) -> Result<(), CommandError> {
    sqlx::query(
        "UPDATE kernel.file SET copy_of = NULL, uses = 0,
             unused_since = clock_timestamp() - make_interval(secs => $2)
         WHERE copy_of = ANY ($1)",
    )
    .bind(originals)
    .bind(KEEP_UNUSED.as_secs_f64())
    .execute(db)
    .await?;
    Ok(())
}

impl Database {
    /// For making copies. `None` if the file is gone.
    pub async fn stored_file_of(
        &self,
        kind: &FileKind,
        id: i64,
    ) -> Result<Option<StoredFile>, CommandError> {
        let sql = "SELECT * FROM kernel.file WHERE id = $1 AND kind = $2 AND state = 'sent'";
        let file = sqlx::query_as(sql)
            .bind(id)
            .bind(kind.name())
            .fetch_optional(self.read())
            .await?;
        Ok(file)
    }
}
