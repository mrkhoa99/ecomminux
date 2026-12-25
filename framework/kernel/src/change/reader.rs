use std::time::{Duration, UNIX_EPOCH};

use sqlx::postgres::PgConnection;
use sqlx::{ConnectOptions, PgExecutor};
use tokio::time::timeout;

use super::Change;
use crate::access::{Access, Caller};
use crate::command::{Command, CommandError, Database, Temporary, Tx};

/// The longest wait for one answer about the log or the position.
const ANSWER_WITHIN: Duration = Duration::from_secs(10);

const MOVED: CommandError =
    CommandError::Conflict("the reader must rebuild, or another copy moved it");

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ReaderError {
    /// The reader is new, or it missed changes. See [`Reader::begin_rebuild`].
    #[error("the reader must rebuild before it can follow changes")]
    MustRebuild,
    #[error(transparent)]
    Command(#[from] CommandError),
}

impl From<sqlx::Error> for ReaderError {
    fn from(error: sqlx::Error) -> Self {
        Self::Command(error.into())
    }
}

/// Follows the change log under a name. While it exists, no other copy can use the same name.
#[derive(Debug)]
pub struct Reader {
    name: &'static str,
    database: Database,
    /// Holds the lock on the name. The lock ends with the connection, also after a crash.
    connection: PgConnection,
}

/// The next changes for a reader. Finish it, or the same changes come again.
#[derive(Clone, Debug)]
pub struct Batch {
    changes: Vec<Change>,
    reader: &'static str,
    moves: i64,
    until: String,
    /// More of this part may follow.
    more: bool,
}

impl Batch {
    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// Moves the reader behind this batch, unless something else changed its place.
    async fn save(&self, connection: impl PgExecutor<'_>) -> Result<(), CommandError> {
        let Some(last) = self.changes.last() else {
            return Ok(());
        };
        let last = self.more.then_some(last.id);
        move_reader(connection, self.reader, self.moves, &self.until, last).await
    }
}

/// With `last_id`, the reader stays in the part that ends at `until`. Without it, the part is done.
async fn move_reader(
    connection: impl PgExecutor<'_>,
    name: &str,
    moves: i64,
    until: &str,
    last_id: Option<i64>,
) -> Result<(), CommandError> {
    let moved = sqlx::query(
        "UPDATE kernel.reader SET moves = moves + 1, last_id = coalesce($4, 0),
             done = CASE WHEN $4 IS NULL THEN $3::pg_snapshot ELSE done END,
             until = CASE WHEN $4 IS NULL THEN NULL ELSE $3::pg_snapshot END
         WHERE name = $1 AND moves = $2 AND state = 'following'",
    )
    .bind(name)
    .bind(moves)
    .bind(until)
    .bind(last_id)
    .execute(connection)
    .await?;
    if moved.rows_affected() == 1 {
        Ok(())
    } else {
        Err(MOVED)
    }
}

impl Database {
    /// Starts to follow the kinds in `kinds`, or every kind if it is empty. Returns `None` while
    /// another copy uses the name. A new reader must rebuild first.
    ///
    /// This needs a direct connection to PostgreSQL, not a pooler that shares connections between
    /// transactions.
    pub async fn reader(
        &self,
        name: &'static str,
        kinds: &[&str],
    ) -> Result<Option<Reader>, ReaderError> {
        within(async {
            let mut connection = self.options().connect().await?;
            let locked: bool = sqlx::query_scalar(
                "SELECT pg_try_advisory_lock(hashtextextended('kernel.reader ' || $1, 0))",
            )
            .bind(name)
            .fetch_one(&mut connection)
            .await?;
            if !locked {
                return Ok(None);
            }
            // An unfinished rebuild starts again. So does a reader that asks for a new kind, because
            // it passed over the earlier entries of that kind.
            sqlx::query(
                "INSERT INTO kernel.reader AS old (name, kinds, state, done)
                 VALUES ($1, $2, 'must_rebuild', pg_current_snapshot())
                 ON CONFLICT (name) DO UPDATE SET kinds = $2, state = CASE
                     WHEN old.state = 'following'
                         AND (old.kinds = '{}' OR ($2 <> '{}' AND $2 <@ old.kinds))
                     THEN 'following' ELSE 'must_rebuild' END",
            )
            .bind(name)
            .bind(kinds)
            .execute(&mut connection)
            .await?;
            Ok(Some(Reader {
                name,
                database: self.clone(),
                connection,
            }))
        })
        .await
    }
}

impl Reader {
    /// The next changes, at most `limit`. An empty batch means that there is nothing new.
    pub async fn next(&mut self, limit: u32) -> Result<Batch, ReaderError> {
        within(self.find_next(limit.max(1))).await
    }

    async fn find_next(&mut self, limit: u32) -> Result<Batch, ReaderError> {
        loop {
            let place: Option<(String, i64, Option<String>, i64)> = sqlx::query_as(
                "SELECT state, moves, until::text, last_id FROM kernel.reader WHERE name = $1",
            )
            .bind(self.name)
            .fetch_optional(&mut self.connection)
            .await?;
            let (moves, until, last_id) = match place {
                Some((state, moves, until, last_id)) if state == "following" => {
                    (moves, until, last_id)
                }
                _ => return Err(ReaderError::MustRebuild),
            };
            let unfinished = until.is_some();
            let until = match until {
                Some(until) => until,
                None => {
                    sqlx::query_scalar("SELECT pg_current_snapshot()::text")
                        .fetch_one(&mut self.connection)
                        .await?
                }
            };
            let changes = self.changes(&until, last_id, limit).await?;
            if changes.is_empty() && (unfinished || self.passed_over_entries().await?) {
                // Without this, the same entries of other kinds would be looked at every time.
                move_reader(&mut self.connection, self.name, moves, &until, None).await?;
                if unfinished {
                    continue;
                }
            }
            return Ok(Batch {
                more: changes.len() == limit as usize,
                changes,
                reader: self.name,
                moves,
                until,
            });
        }
    }

    /// Entries that are saved in `until` and were not yet saved in `done`. A command that is still
    /// open is in neither, so its entries come in a later part. IDs are in the right order for each
    /// record, because a command writes its entries while it holds the locks of its records.
    async fn changes(
        &mut self,
        until: &str,
        last_id: i64,
        limit: u32,
    ) -> Result<Vec<Change>, sqlx::Error> {
        let rows: Vec<(i64, String, i64, String, i64)> = sqlx::query_as(
            "SELECT c.id, c.kind, c.record_id, c.action,
                 (extract(epoch FROM c.saved_at) * 1000000)::bigint
             FROM kernel.change c, kernel.reader r
             WHERE r.name = $1 AND c.id > $3
                 AND c.transaction >= pg_snapshot_xmin(r.done)
                 AND c.transaction < pg_snapshot_xmax($2::pg_snapshot)
                 AND NOT pg_visible_in_snapshot(c.transaction, r.done)
                 AND pg_visible_in_snapshot(c.transaction, $2::pg_snapshot)
                 AND (r.kinds = '{}' OR c.kind = ANY (r.kinds))
             ORDER BY c.id LIMIT $4",
        )
        .bind(self.name)
        .bind(until)
        .bind(last_id)
        .bind(i64::from(limit))
        .fetch_all(&mut self.connection)
        .await?;
        let change = |(id, kind, record_id, action, microseconds): (_, _, _, _, i64)| Change {
            id,
            kind,
            record_id,
            action,
            saved_at: UNIX_EPOCH + Duration::from_micros(microseconds.unsigned_abs()),
        };
        Ok(rows.into_iter().map(change).collect())
    }

    async fn passed_over_entries(&mut self) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM kernel.change WHERE transaction >=
                 (SELECT pg_snapshot_xmin(done) FROM kernel.reader WHERE name = $1))",
        )
        .bind(self.name)
        .fetch_one(&mut self.connection)
        .await
    }

    /// Finishes a batch after work outside the database, such as a web request. If the program stops
    /// before this is saved, the batch comes again.
    pub async fn finish(&mut self, batch: &Batch) -> Result<(), ReaderError> {
        within(async { Ok(batch.save(&mut self.connection).await?) }).await
    }

    /// Runs a command and finishes the batch in the same transaction, so the command's changes are
    /// saved exactly once. The caller is the system, with the name of the reader.
    pub async fn finish_with<C: Command>(
        &mut self,
        batch: &Batch,
        command: &C,
    ) -> Result<C::Output, ReaderError> {
        Ok(self
            .database
            .execute(&Caller::system(self.name), &FinishWith { batch, command })
            .await?)
    }

    /// Call this before loading the existing data. Changes from now on are kept for the reader.
    pub async fn begin_rebuild(&mut self) -> Result<(), ReaderError> {
        within(async {
            sqlx::query(
                "UPDATE kernel.reader SET state = 'rebuilding', done = pg_current_snapshot(),
                     until = NULL, last_id = 0, moves = moves + 1
                 WHERE name = $1",
            )
            .bind(self.name)
            .execute(&mut self.connection)
            .await?;
            Ok(())
        })
        .await
    }

    /// Call this after loading the existing data. It fails if changes were removed meanwhile.
    pub async fn finish_rebuild(&mut self) -> Result<(), ReaderError> {
        within(async {
            let done = sqlx::query(
                "UPDATE kernel.reader SET state = 'following'
                 WHERE name = $1 AND state = 'rebuilding'",
            )
            .bind(self.name)
            .execute(&mut self.connection)
            .await?;
            if done.rows_affected() == 1 {
                Ok(())
            } else {
                Err(ReaderError::MustRebuild)
            }
        })
        .await
    }
}

async fn within<T>(work: impl Future<Output = Result<T, ReaderError>>) -> Result<T, ReaderError> {
    timeout(ANSWER_WITHIN, work)
        .await
        .unwrap_or(Err(CommandError::Temporary(Temporary::TimeLimit).into()))
}

struct FinishWith<'a, C> {
    batch: &'a Batch,
    command: &'a C,
}

impl<C: Command> Command for FinishWith<'_, C> {
    const NAME: &'static str = C::NAME;
    const ACCESS: Access = C::ACCESS;
    const LIMIT: Duration = C::LIMIT;
    type Output = C::Output;

    async fn run(&self, tx: &mut Tx) -> Result<C::Output, CommandError> {
        let output = tx.run(self.command).await?;
        self.batch.save(tx.db()).await?;
        Ok(output)
    }
}
