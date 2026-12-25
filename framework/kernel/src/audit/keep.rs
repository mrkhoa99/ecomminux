use std::time::Duration;

use crate::access::{Access, Caller, MAINTAIN};
use crate::command::{Command, CommandError, Database, Tx};

/// How long entries stay in the audit record, unless a shop chooses another time.
pub const KEEP_AUDIT: Duration = Duration::from_secs(365 * 24 * 60 * 60);

/// Removing more at once would take too long. An entry counts together with its changed records.
const REMOVE_AT_ONCE: i64 = 10_000;

const CLEAN_UP: Caller = Caller::system("clean_up");

impl Database {
    /// Removes entries older than `keep` from the audit record, and returns how many. This is the only
    /// way to remove an entry.
    pub async fn remove_old_audit(&self, keep: Duration) -> Result<u64, CommandError> {
        let mut total = 0;
        loop {
            let (removed, more) = self.execute(&CLEAN_UP, &RemoveOldAudit { keep }).await?;
            total += removed;
            if !more {
                return Ok(total);
            }
        }
    }
}

struct RemoveOldAudit {
    keep: Duration,
}

impl Command for RemoveOldAudit {
    const NAME: &'static str = "kernel.remove_old_audit";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    /// One entry can have very many changed records.
    const LIMIT: Duration = Duration::from_secs(60);
    /// How many entries were removed, and whether there may be more.
    type Output = (u64, bool);

    async fn run(&self, tx: &mut Tx) -> Result<(u64, bool), CommandError> {
        tx.nothing_to_record();
        // `rows_before` keeps one command small, but always lets it remove at least one entry.
        let removed = sqlx::query(
            "DELETE FROM kernel.audit WHERE id IN (
                 SELECT id FROM (
                     SELECT id, sum(1 + changes) OVER (ORDER BY ended_at, id) - 1 - changes
                         AS rows_before
                     FROM (
                         SELECT id, ended_at, changes FROM kernel.audit
                         WHERE ended_at < clock_timestamp() - make_interval(secs => $1)
                         ORDER BY ended_at, id LIMIT $2) oldest) counted
                 WHERE rows_before < $2)",
        )
        .bind(self.keep.as_secs_f64())
        .bind(REMOVE_AT_ONCE)
        .execute(tx.db())
        .await?
        .rows_affected();
        let more = removed > 0
            && sqlx::query_scalar(
                "SELECT EXISTS (SELECT FROM kernel.audit
                 WHERE ended_at < clock_timestamp() - make_interval(secs => $1))",
            )
            .bind(self.keep.as_secs_f64())
            .fetch_one(tx.db())
            .await?;
        Ok((removed, more))
    }
}
