use std::time::Duration;

use serde::Serialize;

use crate::access::{Access, Caller, MAINTAIN};
use crate::command::{Command, CommandError, Database, Tx};

/// How long entries stay in the log, unless a shop chooses another time.
pub const KEEP_CHANGES: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Removing more at once would hold locks for longer.
const REMOVE_AT_ONCE: i64 = 10_000;

const CLEAN_UP: Caller = Caller::system("clean_up");

/// How far a reader is, for operators.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReaderStatus {
    pub name: String,
    /// `must_rebuild`, `rebuilding` or `following`.
    pub state: String,
    /// Changes that the reader has not finished.
    pub waiting: i64,
    /// Age of the oldest of them.
    pub oldest_seconds: Option<i64>,
}

impl Database {
    /// Every reader that ever started, and how far behind it is.
    pub async fn readers(&self) -> Result<Vec<ReaderStatus>, CommandError> {
        let rows: Vec<(String, String, i64, Option<i64>)> = sqlx::query_as(
            "SELECT r.name, r.state, w.waiting, w.oldest
             FROM kernel.reader r, LATERAL (
                 SELECT count(*) AS waiting,
                     extract(epoch FROM clock_timestamp() - min(c.saved_at))::bigint AS oldest
                 FROM kernel.change c
                 WHERE c.transaction >= pg_snapshot_xmin(r.done)
                     AND NOT pg_visible_in_snapshot(c.transaction, r.done)
                     AND (r.until IS NULL OR c.id > r.last_id
                         OR NOT pg_visible_in_snapshot(c.transaction, r.until))
                     AND (r.kinds = '{}' OR c.kind = ANY (r.kinds))
             ) w
             ORDER BY r.name",
        )
        .fetch_all(self.read())
        .await?;
        let status = |(name, state, waiting, oldest_seconds)| ReaderStatus {
            name,
            state,
            waiting,
            oldest_seconds,
        };
        Ok(rows.into_iter().map(status).collect())
    }

    /// Removes entries older than `keep`, and returns how many. A reader that had not finished one of
    /// them must rebuild.
    pub async fn remove_old_changes(&self, keep: Duration) -> Result<u64, CommandError> {
        let mut total = 0;
        loop {
            let removed = self.execute(&CLEAN_UP, &RemoveOldChanges { keep }).await?;
            total += removed.unsigned_abs();
            if removed < REMOVE_AT_ONCE {
                return Ok(total);
            }
        }
    }

    /// Forgets a reader that is no longer used.
    pub async fn remove_reader(&self, name: &str) -> Result<(), CommandError> {
        self.execute(&CLEAN_UP, &RemoveReader { name }).await
    }
}

struct RemoveOldChanges {
    keep: Duration,
}

impl Command for RemoveOldChanges {
    const NAME: &'static str = "kernel.remove_old_changes";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = i64;

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        tx.nothing_to_record();
        // Readers cannot move until this is saved, so their places below are the latest ones.
        sqlx::query("SELECT FROM kernel.reader ORDER BY name FOR UPDATE")
            .execute(tx.db())
            .await?;
        let removed = sqlx::query_scalar(
            "WITH removed AS (
                 DELETE FROM kernel.change WHERE id IN (
                     SELECT id FROM kernel.change
                     WHERE saved_at < clock_timestamp() - make_interval(secs => $1)
                     ORDER BY id LIMIT $2)
                 RETURNING id, transaction, kind
             ), missed AS (
                 UPDATE kernel.reader r SET state = 'must_rebuild'
                 WHERE EXISTS (
                     SELECT FROM removed c
                     WHERE NOT pg_visible_in_snapshot(c.transaction, r.done)
                         AND (r.until IS NULL OR c.id > r.last_id
                             OR NOT pg_visible_in_snapshot(c.transaction, r.until))
                         AND (r.kinds = '{}' OR c.kind = ANY (r.kinds)))
             )
             SELECT count(*) FROM removed",
        )
        .bind(self.keep.as_secs_f64())
        .bind(REMOVE_AT_ONCE)
        .fetch_one(tx.db())
        .await?;
        Ok(removed)
    }
}

struct RemoveReader<'a> {
    name: &'a str,
}

impl Command for RemoveReader<'_> {
    const NAME: &'static str = "kernel.remove_reader";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let removed = sqlx::query("DELETE FROM kernel.reader WHERE name = $1")
            .bind(self.name)
            .execute(tx.db())
            .await?;
        if removed.rows_affected() == 0 {
            return Err(CommandError::NotFound("reader"));
        }
        Ok(())
    }
}
