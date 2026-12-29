use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller, MAINTAIN};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};

/// How long entries stay in the audit record, unless a shop chooses another time.
pub const KEEP_ENTRIES: Duration = Duration::from_secs(365 * 24 * 60 * 60);

/// Removing more at once would take too long. An entry counts together with its changed records.
const REMOVE_AT_ONCE: i64 = 10_000;

const CLEAN_UP: Caller = Caller::system("clean_up");

/// Removes entries older than `keep` from the audit record, and returns how many. This is the only way to remove an
/// entry.
pub async fn remove_old_entries(database: &Database, keep: Duration) -> Result<u64, CommandError> {
    let mut total = 0;
    loop {
        let remove = RemoveOldEntries { keep };
        let (removed, more) = database.execute(&CLEAN_UP, &remove).await?;
        total += removed;
        if !more {
            return Ok(total);
        }
    }
}

struct RemoveOldEntries {
    keep: Duration,
}

impl Command for RemoveOldEntries {
    const NAME: &'static str = "audit.remove_old_entries";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    /// One entry can have very many changed records.
    const LIMIT: Duration = Duration::from_secs(60);
    /// How many entries were removed, and whether there may be more.
    type Output = (u64, bool);

    async fn run(&self, tx: &mut Tx) -> Result<(u64, bool), CommandError> {
        tx.nothing_to_record();
        // `rows_before` keeps one command small, but always lets it remove at least one entry.
        let removed = sqlx::query(
            "DELETE FROM audit.entry WHERE id IN (
                 SELECT id FROM (
                     SELECT id, sum(1 + changes) OVER (ORDER BY ended_at, id) - 1 - changes
                         AS rows_before
                     FROM (
                         SELECT id, ended_at, changes FROM audit.entry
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
                "SELECT EXISTS (SELECT FROM audit.entry
                 WHERE ended_at < clock_timestamp() - make_interval(secs => $1))",
            )
            .bind(self.keep.as_secs_f64())
            .fetch_one(tx.db())
            .await?;
        Ok((removed, more))
    }
}
