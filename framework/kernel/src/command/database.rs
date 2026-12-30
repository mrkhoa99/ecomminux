use std::fmt;
use std::hash::{BuildHasher, RandomState};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use tokio::time::{Instant, sleep, timeout, timeout_at};

use super::guesses::Guesses;
use super::{Command, CommandError, PlannedChange, Problems, Temporary, Tx};
use crate::Registry;
use crate::access::{Caller, Gatekeeper, Guards, Sessions};
use crate::api::{LoadKind, LoadLimits};
use crate::cache::Cache;
use crate::encryption::Encryption;
use crate::hook::Hooks;
use crate::index::IndexKind;
use crate::job::{JobFollower, JobKind};
use crate::record::{Failure, Recorder, tell_failure};
use crate::service::Services;

pub(super) const ATTEMPTS: u32 = 3;

/// PostgreSQL stops a slow command. This is how much longer we wait for its answer.
const GRACE: Duration = Duration::from_secs(1);

/// How long to wait for the answer to `COMMIT`. It does not depend on the command's limit, because
/// giving up here makes the result unknown.
const SAVE_WITHIN: Duration = Duration::from_secs(10);

/// How long a read waits for a connection, so that a client soon hears that the database is away.
/// Commands have their own limit.
const READ_CONNECTION_WITHIN: Duration = Duration::from_secs(5);

/// The way to the shop's data: commands to change it, and a read-only pool to read it. Clones share
/// the same connections.
#[derive(Clone)]
pub struct Database {
    write: PgPool,
    read: PgPool,
    hooks: Arc<Hooks>,
    pub(super) services: Arc<Services>,
    pub(super) encryption: Arc<Encryption>,
    pub(super) job_kinds: Arc<[&'static str]>,
    index_names: Arc<[&'static str]>,
    load_limits: LoadLimits,
    pub(super) loads: Arc<[LoadKind]>,
    cache: Option<Cache>,
    recorder: Option<Arc<dyn Recorder>>,
    job_follower: Option<Arc<dyn JobFollower>>,
    pub(super) guards: Guards,
    sender: Option<IpAddr>,
    guesses: Arc<Guesses>,
}

impl fmt::Debug for Database {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Database").finish_non_exhaustive()
    }
}

/// What a command would do.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DryRun<T> {
    /// What it would answer. New records will have other IDs.
    pub output: T,
    /// What it would write to the change log, in this order.
    pub changes: Vec<PlannedChange>,
}

impl Database {
    /// Connects when the first connection is needed. Must be called inside a Tokio runtime. The registry
    /// has the hooks that commands must run.
    pub fn new(options: PgConnectOptions, registry: &Registry) -> Self {
        let read_only = options
            .clone()
            .options([("default_transaction_read_only", "on")]);
        Self {
            write: PgPoolOptions::new().connect_lazy_with(options),
            read: PgPoolOptions::new()
                .acquire_timeout(READ_CONNECTION_WITHIN)
                .connect_lazy_with(read_only),
            hooks: registry.shared_hooks(),
            services: registry.shared_services(),
            encryption: registry.shared_encryption(),
            job_kinds: registry.jobs().iter().map(JobKind::name).collect(),
            index_names: registry.indexes().iter().map(IndexKind::name).collect(),
            load_limits: LoadLimits::new(),
            loads: registry.loads().into(),
            cache: None,
            recorder: registry.shared_recorder(),
            job_follower: registry.shared_job_follower(),
            guards: registry.shared_guards(),
            sender: None,
            guesses: Arc::default(),
        }
    }

    /// Lets modules keep answers with [`cached`](Self::cached). Without it, every answer is made.
    #[must_use]
    pub fn with_cache(self, cache: Cache) -> Self {
        let cache = Some(cache);
        Self { cache, ..self }
    }

    pub(crate) fn cache(&self) -> Option<&Cache> {
        self.cache.as_ref()
    }

    pub(crate) fn job_follower(&self) -> Option<&dyn JobFollower> {
        self.job_follower.as_deref()
    }

    pub(crate) fn gatekeeper(&self) -> Option<&dyn Gatekeeper> {
        self.guards.gatekeeper.as_deref()
    }

    pub(crate) fn sessions(&self) -> Option<&dyn Sessions> {
        self.guards.sessions.as_deref()
    }

    pub(crate) const fn guards(&self) -> &Guards {
        &self.guards
    }

    /// Connections for reading. PostgreSQL refuses a change through them.
    pub fn read(&self) -> &PgPool {
        &self.read
    }

    /// For the server, which knows who has sent the request.
    #[must_use]
    pub fn with_sender(mut self, sender: IpAddr) -> Self {
        self.sender = Some(sender);
        self
    }

    /// The network address that has sent the request, and `None` outside of one. An IPv6 address has only its first half. Do not
    /// write it to a log.
    pub fn sender(&self) -> Option<IpAddr> {
        self.sender
    }

    /// For a wrong password, also if nobody has this account. The log has a warning when one sender tries many accounts. It has no
    /// name and no network address, but the ID of the request.
    pub fn wrong_password(&self, account: &str) {
        let sender = self.sender;
        if sender.is_some_and(|sender| {
            self.guesses
                .note(sender, account, std::time::Instant::now())
        }) {
            tracing::warn!("one sender enters wrong passwords for many accounts");
        }
    }

    /// The hooks of the project, for [`AdjustPlace::run`](crate::hook::AdjustPlace::run).
    pub fn hooks(&self) -> &Hooks {
        &self.hooks
    }

    /// The services of the project, for [`Service::get`](crate::service::Service::get).
    pub fn services(&self) -> &Services {
        &self.services
    }

    /// Encrypts what nobody may read in the database.
    pub fn encryption(&self) -> &Encryption {
        &self.encryption
    }

    /// The names of all kinds of jobs in the project.
    pub(crate) fn job_kinds(&self) -> &[&'static str] {
        &self.job_kinds
    }

    /// The names of all indexes in the project.
    pub(crate) fn index_names(&self) -> &[&'static str] {
        &self.index_names
    }

    /// For the platform's own notes, such as who has a job. Shop data is only changed by commands.
    pub(crate) fn write(&self) -> &PgPool {
        &self.write
    }

    /// Everything that can be loaded from a file in this project.
    pub fn loads(&self) -> &[LoadKind] {
        &self.loads
    }

    pub(crate) fn load_limits(&self) -> &LoadLimits {
        &self.load_limits
    }

    /// For a connection of its own, outside the pools.
    pub(crate) fn options(&self) -> Arc<PgConnectOptions> {
        self.write.connect_options()
    }

    /// Runs a command for a caller, and saves all of its changes or none. A caller without the
    /// permission in [`Command::ACCESS`] is refused before the command starts.
    pub async fn execute<C: Command>(
        &self,
        caller: &Caller,
        command: &C,
    ) -> Result<C::Output, CommandError> {
        let mut record = Record::new(C::NAME, caller);
        let result = self.try_execute(caller, command, &mut record).await;
        let ending = result.as_ref().map(|_| "saved");
        self.finish(record, caller, ending).await;
        result
    }

    /// Runs a command with all of its checks and hooks, and then saves nothing. An error is the one that the command
    /// itself would give now.
    ///
    /// The [`Recorder`] hears only of a refused permission, because nothing else has happened.
    pub async fn dry_run<C: Command>(
        &self,
        caller: &Caller,
        command: &C,
    ) -> Result<DryRun<C::Output>, CommandError> {
        let mut record = Record::new(C::NAME, caller);
        record.planned = Some(Vec::new());
        let result = self.try_execute(caller, command, &mut record).await;
        let changes = record.planned.take().unwrap_or_default();
        match &result {
            Err(error @ CommandError::NotAllowed(_)) => {
                self.finish(record, caller, Err(error)).await;
            }
            result => record.finish(result.as_ref().map(|_| "dry_run")),
        }
        result.map(|output| DryRun { output, changes })
    }

    /// Writes the line in the log, and tells the recorder of a failure. It already knows of a success.
    /// `result` has the word for a success, or the error.
    pub(super) async fn finish(
        &self,
        mut record: Record,
        caller: &Caller,
        result: Result<&'static str, &CommandError>,
    ) {
        record.finish(result);
        let (Err(error), Some(recorder)) = (result, self.recorder.clone()) else {
            return;
        };
        let lost = match error {
            CommandError::UnknownResult => record.lost,
            _ => None,
        };
        let (db, caller, error) = (self.write.clone(), caller.clone(), error.clone());
        let gatekeeper = self.guards.gatekeeper.clone();
        let failure = Failure {
            command: record.command,
            caller,
            error,
            lost,
        };
        tell_failure(recorder, gatekeeper, db, failure).await;
    }

    pub(super) async fn try_execute<C: Command>(
        &self,
        caller: &Caller,
        command: &C,
        record: &mut Record,
    ) -> Result<C::Output, CommandError> {
        let mut problems = Problems::default();
        command.validate(&mut problems);
        problems.into_result()?;

        let deadline = Instant::now() + C::LIMIT;
        let last_attempt = record.attempts + ATTEMPTS;
        loop {
            record.attempts += 1;
            match self.attempt(caller, command, deadline, record).await {
                Err(error) if error.can_retry() && record.attempts < last_attempt => {
                    let pause = random_pause(record.attempts);
                    if Instant::now() + pause >= deadline {
                        return Err(error);
                    }
                    sleep(pause).await;
                }
                result => return result,
            }
        }
    }

    async fn attempt<C: Command>(
        &self,
        caller: &Caller,
        command: &C,
        deadline: Instant,
        record: &mut Record,
    ) -> Result<C::Output, CommandError> {
        let too_late = |_| CommandError::Temporary(Temporary::TimeLimit);
        let transaction = timeout_at(deadline, self.write.begin())
            .await
            .map_err(too_late)??;
        let hooks = Arc::clone(&self.hooks);
        let mut tx = Tx::new(caller.clone(), transaction, hooks, self);
        let change = async {
            // This also limits the time in PostgreSQL. Without that, it would continue a query after we
            // stop waiting, and keep its locks.
            let left = deadline.saturating_duration_since(Instant::now());
            tx.check_caller(C::ACCESS, C::NAME, left).await?;
            let output = command.run(&mut tx).await?;
            if let Some(planned) = &mut record.planned {
                *planned = tx.planned();
            }
            // A dry run changes nothing, so there is nothing to tell.
            let recorder = self.recorder.as_deref();
            let recorder = recorder.filter(|_| record.planned.is_none());
            let entry = tx.check(C::NAME, recorder).await?;
            Ok::<_, CommandError>((output, entry))
        };
        // Leaving here drops the transaction, and nothing is saved.
        let (output, entry) = timeout_at(deadline + GRACE, change)
            .await
            .map_err(too_late)??;

        if record.planned.is_some() {
            // Without an answer, PostgreSQL does the same as soon as it notices that the connection is gone.
            let _ = timeout(SAVE_WITHIN, tx.undo()).await;
            return Ok(output);
        }
        let error = match timeout(SAVE_WITHIN, tx.commit()).await {
            Ok(Ok(())) => return Ok(output),
            Ok(Err(error)) => CommandError::while_saving(error),
            Err(_) => CommandError::UnknownResult,
        };
        if error == CommandError::UnknownResult {
            record.lost = entry;
        }
        Err(error)
    }
}

/// 10 to 50 ms after the first attempt, and twice that after the second. Random, so that two
/// commands do not meet again.
fn random_pause(attempt: u32) -> Duration {
    let random = RandomState::new().hash_one(attempt);
    Duration::from_millis(10 + random % 41) * attempt
}

/// One line in the log for each command. It never contains the input.
pub(super) struct Record {
    command: &'static str,
    caller: String,
    started: Instant,
    attempts: u32,
    /// The entry of the recorder for the last attempt with an unknown result. It may be saved.
    lost: Option<i64>,
    /// Only for a dry run: what the last attempt would have changed.
    planned: Option<Vec<PlannedChange>>,
    finished: bool,
}

impl Record {
    pub(super) fn new(command: &'static str, caller: &Caller) -> Self {
        Self {
            command,
            caller: caller.to_string(),
            started: Instant::now(),
            attempts: 0,
            lost: None,
            planned: None,
            finished: false,
        }
    }

    fn finish(&mut self, result: Result<&'static str, &CommandError>) {
        self.finished = true;
        match result {
            Err(CommandError::Internal(internal)) => tracing::error!(
                command = self.command,
                caller = self.caller,
                duration_ms = self.duration_ms(),
                attempts = self.attempts,
                result = "internal",
                cause = internal.text(),
                "command"
            ),
            _ => self.write(result.unwrap_or_else(CommandError::kind)),
        }
    }

    fn write(&self, result: &'static str) {
        tracing::info!(
            command = self.command,
            caller = self.caller,
            duration_ms = self.duration_ms(),
            attempts = self.attempts,
            result,
            "command"
        );
    }

    fn duration_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

impl Drop for Record {
    fn drop(&mut self) {
        if !self.finished {
            self.write("caller_left");
        }
    }
}
