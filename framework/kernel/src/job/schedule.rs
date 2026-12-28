//! Jobs that nobody asks for: every hour, or every night.

use std::time::{Duration, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;

use super::steps::within;
use super::{Job, LARGEST_INPUT};
use crate::api::Time;
use crate::command::{CommandError, Database};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// Workers look every 10 seconds, so a shorter time would not be exact.
const SHORTEST: Duration = Duration::from_secs(60);

/// When a job is added without a command, see [`Module::schedules`](crate::Module::schedules).
///
/// If no worker runs at that time, the job is added once as soon as there is one again. If the last one has not
/// ended yet, no other one is added.
#[derive(Clone, Debug)]
pub struct Schedule {
    kind: &'static str,
    /// `None` if it cannot be written as JSON.
    input: Option<Value>,
    every: Duration,
    /// After the start of the day, in UTC.
    start: Duration,
}

/// For operators.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScheduleStatus {
    /// The kind of the job.
    pub kind: String,
    pub next_at: Time,
}

impl Schedule {
    /// Always after this time, counted from midnight in UTC. So with an hour, it is at every full hour.
    pub fn every<J: Job>(every: Duration, job: &J) -> Self {
        Self {
            kind: J::NAME,
            input: serde_json::to_value(job).ok(),
            every,
            start: Duration::ZERO,
        }
    }

    /// Once a day at this time in UTC.
    pub fn daily<J: Job>(hour: u8, minute: u8, job: &J) -> Self {
        let minutes = u64::from(hour) * 60 + u64::from(minute);
        // A wrong minute must not become another hour.
        let start = if minute < 60 { minutes * 60 } else { u64::MAX };
        Self {
            start: Duration::from_secs(start),
            ..Self::every(DAY, job)
        }
    }

    pub fn kind(&self) -> &'static str {
        self.kind
    }

    pub(crate) fn problem(&self) -> Option<&'static str> {
        let size = self.input.as_ref().map(|input| input.to_string().len());
        if self.every < SHORTEST || self.every.subsec_nanos() > 0 {
            Some("the time must be whole seconds, and at least one minute")
        } else if self.start >= DAY {
            Some("the time of the day must be 0:00 to 23:59")
        } else if size.is_none_or(|size| size > LARGEST_INPUT) {
            Some("the job cannot be written as JSON, or is larger than 64 KB")
        } else {
            None
        }
    }

    fn seconds(&self) -> (i64, i64) {
        let whole = |time: Duration| i64::try_from(time.as_secs()).unwrap_or(i64::MAX);
        (whole(self.every), whole(self.start))
    }
}

impl Database {
    /// Remembers new schedules. Their first job comes at their next time, and not at once.
    pub async fn begin_schedules(&self, schedules: &[Schedule]) -> Result<(), CommandError> {
        for one in schedules {
            let (every, start) = one.seconds();
            // A version of the program can have a shorter time than the one before.
            let begin = sqlx::query(
                "INSERT INTO kernel.schedule AS old (kind, next_at)
                 SELECT $1, to_timestamp((div(extract(epoch FROM now()) - $3, $2) + 1) * $2 + $3)
                 ON CONFLICT (kind) DO UPDATE SET next_at = excluded.next_at
                 WHERE old.next_at > excluded.next_at",
            );
            let begin = begin.bind(one.kind).bind(every).bind(start);
            within(begin.execute(self.write())).await?;
        }
        Ok(())
    }

    /// Adds the jobs whose time has come, and returns how many. Any number of workers can do this at the same time.
    pub async fn add_scheduled_jobs(&self, schedules: &[Schedule]) -> Result<u64, CommandError> {
        let due = sqlx::query_scalar("SELECT kind FROM kernel.schedule WHERE next_at <= now()");
        let due: Vec<String> = within(due.fetch_all(self.write())).await?;
        let mut added = 0;
        for one in schedules
            .iter()
            .filter(|one| due.iter().any(|kind| kind == one.kind))
        {
            let (every, start) = one.seconds();
            // A second worker waits for the row, and then finds a time that has not come yet.
            let add = sqlx::query(
                "WITH due AS (
                     UPDATE kernel.schedule SET next_at =
                         to_timestamp((div(extract(epoch FROM now()) - $3, $2) + 1) * $2 + $3)
                     WHERE kind = $1 AND next_at <= now() RETURNING kind
                 )
                 INSERT INTO kernel.job (kind, input) SELECT kind, $4 FROM due
                 WHERE NOT EXISTS (
                     SELECT FROM kernel.job WHERE kind = $1 AND state <> 'given_up')",
            );
            let add = add.bind(one.kind).bind(every).bind(start).bind(&one.input);
            added += within(add.execute(self.write())).await?.rows_affected();
        }
        Ok(added)
    }

    /// The next time of each schedule. It is empty until the first worker has started.
    pub async fn schedules(&self) -> Result<Vec<ScheduleStatus>, CommandError> {
        let sql =
            "SELECT kind, extract(epoch FROM next_at)::bigint FROM kernel.schedule ORDER BY kind";
        let rows: Vec<(String, i64)> = sqlx::query_as(sql).fetch_all(self.read()).await?;
        // A module that is gone leaves its row behind.
        let listed = rows.into_iter();
        let listed = listed.filter(|(kind, _)| self.job_kinds().contains(&kind.as_str()));
        let status = |(kind, seconds): (_, i64)| ScheduleStatus {
            kind,
            next_at: Time(UNIX_EPOCH + Duration::from_secs(seconds.unsigned_abs())),
        };
        Ok(listed.map(status).collect())
    }
}
