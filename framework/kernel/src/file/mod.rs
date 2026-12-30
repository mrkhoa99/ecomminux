//! Files of the modules. PostgreSQL knows every file, and the crate `ecomminux-files` keeps the bytes.
//!
//! A file is sent first, and a command then uses it. What nothing uses for a day is removed.

mod copies;
mod kind;
mod steps;
mod work;

use schemars::JsonSchema;
use serde::Serialize;
use sqlx::types::Json;

use crate::command::{CommandError, Database, Problems, Tx};

pub use copies::FileCopy;
pub use kind::{Accept, FileKind, FileType, LARGEST_FILE, MB};
pub use steps::{KEEP_UNUSED, StoredFile, Unfinished, Unused};
pub use work::{Doing, FetchFailure, Fetched, FileWork};

/// A file, for the answers of a module.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct File {
    pub id: i64,
    /// Such as `/files/3f0c...`. It never changes, and never gets other bytes.
    pub address: String,
    /// The name that the sender gave. Only for people.
    pub name: String,
    #[serde(rename = "type")]
    pub media_type: String,
    /// In bytes.
    pub size: i64,
    /// Of an image, in pixels, as a person sees it. `None` if it could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<i32>,
    /// Of an image, from small to large. Empty until they are ready.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub copies: Vec<FileCopy>,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    key: String,
    name: String,
    #[sqlx(rename = "type")]
    media_type: String,
    size: i64,
    width: Option<i32>,
    height: Option<i32>,
    #[sqlx(default)]
    copies: Option<Json<Vec<FileCopy>>>,
}

impl From<Row> for File {
    fn from(row: Row) -> Self {
        Self {
            id: row.id,
            address: format!("/files/{}", row.key),
            name: row.name,
            media_type: row.media_type,
            size: row.size,
            width: row.width,
            height: row.height,
            copies: row.copies.map(|copies| copies.0).unwrap_or_default(),
        }
    }
}

impl Tx {
    /// Uses a file that the same caller has sent. It is kept until
    /// [`release_file`](Self::release_file) is called as many times as this. Save the ID in the
    /// module's own table.
    ///
    /// `field` is the field of the command that has the ID, for the message to the caller.
    pub async fn use_file(
        &mut self,
        kind: &FileKind,
        field: &str,
        id: i64,
    ) -> Result<File, CommandError> {
        let sender = self.caller().to_string();
        // A clean-up either skips this row because of the lock, or has marked it before.
        let row: Option<Row> = sqlx::query_as(
            "UPDATE kernel.file SET uses = uses + 1, was_used = true, unused_since = NULL
             WHERE id = $1 AND kind = $2 AND sender = $3 AND state = 'sent'
             RETURNING id, key, name, type, size, width, height",
        )
        .bind(id)
        .bind(kind.name())
        .bind(sender)
        .fetch_optional(self.db())
        .await?;
        row.map(File::from).ok_or_else(|| {
            // It does not say why, because the file of somebody else is not the caller's business.
            let mut problems = Problems::default();
            let message = "There is no such file. Send it again";
            problems.add(field, "not_found", message);
            CommandError::Invalid(problems)
        })
    }

    /// The one of `among` that has exactly the same bytes as `id`.
    pub async fn same_file(&mut self, id: i64, among: &[i64]) -> Result<Option<i64>, CommandError> {
        let same = sqlx::query_scalar(
            "SELECT o.id FROM kernel.file n JOIN kernel.file o USING (fingerprint, size)
             WHERE n.id = $1 AND o.id = ANY ($2) AND o.id <> n.id ORDER BY o.id LIMIT 1",
        )
        .bind(id)
        .bind(among)
        .fetch_optional(self.db())
        .await?;
        Ok(same)
    }

    /// Ends one use of a file. After the last one, the file can still be read for a day, because a page
    /// that shows it may be open.
    pub async fn release_file(&mut self, kind: &FileKind, id: i64) -> Result<(), CommandError> {
        let done = sqlx::query(
            "UPDATE kernel.file SET uses = uses - 1,
                 unused_since = CASE WHEN uses = 1 THEN clock_timestamp() END
             WHERE id = $1 AND kind = $2 AND uses > 0",
        )
        .bind(id)
        .bind(kind.name())
        .execute(self.db())
        .await?;
        if done.rows_affected() == 0 {
            let text = format!("file {id} of the kind {} is not used", kind.name());
            return Err(CommandError::internal(text));
        }
        Ok(())
    }
}

impl Database {
    /// The files with these IDs, in the same order. Unknown ones are left out. It does not check who
    /// asks, so ask only for files of records that the caller may see.
    pub async fn files(&self, ids: &[i64]) -> Result<Vec<File>, CommandError> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT id, key, name, type, size, width, height, (
                 SELECT json_agg(json_build_object(
                     'address', '/files/' || c.key, 'width', c.width, 'height', c.height
                 ) ORDER BY c.width)
                 FROM kernel.file c WHERE c.copy_of = file.id) AS copies
             FROM unnest($1::bigint[]) WITH ORDINALITY AS wanted (id, place)
             JOIN kernel.file USING (id) WHERE state = 'sent' ORDER BY place",
        )
        .bind(ids)
        .fetch_all(self.read())
        .await?;
        Ok(rows.into_iter().map(File::from).collect())
    }
}
