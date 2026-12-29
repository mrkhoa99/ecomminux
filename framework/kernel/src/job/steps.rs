//! The steps of a job, for the crate that runs jobs.
//!
//! A worker has a job for a short time, and renews it while the job runs. After a crash, the time ends
//! and another worker takes the job. The ID and the number of attempts prove that a worker still has it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;
use sqlx::PgConnection;
use tokio::time::timeout;

use super::{JobEvent, JobFollower, JobKind, Work};
use crate::command::{CommandError, Database, Problem, Temporary};
use crate::file::FileWork;

/// The longest wait for one step.
const STEP_WITHIN: Duration = Duration::from_secs(5);

/// The pause after the first failure. It doubles each time.
const FIRST_PAUSE: Duration = Duration::from_secs(10);
const LONGEST_PAUSE: Duration = Duration::from_secs(60 * 60);

const LONGEST_REASON: usize = 1000;

/// A job that this worker has.
#[derive(Debug, sqlx::FromRow)]
pub struct TakenJob {
    pub id: i64,
    pub kind: String,
    pub input: Value,
    /// With this one. The first is 1.
    pub attempts: i32,
    /// Is there a module that is told how it goes?
    pub followed: bool,
}

/// What happens after a failed attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The reason can pass.
    TryAgain,
    GiveUp,
}

impl TakenJob {
    /// The work of this attempt, and a way to ask afterwards whether it has already ended the job.
    pub fn work(
        &self,
        kind: &JobKind,
        database: &Database,
        files: Option<Arc<dyn FileWork>>,
    ) -> Arc<Work> {
        Arc::new(Work {
            database: database.clone(),
            files,
            kind: kind.name,
            id: self.id,
            attempts: self.attempts,
            most_attempts: kind.attempts,
            finished: AtomicBool::new(false),
        })
    }
}

impl Work {
    /// Did [`finish_with`](Self::finish_with) end the job?
    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Relaxed)
    }
}

impl JobKind {
    /// Runs one attempt. The caller must stop it after [`limit`](Self::limit).
    pub async fn run(&self, work: Arc<Work>, input: Value) -> Result<(), CommandError> {
        (self.run)(work, input).await
    }

    pub fn after(&self, error: &CommandError, attempts: i32) -> Failure {
        let will_not_pass = matches!(
            error,
            CommandError::Invalid(_) | CommandError::NotFound(_) | CommandError::NotAllowed(_)
        );
        let is_last = u32::try_from(attempts).is_ok_and(|attempts| attempts >= self.attempts);
        if will_not_pass || is_last {
            Failure::GiveUp
        } else {
            Failure::TryAgain
        }
    }
}

/// Ends the job if the worker still has it.
pub(super) async fn end(
    db: &mut PgConnection,
    follower: Option<&dyn JobFollower>,
    id: i64,
    attempts: i32,
) -> Result<bool, CommandError> {
    let sql = "DELETE FROM kernel.job WHERE id = $1 AND attempts = $2 AND state = 'running'
         RETURNING followed";
    let ended = sqlx::query_scalar(sql).bind(id).bind(attempts);
    let followed: Option<bool> = ended.fetch_optional(&mut *db).await?;
    if let (Some(true), Some(follower)) = (followed, follower) {
        follower.happened(db, id, JobEvent::Done).await?;
    }
    Ok(followed.is_some())
}

async fn within<T>(step: impl Future<Output = Result<T, CommandError>>) -> Result<T, CommandError> {
    match timeout(STEP_WITHIN, step).await {
        Ok(result) => result,
        Err(_) => Err(CommandError::Temporary(Temporary::TimeLimit)),
    }
}

impl Database {
    /// Takes the next jobs, for the time `keep`. `places` says how many of each kind.
    pub async fn take_jobs(
        &self,
        places: &[(&str, u32)],
        keep: Duration,
    ) -> Result<Vec<TakenJob>, CommandError> {
        let kinds: Vec<_> = places.iter().map(|(kind, _)| *kind).collect();
        let counts: Vec<_> = places.iter().map(|(_, count)| i64::from(*count)).collect();
        // With `IN` instead of `ARRAY`, PostgreSQL would read the whole table.
        // `SKIP LOCKED` passes over the jobs that another worker is taking at this moment.
        let take = sqlx::query_as(
            "WITH next AS MATERIALIZED (
                 SELECT job.id FROM unnest($1::text[], $2::bigint[]) AS place (kind, count),
                 LATERAL (
                     SELECT id FROM kernel.job WHERE kind = place.kind AND state <> 'given_up'
                         AND next_at <= now()
                     ORDER BY next_at, id LIMIT place.count FOR UPDATE SKIP LOCKED
                 ) job
             )
             UPDATE kernel.job SET state = 'running', attempts = attempts + 1,
                 next_at = clock_timestamp() + make_interval(secs => $3)
             WHERE id = ANY (ARRAY(SELECT id FROM next))
             RETURNING id, kind, input, attempts, followed",
        );
        let take = take.bind(kinds).bind(counts).bind(keep.as_secs_f64());
        within(async {
            let mut tx = self.write().begin().await?;
            let jobs: Vec<TakenJob> = take.fetch_all(&mut *tx).await?;
            if let Some(follower) = self.job_follower() {
                for job in jobs.iter().filter(|job| job.followed) {
                    let attempt = job.attempts;
                    let event = JobEvent::Began { attempt };
                    follower.happened(&mut tx, job.id, event).await?;
                }
            }
            tx.commit().await?;
            Ok(jobs)
        })
        .await
    }

    /// Keeps a job for longer. `false` means that another worker has it, or that it has ended.
    pub async fn renew_job(
        &self,
        id: i64,
        attempts: i32,
        keep: Duration,
    ) -> Result<bool, CommandError> {
        let renew = sqlx::query(
            "UPDATE kernel.job SET next_at = clock_timestamp() + make_interval(secs => $3)
             WHERE id = $1 AND attempts = $2 AND state = 'running'",
        );
        let renew = renew.bind(id).bind(attempts).bind(keep.as_secs_f64());
        within(async { Ok(renew.execute(self.write()).await?.rows_affected() == 1) }).await
    }

    /// Ends a job that did not use [`Work::finish_with`]. `false` as in [`renew_job`](Self::renew_job).
    pub async fn end_job(&self, id: i64, attempts: i32) -> Result<bool, CommandError> {
        within(async {
            let mut tx = self.write().begin().await?;
            let ended = end(&mut tx, self.job_follower(), id, attempts).await?;
            tx.commit().await?;
            Ok(ended)
        })
        .await
    }

    /// Saves why an attempt failed, and when the next one is. A job that is given up stays for operators, except if a
    /// module follows it and has the reason. `false` as in [`renew_job`](Self::renew_job).
    pub async fn fail_job(
        &self,
        id: i64,
        attempts: i32,
        error: &CommandError,
        failure: Failure,
    ) -> Result<bool, CommandError> {
        let state = match failure {
            Failure::TryAgain => "waiting",
            Failure::GiveUp => "given_up",
        };
        // Up to 20% more at random, so that jobs that failed together do not come back together.
        let fail = sqlx::query_scalar(
            "UPDATE kernel.job SET state = $3, error = $4,
                 next_at = clock_timestamp() + make_interval(secs => $5 * (1 + random() * 0.2))
             WHERE id = $1 AND attempts = $2 AND state = 'running' RETURNING followed",
        );
        let reason = reason(error);
        let fail = fail
            .bind(id)
            .bind(attempts)
            .bind(state)
            .bind(&reason)
            .bind(pause_after(attempts).as_secs_f64());
        within(async {
            let mut tx = self.write().begin().await?;
            let followed: Option<bool> = fail.fetch_optional(&mut *tx).await?;
            if let (Some(true), Some(follower)) = (followed, self.job_follower()) {
                let reason = reason.as_str();
                let event = match failure {
                    Failure::TryAgain => JobEvent::Failed { reason },
                    Failure::GiveUp => JobEvent::GivenUp { reason },
                };
                follower.happened(&mut tx, id, event).await?;
                if failure == Failure::GiveUp {
                    let delete = sqlx::query("DELETE FROM kernel.job WHERE id = $1");
                    delete.bind(id).execute(&mut *tx).await?;
                }
            }
            tx.commit().await?;
            Ok(followed.is_some())
        })
        .await
    }

    /// Gives a job back that was stopped for no fault of its own. This attempt does not count.
    pub async fn give_back_job(&self, id: i64, attempts: i32) -> Result<bool, CommandError> {
        let give_back = sqlx::query_scalar(
            "UPDATE kernel.job SET state = 'waiting', attempts = attempts - 1, next_at = now()
             WHERE id = $1 AND attempts = $2 AND state = 'running' RETURNING followed",
        );
        let give_back = give_back.bind(id).bind(attempts);
        within(async {
            let mut tx = self.write().begin().await?;
            let followed: Option<bool> = give_back.fetch_optional(&mut *tx).await?;
            if let (Some(true), Some(follower)) = (followed, self.job_follower()) {
                follower.happened(&mut tx, id, JobEvent::GivenBack).await?;
            }
            tx.commit().await?;
            Ok(followed.is_some())
        })
        .await
    }
}

fn pause_after(attempts: i32) -> Duration {
    let doubled = u32::try_from(attempts - 1).unwrap_or(0).min(20);
    (FIRST_PAUSE * 2_u32.pow(doubled)).min(LONGEST_PAUSE)
}

/// Why an attempt failed, for operators. It has no input: invalid fields are only named.
fn reason(error: &CommandError) -> String {
    let text = match error {
        CommandError::Invalid(problems) => {
            let problem = |problem: &Problem| format!("{} {}", problem.field, problem.code);
            let problems: Vec<_> = problems.iter().map(problem).collect();
            format!("{error}: {}", problems.join(", "))
        }
        CommandError::Internal(internal) => format!("{error}: {}", internal.text()),
        _ => error.to_string(),
    };
    text.chars().take(LONGEST_REASON).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_grow_up_to_an_hour() {
        let pauses: Vec<_> = (1..=11).map(|n| pause_after(n).as_secs()).collect();
        assert_eq!(
            pauses,
            [10, 20, 40, 80, 160, 320, 640, 1280, 2560, 3600, 3600]
        );
        assert_eq!(pause_after(i32::MAX), LONGEST_PAUSE);
    }
}
