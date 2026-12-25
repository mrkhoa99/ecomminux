use std::hash::{BuildHasher, RandomState};
use std::sync::Arc;
use std::time::Duration;

use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use tokio::time::{Instant, sleep, timeout, timeout_at};

use super::{Command, CommandError, Problems, Temporary, Tx};
use crate::access::{Caller, check};

pub(super) const ATTEMPTS: u32 = 3;

/// PostgreSQL stops a slow command. This is how much longer we wait for its answer.
const GRACE: Duration = Duration::from_secs(1);

/// How long to wait for the answer to `COMMIT`. It does not depend on the command's limit, because
/// giving up here makes the result unknown.
const SAVE_WITHIN: Duration = Duration::from_secs(10);

/// The way to the shop's data: commands to change it, and a read-only pool to read it. Clones share
/// the same connections.
#[derive(Clone, Debug)]
pub struct Database {
    write: PgPool,
    read: PgPool,
}

impl Database {
    /// Connects when the first connection is needed. Must be called inside a Tokio runtime.
    pub fn new(options: PgConnectOptions) -> Self {
        let read_only = options
            .clone()
            .options([("default_transaction_read_only", "on")]);
        Self {
            write: PgPoolOptions::new().connect_lazy_with(options),
            read: PgPoolOptions::new().connect_lazy_with(read_only),
        }
    }

    /// Connections for reading. PostgreSQL refuses a change through them.
    pub fn read(&self) -> &PgPool {
        &self.read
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
        let mut record = Record::new(C::NAME);
        let result = self.try_execute(caller, command, &mut record).await;
        record.finish(result.as_ref().map(|_| "saved"));
        result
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
            match self.attempt(caller, command, deadline).await {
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
    ) -> Result<C::Output, CommandError> {
        let too_late = |_| CommandError::Temporary(Temporary::TimeLimit);
        let transaction = timeout_at(deadline, self.write.begin())
            .await
            .map_err(too_late)??;
        let mut tx = Tx::new(caller.clone(), transaction);
        let change = async {
            // This also limits the time in PostgreSQL. Without that, it would continue a query after we
            // stop waiting, and keep its locks.
            let left = deadline.saturating_duration_since(Instant::now());
            check(tx.db(), caller, C::ACCESS, C::NAME, left).await?;
            let output = command.run(&mut tx).await?;
            tx.check(C::NAME).await?;
            Ok::<_, CommandError>(output)
        };
        // Leaving here drops the transaction, and nothing is saved.
        let output = timeout_at(deadline + GRACE, change)
            .await
            .map_err(too_late)??;

        match timeout(SAVE_WITHIN, tx.commit()).await {
            Ok(Ok(())) => Ok(output),
            Ok(Err(error)) => Err(CommandError::while_saving(error)),
            Err(_) => Err(CommandError::UnknownResult),
        }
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
    started: Instant,
    attempts: u32,
    finished: bool,
}

impl Record {
    pub(super) fn new(command: &'static str) -> Self {
        Self {
            command,
            started: Instant::now(),
            attempts: 0,
            finished: false,
        }
    }

    /// `result` has the word for a success, or the error.
    pub(super) fn finish(&mut self, result: Result<&'static str, &CommandError>) {
        self.finished = true;
        match result {
            Err(CommandError::Internal(internal)) => tracing::error!(
                command = self.command,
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
