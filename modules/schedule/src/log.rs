//! What ran, when, and how it ended.

use std::time::{Duration, UNIX_EPOCH};

use ecomminux_kernel::access::{Access, Caller, MAINTAIN};
use ecomminux_kernel::api::{Page, PageRequest, Read, Time};
use ecomminux_kernel::command::{Command, CommandError, Database, Problems, Tx};
use ecomminux_kernel::job::{Following, JobEvent, JobFollower};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Postgres, QueryBuilder};

use crate::api::KEEP_RUNS;

const STATES: [&str; 4] = ["waiting", "running", "done", "failed"];

const REMOVE_AT_ONCE: i64 = 10_000;

const CLEAN_UP: Caller = Caller::system("clean_up");

/// Writes down how the jobs go. The framework calls it in the transaction that changes the job.
pub(crate) struct Log;

impl JobFollower for Log {
    fn happened<'a>(
        &'a self,
        db: &'a mut PgConnection,
        job: i64,
        event: JobEvent<'a>,
    ) -> Following<'a> {
        Box::pin(async move {
            // The number of the attempt, the change of this number, and the reason.
            let (state, attempt, less, reason) = match event {
                JobEvent::Began { attempt } => ("running", Some(attempt), 0, None),
                JobEvent::Failed { reason } => ("waiting", None, 0, Some(reason)),
                JobEvent::GivenBack => ("waiting", None, 1, None),
                JobEvent::Done => ("done", None, 0, None),
                JobEvent::GivenUp { reason } => ("failed", None, 0, Some(reason)),
            };
            let write = sqlx::query(
                "UPDATE schedule.run SET state = $2, attempts = coalesce($3, attempts - $4),
                     reason = coalesce($5, reason),
                     began_at = CASE WHEN $2 = 'running' THEN coalesce(began_at, clock_timestamp()) ELSE began_at END,
                     ended_at = CASE WHEN $2 IN ('done', 'failed') THEN clock_timestamp() END
                 WHERE job_id = $1 AND ended_at IS NULL",
            );
            let write = write.bind(job).bind(state).bind(attempt).bind(less);
            write.bind(reason).execute(db).await?;
            Ok(())
        })
    }
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct Search {
    /// The kind of the job.
    name: Option<String>,
    /// How far it is.
    #[schemars(extend("enum" = STATES))]
    state: Option<String>,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Run {
    id: i64,
    name: String,
    state: String,
    by_hand: bool,
    planned_at: Time,
    began_at: Option<Time>,
    ended_at: Option<Time>,
    attempts: i32,
    /// Why the last failed attempt failed, also if a later one has worked.
    reason: Option<String>,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    name: String,
    state: String,
    by_hand: bool,
    planned_at: i64,
    began_at: Option<i64>,
    ended_at: Option<i64>,
    attempts: i32,
    reason: Option<String>,
}

/// From microseconds since 1970.
pub(crate) fn time(microseconds: i64) -> Time {
    Time(UNIX_EPOCH + Duration::from_micros(microseconds.unsigned_abs()))
}

pub(crate) async fn list(read: Read<Search>, page: PageRequest) -> Result<Page<Run>, CommandError> {
    let Search { name, state } = read.input;
    let mut problems = Problems::default();
    let known = state.as_deref().is_none_or(|state| STATES.contains(&state));
    let message = format!("Enter one of these: {}", STATES.join(", "));
    problems.check(known, "state", "invalid", &message);
    problems.into_result()?;
    let mut sql: QueryBuilder<Postgres> = QueryBuilder::new(
        "SELECT id, name, state, by_hand, attempts, reason,
             (extract(epoch FROM planned_at) * 1000000)::bigint AS planned_at,
             (extract(epoch FROM began_at) * 1000000)::bigint AS began_at,
             (extract(epoch FROM ended_at) * 1000000)::bigint AS ended_at
         FROM schedule.run WHERE id < ",
    );
    sql.push_bind(page.after()?.unwrap_or(i64::MAX));
    if let Some(name) = name {
        sql.push(" AND name = ").push_bind(name);
    }
    if let Some(state) = state {
        sql.push(" AND state = ").push_bind(state);
    }
    sql.push(" ORDER BY id DESC LIMIT ")
        .push_bind(page.one_more());
    let rows: Vec<Row> = sql.build_query_as().fetch_all(read.database.read()).await?;
    let run = |row: Row| Run {
        id: row.id,
        name: row.name,
        state: row.state,
        by_hand: row.by_hand,
        planned_at: time(row.planned_at),
        began_at: row.began_at.map(time),
        ended_at: row.ended_at.map(time),
        attempts: row.attempts,
        reason: row.reason,
    };
    let runs = rows.into_iter().map(run).collect();
    Ok(Page::new(runs, &page, |run: &Run| run.id))
}

/// Removes old runs, also those of schedules that are gone, and returns how many.
pub(crate) async fn remove_old_runs(database: &Database) -> Result<u64, CommandError> {
    let mut total = 0;
    loop {
        let removed = database.execute(&CLEAN_UP, &RemoveOldRuns).await?;
        total += removed;
        if removed < REMOVE_AT_ONCE.unsigned_abs() {
            return Ok(total);
        }
    }
}

struct RemoveOldRuns;

impl Command for RemoveOldRuns {
    const NAME: &'static str = "schedule.remove_old_runs";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    const LIMIT: Duration = Duration::from_secs(60);
    type Output = u64;

    async fn run(&self, tx: &mut Tx) -> Result<u64, CommandError> {
        tx.nothing_to_record();
        let remove = sqlx::query(
            "DELETE FROM schedule.run WHERE id IN (
                 SELECT id FROM schedule.run WHERE planned_at < now() - make_interval(secs => $1)
                 ORDER BY planned_at LIMIT $2)",
        );
        let remove = remove.bind(KEEP_RUNS.as_secs_f64()).bind(REMOVE_AT_ONCE);
        Ok(remove.execute(tx.db()).await?.rows_affected())
    }
}
