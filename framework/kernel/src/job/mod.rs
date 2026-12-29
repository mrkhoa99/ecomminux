//! Work that a command leaves behind, for a worker to do a moment later. The job is saved with the
//! command, so there is never one without the other.

mod follow;
mod look;
mod steps;

use std::fmt;
use std::ops::Range;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::access::{Access, Caller};
use crate::command::{Command, CommandError, Database, Problems, Tx};
use crate::file::{Fetched, FileKind, FileWork};

pub use follow::{FOLLOWED, Following, JobEvent, JobFollower};
pub use look::{GivenUpJob, JobStatus};
pub use steps::{Failure, TakenJob};

/// A job should hold IDs, and not whole records.
const LARGEST_INPUT: usize = 64 * 1024;

/// One kind of background work. The struct that implements it holds the input, usually an ID. Do not put
/// secrets or personal data in it, because a job that fails is kept.
///
/// After a crash, a job runs again from its beginning. So its last step should be
/// [`Work::finish_with`], which saves the result and the end of the job together.
pub trait Job: Serialize + DeserializeOwned + Send + Sync + 'static {
    /// `<module>.<job>`, such as `catalog.make_sizes`. Do not change it while jobs may be waiting.
    const NAME: &'static str;

    /// The longest time for one attempt.
    const LIMIT: Duration = Duration::from_secs(5 * 60);

    /// How often it is tried before the worker gives up. With 10, the last attempt is about 1.5 hours
    /// after the first.
    const ATTEMPTS: u32 = 10;

    /// How many can run at the same time on each worker.
    const AT_ONCE: u32 = 4;

    /// Does the work. An error means that it is tried again later, except for invalid input, a missing
    /// record and a missing permission.
    fn run(&self, work: &Work) -> impl Future<Output = Result<(), CommandError>> + Send;
}

/// What a running job can use.
#[derive(Debug)]
pub struct Work {
    database: Database,
    files: Option<Arc<dyn FileWork>>,
    kind: &'static str,
    id: i64,
    attempts: i32,
    most_attempts: u32,
    finished: AtomicBool,
}

impl Work {
    /// The same in every attempt. Send it to services outside the shop, so that they can ignore a second
    /// attempt.
    pub fn id(&self) -> i64 {
        self.id
    }

    /// For reading, and for commands that may run twice.
    pub fn database(&self) -> &Database {
        &self.database
    }

    /// The platform, with the name of the job.
    pub fn caller(&self) -> Caller {
        Caller::system(self.kind)
    }

    /// Makes smaller copies of an image with these widths, for
    /// [`Tx::connect_copies`](crate::command::Tx::connect_copies). Returns their IDs, or nothing if the
    /// image is gone, moves, is damaged or has a type without copies. `kind` must accept WebP.
    pub async fn make_copies(
        &self,
        kind: &FileKind,
        file: i64,
        widths: &[u32],
    ) -> Result<Vec<i64>, CommandError> {
        self.files()?.make_copies(self, kind, file, widths).await
    }

    /// Fetches a file from the web, with the same checks as when a client sends it. `address` can come
    /// from anybody: machines inside the network of the shop are never asked, unless the operator has
    /// allowed them. A command must then use the file with
    /// [`Tx::use_file`](crate::command::Tx::use_file).
    ///
    /// An error means that something of the shop does not work, and not the other server.
    pub async fn fetch_file(
        &self,
        kind: &FileKind,
        address: &str,
    ) -> Result<Fetched, CommandError> {
        self.files()?.fetch(self, kind, address).await
    }

    /// Some bytes of a file, fewer at its end. `None` if there is no such file of this kind.
    pub async fn read_file(
        &self,
        kind: &FileKind,
        file: i64,
        part: Range<u64>,
    ) -> Result<Option<Vec<u8>>, CommandError> {
        let files = self.files()?;
        files.read_part(&self.database, kind, file, part).await
    }

    /// Removes the files that nothing has used for a day, and returns how many. A project without files has none.
    pub async fn remove_unused_files(&self) -> Result<u64, CommandError> {
        match self.files.as_deref() {
            Some(files) => files.clean(&self.database).await,
            None => Ok(0),
        }
    }

    fn files(&self) -> Result<&dyn FileWork, CommandError> {
        let files = self.files.as_deref();
        files.ok_or_else(|| CommandError::internal("the worker has no files"))
    }

    /// If this attempt fails, there is no other one. The job can then save why.
    pub fn is_last_attempt(&self) -> bool {
        u32::try_from(self.attempts).is_ok_and(|attempts| attempts >= self.most_attempts)
    }

    /// Runs a command and ends the job, both or nothing. So the command counts exactly once, also if a
    /// worker crashes or another one has taken the job meanwhile. This must be the last step.
    pub async fn finish_with<C: Command>(&self, command: &C) -> Result<C::Output, CommandError> {
        let finish = FinishWith {
            work: self,
            command,
        };
        let output = self.database.execute(&self.caller(), &finish).await?;
        self.finished.store(true, Ordering::Relaxed);
        Ok(output)
    }
}

struct FinishWith<'a, C> {
    work: &'a Work,
    command: &'a C,
}

impl<C: Command> Command for FinishWith<'_, C> {
    const NAME: &'static str = C::NAME;
    const ACCESS: Access = C::ACCESS;
    const LIMIT: Duration = C::LIMIT;
    type Output = C::Output;

    async fn run(&self, tx: &mut Tx) -> Result<C::Output, CommandError> {
        let output = tx.run(self.command).await?;
        let (work, follower) = (self.work, self.work.database.job_follower());
        if !steps::end(tx.db(), follower, work.id, work.attempts).await? {
            return Err(CommandError::Conflict("another worker has this job now"));
        }
        Ok(output)
    }
}

/// A job of any kind, for a module that adds the jobs of others.
#[derive(Clone, Debug)]
pub struct AnyJob {
    kind: &'static str,
    /// `None` if it cannot be written as JSON.
    input: Option<Value>,
}

impl AnyJob {
    pub fn of<J: Job>(job: &J) -> Self {
        Self {
            kind: J::NAME,
            input: serde_json::to_value(job).ok(),
        }
    }

    pub fn kind(&self) -> &'static str {
        self.kind
    }

    /// Why it could never be added, if so.
    pub fn problem(&self) -> Option<&'static str> {
        match &self.input {
            None => Some("cannot write it as JSON"),
            Some(input) if input.to_string().len() > LARGEST_INPUT => {
                Some("it is larger than 64 KB")
            }
            Some(_) => None,
        }
    }
}

/// The answer of [`Tx::start_job_now`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartNow {
    /// It was waiting. A worker takes it as soon as one has a place.
    Soon,
    Running,
    /// It has ended, or was given up.
    Ended,
}

type Run = fn(Arc<Work>, Value) -> Pin<Box<dyn Future<Output = Result<(), CommandError>> + Send>>;

/// A kind of job in the list of a module, see [`Module::jobs`](crate::Module::jobs).
#[derive(Clone, Copy)]
pub struct JobKind {
    name: &'static str,
    limit: Duration,
    attempts: u32,
    at_once: u32,
    run: Run,
}

impl JobKind {
    pub fn of<J: Job>() -> Self {
        Self {
            name: J::NAME,
            limit: J::LIMIT,
            attempts: J::ATTEMPTS,
            at_once: J::AT_ONCE,
            run: |work, input| {
                Box::pin(async move {
                    let job: J = serde_json::from_value(input).map_err(|_| unreadable())?;
                    job.run(&work).await
                })
            },
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn limit(&self) -> Duration {
        self.limit
    }

    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    pub fn at_once(&self) -> u32 {
        self.at_once
    }

    /// What is wrong with the constants of the job.
    pub(crate) fn problem(&self) -> Option<&'static str> {
        if self.limit.is_zero() {
            Some("LIMIT must be more than zero")
        } else if !(1..=1000).contains(&self.attempts) {
            Some("ATTEMPTS must be 1 to 1000")
        } else if !(1..=1000).contains(&self.at_once) {
            Some("AT_ONCE must be 1 to 1000")
        } else {
            None
        }
    }
}

impl fmt::Debug for JobKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "JobKind({})", self.name)
    }
}

/// The job was added by another version of the module. Trying again would not help.
fn unreadable() -> CommandError {
    let mut problems = Problems::default();
    let message = "This version of the module cannot read the job";
    problems.check(false, "job", "unreadable", message);
    CommandError::Invalid(problems)
}

impl Tx {
    /// Adds a job, and returns its ID. It is saved together with the command, and a worker runs it soon
    /// after.
    pub async fn add_job<J: Job>(&mut self, job: &J) -> Result<i64, CommandError> {
        self.add_job_after(job, Duration::ZERO).await
    }

    /// The same, but no worker takes the job before `pause` is over. For work that is usually done by then, such as a check
    /// that a payment has ended.
    pub async fn add_job_after<J: Job>(
        &mut self,
        job: &J,
        pause: Duration,
    ) -> Result<i64, CommandError> {
        self.add(&AnyJob::of(job), pause, false).await
    }

    /// Adds a job whose type is not known here. The [`JobFollower`] of the project is told how it goes.
    pub async fn add_followed_job(&mut self, job: &AnyJob) -> Result<i64, CommandError> {
        self.add(job, Duration::ZERO, true).await
    }

    /// Lets a waiting job begin without the rest of its pause.
    pub async fn start_job_now(&mut self, id: i64) -> Result<StartNow, CommandError> {
        // It waits for a worker that is taking the job at this moment.
        let find = sqlx::query_scalar("SELECT state FROM kernel.job WHERE id = $1 FOR UPDATE");
        let state: Option<String> = find.bind(id).fetch_optional(self.db()).await?;
        match state.as_deref() {
            Some("waiting") => {}
            Some("running") => return Ok(StartNow::Running),
            _ => return Ok(StartNow::Ended),
        }
        let sql = "UPDATE kernel.job SET next_at = least(next_at, now()) WHERE id = $1";
        sqlx::query(sql).bind(id).execute(self.db()).await?;
        Ok(StartNow::Soon)
    }

    async fn add(
        &mut self,
        job: &AnyJob,
        pause: Duration,
        followed: bool,
    ) -> Result<i64, CommandError> {
        let wrong = |problem| CommandError::internal(format!("the job {}: {problem}", job.kind));
        if !self.job_kinds().contains(&job.kind) {
            // It would wait for ever.
            return Err(wrong("no module of the project lists it"));
        }
        if let Some(problem) = job.problem() {
            return Err(wrong(problem));
        }
        let sql = "INSERT INTO kernel.job (kind, input, next_at, followed)
             VALUES ($1, $2, now() + make_interval(secs => $3), $4) RETURNING id";
        let id = sqlx::query_scalar(sql)
            .bind(job.kind)
            .bind(&job.input)
            .bind(pause.as_secs_f64())
            .bind(followed)
            .fetch_one(self.db())
            .await?;
        Ok(id)
    }
}
