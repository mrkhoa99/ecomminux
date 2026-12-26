//! Reads what other copies have cleared.

use std::time::Duration;

use sqlx::ConnectOptions;
use sqlx::postgres::PgConnection;
use tokio::time::{Instant, sleep, timeout};

use super::Cache;
use super::store::{Cleared, Moment};
use crate::command::Database;

/// Much shorter than the time for which the answers can be trusted, so that a slow look does not matter.
const LOOK_EVERY: Duration = Duration::from_millis(250);

/// After this time, the connection is lost.
const ANSWER_WITHIN: Duration = Duration::from_secs(3);

/// With more clears than this in one look, it is quicker to forget everything.
const MOST_CLEARS: i64 = 1000;
const MOST_TAGS: i64 = 10_000;

/// How often a copy asks whether it is time to remove old clears.
const REMOVE_EVERY: Duration = Duration::from_secs(60);

/// What a copy knows of the table.
#[derive(Default)]
struct Known {
    /// Everything that is visible in this snapshot was read. `None` before the first look.
    snapshot: Option<String>,
    /// How often old clears were removed.
    removals: i64,
}

impl Cache {
    /// Reads the clears for as long as the program runs. Without it, the cache keeps nothing.
    pub async fn follow(&self, database: &Database) {
        if self.store().is_off() {
            return std::future::pending().await;
        }
        let mut has_warned = false;
        loop {
            let Err(error) = self.read_clears(database, &mut has_warned).await;
            if !has_warned {
                has_warned = true;
                tracing::warn!(%error, "cannot read what was cleared, so no answers are kept");
            }
            sleep(LOOK_EVERY).await;
        }
    }

    async fn read_clears(
        &self,
        database: &Database,
        has_warned: &mut bool,
    ) -> Result<std::convert::Infallible, sqlx::Error> {
        let options = database.options().as_ref().clone();
        let options = options.application_name("ecomminux cache");
        let mut db = within(options.connect()).await?;
        // Each connection begins with nothing. It can lead to another server, where the numbers of transactions
        // mean something else.
        let mut known = Known::default();
        let mut removed: Option<Instant> = None;
        loop {
            let began = Moment::now();
            let cleared = within(look(&mut db, &mut known)).await?;
            self.store().looked(began, cleared);
            if std::mem::take(has_warned) {
                tracing::info!("answers are kept again");
            }
            if removed.is_none_or(|removed| removed.elapsed() >= REMOVE_EVERY) {
                within(remove_old_clears(&mut db)).await?;
                removed = Some(Instant::now());
            }
            sleep(LOOK_EVERY).await;
        }
    }
}

async fn within<T>(work: impl Future<Output = Result<T, sqlx::Error>>) -> Result<T, sqlx::Error> {
    let lost = |_| sqlx::Error::Io(std::io::ErrorKind::TimedOut.into());
    timeout(ANSWER_WITHIN, work).await.map_err(lost)?
}

/// Everything that was saved since the last look, in one statement and so in one snapshot.
async fn look(db: &mut PgConnection, known: &mut Known) -> Result<Cleared, sqlx::Error> {
    let (snapshot, removals, count, tags): (String, i64, i64, Vec<String>) = sqlx::query_as(
        "WITH clear AS (
             SELECT tags FROM kernel.cache_clear
             WHERE transaction >= pg_snapshot_xmin($1::text::pg_snapshot)
                 AND NOT pg_visible_in_snapshot(transaction, $1::text::pg_snapshot)
             LIMIT $2 + 1)
         SELECT pg_current_snapshot()::text, (SELECT number FROM kernel.cache_removal),
             (SELECT count(*) FROM clear),
             ARRAY(SELECT DISTINCT tag FROM clear, unnest(tags) AS tag LIMIT $3 + 1)",
    )
    .bind(&known.snapshot)
    .bind(MOST_CLEARS)
    .bind(MOST_TAGS)
    .fetch_one(db)
    .await?;
    // A removal takes what was visible at the one before. So after one, nothing is missed yet.
    let is_sure = known.snapshot.is_some() && removals - known.removals < 2;
    *known = Known {
        snapshot: Some(snapshot),
        removals,
    };
    let are_few = count <= MOST_CLEARS && i64::try_from(tags.len()).is_ok_and(|n| n <= MOST_TAGS);
    if is_sure && are_few {
        Ok(Cleared::Tags(tags))
    } else {
        Ok(Cleared::Everything)
    }
}

/// Only one copy does it, and only every 10 minutes.
async fn remove_old_clears(db: &mut PgConnection) -> Result<(), sqlx::Error> {
    sqlx::query(
        "WITH old AS (
             SELECT seen FROM kernel.cache_removal
             WHERE at < clock_timestamp() - interval '10 minutes' FOR UPDATE SKIP LOCKED
         ), removed AS (
             DELETE FROM kernel.cache_clear c USING old
             WHERE pg_visible_in_snapshot(c.transaction, old.seen))
         UPDATE kernel.cache_removal
         SET number = number + 1, seen = pg_current_snapshot(), at = clock_timestamp()
         FROM old",
    )
    .execute(db)
    .await?;
    Ok(())
}
