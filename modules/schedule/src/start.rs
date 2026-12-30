use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx};
use ecomminux_kernel::job::StartNow;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{EDIT, SCHEDULE};
use crate::declare::{All, Schedule};
use crate::look::Remember;

pub(crate) enum Begun {
    New(i64),
    /// The last run has failed and waited for its next attempt, or has not begun yet. Now it does not wait any more.
    Sooner(i64),
    Running,
}

/// Adds the job with a row in the log, unless the last one has not ended. The caller must have locked the row of the schedule.
/// `planned` is in microseconds since 1970, or `None` if somebody starts it now.
pub(crate) async fn begin_run(
    tx: &mut Tx,
    schedule: &Schedule,
    planned: Option<i64>,
) -> Result<Begun, CommandError> {
    let sql = "SELECT id, job_id FROM schedule.run WHERE name = $1 AND ended_at IS NULL";
    let last = sqlx::query_as(sql).bind(schedule.name());
    let last: Option<(i64, i64)> = last.fetch_optional(tx.db()).await?;
    if let Some((run, job)) = last {
        match tx.start_job_now(job).await? {
            StartNow::Soon => return Ok(Begun::Sooner(run)),
            StartNow::Running => return Ok(Begun::Running),
            StartNow::Ended => {}
        }
        // Usually it has ended a moment ago, and this changes nothing. But after an old backup, the job can be gone.
        let lost = sqlx::query(
            "UPDATE schedule.run SET state = 'failed', ended_at = clock_timestamp(),
                 reason = 'the job is gone, and nobody knows how it ended'
             WHERE id = $1 AND ended_at IS NULL",
        );
        lost.bind(run).execute(tx.db()).await?;
    }
    let job = tx.add_followed_job(&schedule.job).await?;
    let sql = "INSERT INTO schedule.run (name, job_id, by_hand, planned_at)
         VALUES ($1, $2, $3::bigint IS NULL, coalesce(to_timestamp($3 / 1000000.0), now())) RETURNING id";
    let add = sqlx::query_scalar(sql).bind(schedule.name()).bind(job);
    let run = add.bind(planned).fetch_one(tx.db()).await?;
    let sql = "UPDATE schedule.schedule SET last_run = $2 WHERE name = $1";
    let last = sqlx::query(sql).bind(schedule.name()).bind(run);
    last.execute(tx.db()).await?;
    Ok(Begun::New(run))
}

/// Starts a schedule without waiting for its time, also if it is switched off. Its next time stays.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RunNow {
    /// The kind of the job.
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartedRun {
    /// In the log.
    pub id: i64,
}

impl Command for RunNow {
    const NAME: &'static str = "schedule.run_now";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = StartedRun;

    async fn run(&self, tx: &mut Tx) -> Result<StartedRun, CommandError> {
        let all = All::of(tx.hooks())?;
        let found = all.find(&self.name);
        let schedule = found.ok_or(CommandError::NotFound("schedule"))?;
        tx.run(&Remember(schedule)).await?;
        let sql = "SELECT id FROM schedule.schedule WHERE name = $1 FOR UPDATE";
        let lock = sqlx::query_scalar(sql).bind(&self.name);
        let schedule_id: i64 = lock.fetch_one(tx.db()).await?;
        match begin_run(tx, schedule, None).await? {
            Begun::New(id) | Begun::Sooner(id) => {
                tx.record(SCHEDULE, schedule_id, "started");
                Ok(StartedRun { id })
            }
            Begun::Running => Err(CommandError::Conflict("it is running already")),
        }
    }
}
