//! What operators see of jobs, and what they can do.

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::access::{Access, Caller, MAINTAIN};
use crate::command::{Command, CommandError, Database, Tx};

const JOB: &str = "kernel.job";

/// How many jobs one command lets run again.
const AT_ONCE: i64 = 1000;

/// The jobs of one kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct JobStatus {
    pub kind: String,
    /// `false` if no module of the project has this kind any more, so nobody runs its jobs.
    pub listed: bool,
    pub waiting: i64,
    pub running: i64,
    pub given_up: i64,
    /// Since the oldest waiting one was added.
    pub oldest_seconds: Option<i64>,
}

/// A job that failed too often, or for a reason that will not pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GivenUpJob {
    pub id: i64,
    pub kind: String,
    pub added_at: SystemTime,
    pub attempts: i32,
    /// Why the last attempt failed.
    pub reason: String,
}

impl Database {
    /// Every kind that a module lists or that has jobs, in the order of the names.
    pub async fn jobs(&self) -> Result<Vec<JobStatus>, CommandError> {
        let rows: Vec<(String, i64, i64, i64, Option<i64>)> = sqlx::query_as(
            "SELECT kind, count(*) FILTER (WHERE state = 'waiting'),
                 count(*) FILTER (WHERE state = 'running'),
                 count(*) FILTER (WHERE state = 'given_up'),
                 extract(epoch FROM now() - min(added_at) FILTER (WHERE state = 'waiting'))::bigint
             FROM kernel.job GROUP BY kind",
        )
        .fetch_all(self.read())
        .await?;
        let empty = |kind: &str, listed| JobStatus {
            kind: kind.to_owned(),
            listed,
            waiting: 0,
            running: 0,
            given_up: 0,
            oldest_seconds: None,
        };
        let listed = self.job_kinds().iter();
        let mut all: BTreeMap<_, _> = listed
            .map(|kind| ((*kind).to_owned(), empty(kind, true)))
            .collect();
        for (kind, waiting, running, given_up, oldest_seconds) in rows {
            let status = all
                .entry(kind.clone())
                .or_insert_with(|| empty(&kind, false));
            status.waiting = waiting;
            status.running = running;
            status.given_up = given_up;
            status.oldest_seconds = oldest_seconds;
        }
        Ok(all.into_values().collect())
    }

    /// The oldest jobs that were given up.
    pub async fn given_up_jobs(&self, limit: u32) -> Result<Vec<GivenUpJob>, CommandError> {
        let rows: Vec<(i64, String, i64, i32, String)> = sqlx::query_as(
            "SELECT id, kind, extract(epoch FROM added_at)::bigint, attempts, coalesce(error, '')
             FROM kernel.job WHERE state = 'given_up' ORDER BY id LIMIT $1",
        )
        .bind(i64::from(limit))
        .fetch_all(self.read())
        .await?;
        let job = |(id, kind, added_at, attempts, reason): (_, _, i64, _, _)| GivenUpJob {
            id,
            kind,
            added_at: UNIX_EPOCH + Duration::from_secs(added_at.unsigned_abs()),
            attempts,
            reason,
        };
        Ok(rows.into_iter().map(job).collect())
    }

    /// Lets a job run again that was given up, with all of its attempts.
    pub async fn retry_job(&self, caller: &Caller, id: i64) -> Result<(), CommandError> {
        match self.execute(caller, &RetryJobs::One(id)).await? {
            0 => Err(CommandError::NotFound("given-up job")),
            _ => Ok(()),
        }
    }

    /// The same for all jobs of a kind. Returns how many there were.
    pub async fn retry_jobs(&self, caller: &Caller, kind: &str) -> Result<i64, CommandError> {
        let mut all = 0;
        loop {
            let some = self.execute(caller, &RetryJobs::Kind(kind)).await?;
            all += some;
            if some < AT_ONCE {
                return Ok(all);
            }
        }
    }

    /// Removes a job that was given up.
    pub async fn remove_job(&self, caller: &Caller, id: i64) -> Result<(), CommandError> {
        self.execute(caller, &RemoveJob { id }).await
    }
}

enum RetryJobs<'a> {
    One(i64),
    Kind(&'a str),
}

impl Command for RetryJobs<'_> {
    const NAME: &'static str = "kernel.retry_jobs";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = i64;

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let (id, kind) = match self {
            Self::One(id) => (Some(*id), None),
            Self::Kind(kind) => (None, Some(*kind)),
        };
        let ids: Vec<i64> = sqlx::query_scalar(
            "UPDATE kernel.job SET state = 'waiting', attempts = 0, next_at = now() WHERE id IN (
                 SELECT id FROM kernel.job
                 WHERE state = 'given_up' AND (id = $1 OR kind = $2)
                 ORDER BY id LIMIT $3 FOR UPDATE)
             RETURNING id",
        )
        .bind(id)
        .bind(kind)
        .bind(AT_ONCE)
        .fetch_all(tx.db())
        .await?;
        tx.nothing_to_record();
        for id in &ids {
            tx.record(JOB, *id, "retried");
        }
        Ok(i64::try_from(ids.len()).unwrap_or(i64::MAX))
    }
}

struct RemoveJob {
    id: i64,
}

impl Command for RemoveJob {
    const NAME: &'static str = "kernel.remove_job";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let sql = "DELETE FROM kernel.job WHERE id = $1 AND state = 'given_up'";
        let removed = sqlx::query(sql).bind(self.id).execute(tx.db()).await?;
        if removed.rows_affected() == 0 {
            return Err(CommandError::NotFound("given-up job"));
        }
        tx.record(JOB, self.id, "removed");
        Ok(())
    }
}
