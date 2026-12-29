use std::pin::Pin;

use sqlx::PgConnection;

use crate::command::CommandError;

/// The target of log lines about followed jobs. The operator can have them in a file of their own. All lines that such a job
/// writes itself are also there, because the worker runs it in a span with this target.
pub const FOLLOWED: &str = "followed_job";

/// What has just happened to a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobEvent<'a> {
    /// A worker has taken it. The first attempt is 1. After a crash, there is no event for the end of the attempt before.
    Began {
        attempt: i32,
    },
    /// The attempt failed, and there will be another one.
    Failed {
        reason: &'a str,
    },
    /// The worker stops, so another one does it. This attempt does not count.
    GivenBack,
    Done,
    /// The last attempt failed, or the reason will not pass. The job is deleted, so this is the last trace of it.
    GivenUp {
        reason: &'a str,
    },
}

pub type Following<'a> = Pin<Box<dyn Future<Output = Result<(), CommandError>> + Send + 'a>>;

/// Hears of the jobs that were added with [`Tx::add_followed_job`](crate::command::Tx::add_followed_job). A project has one at
/// most, see [`Module::follower_of_jobs`](crate::Module::follower_of_jobs).
pub trait JobFollower: Send + Sync + 'static {
    /// Runs in the transaction that changes the job, so both are saved or none. It must be quick, and write only to `db`.
    ///
    /// After an error, the job is not changed. So a follower that always fails stops the background work.
    fn happened<'a>(
        &'a self,
        db: &'a mut PgConnection,
        job: i64,
        event: JobEvent<'a>,
    ) -> Following<'a>;
}
