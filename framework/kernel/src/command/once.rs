use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use tokio::time::timeout;

use super::database::{ATTEMPTS, Record};
use super::{Command, CommandError, Database, Problems, Temporary, Tx};
use crate::access::{Access, CHECK_WITHIN, Caller, MAINTAIN, check};

/// How long retry keys and answers are kept, unless a shop chooses another time.
pub const KEEP_REQUESTS: Duration = Duration::from_secs(24 * 60 * 60);

/// Removing more at once would hold locks for longer.
const REMOVE_AT_ONCE: i64 = 10_000;

/// For companies outside the shop. It is shorter than the time that browsers and servers wait for an answer.
const PREPARE_WITHIN: Duration = Duration::from_secs(30);

const CLEAN_UP: Caller = Caller::system("clean_up");

/// A text that a caller chooses for one action, such as placing one order. Sending the action again
/// with the same key is safe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetryKey(String);

impl RetryKey {
    /// Each caller has its own keys, so two callers can choose the same text.
    pub fn new(key: impl Into<String>) -> Result<Self, CommandError> {
        let key = key.into();
        let valid = (1..=255).contains(&key.chars().count()) && !key.contains(char::is_control);
        let mut problems = Problems::default();
        let message = "Enter 1 to 255 characters, without control characters";
        problems.check(valid, "retry_key", "invalid", message);
        problems.into_result()?;
        Ok(Self(key))
    }
}

/// The result of a request with a [`RetryKey`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer<T> {
    pub output: T,
    /// An earlier copy of the request did the work.
    pub repeated: bool,
}

/// What a client sends, if something must be looked up or asked before the transaction of the command, such as the price of a
/// company for shipping.
pub trait Prepare: Send + Sync {
    type Command: Command;

    /// Gives the command. It can run more than once for one request, so it must be safe to repeat. It has 30 seconds.
    fn prepare(
        &self,
        database: &Database,
        caller: &Caller,
    ) -> impl Future<Output = Result<Self::Command, CommandError>> + Send;
}

impl Database {
    /// Runs a command, but only the first time that this caller sends this key. Later, the same
    /// request gets the first answer, and nothing changes. A failed request does not use up its key.
    ///
    /// The answer is saved, so the output must not contain a password or a secret token. The input is
    /// not saved. It must look the same each time, so do not use a `HashSet` in it.
    pub async fn execute_once<C>(
        &self,
        caller: &Caller,
        key: &RetryKey,
        command: &C,
    ) -> Result<Answer<C::Output>, CommandError>
    where
        C: Command + Serialize,
        C::Output: Serialize + DeserializeOwned,
    {
        let fingerprint = fingerprint(C::NAME, command)?;
        let mut record = Record::new(C::NAME, caller);
        let run = self.run_once(caller, key, fingerprint, Some(command), &mut record);
        let result = run.await;
        self.finish(record, caller, ending(&result)).await;
        result
    }

    /// Like [`execute_once`](Self::execute_once), for a command that must be prepared first. A repeat is not prepared. The input
    /// says whether two requests are the same, not the command.
    pub async fn prepare_once<P>(
        &self,
        caller: &Caller,
        key: &RetryKey,
        input: &P,
    ) -> Result<Answer<<P::Command as Command>::Output>, CommandError>
    where
        P: Prepare + Serialize,
        <P::Command as Command>::Output: Serialize + DeserializeOwned,
    {
        let mut record = Record::new(P::Command::NAME, caller);
        let run = self.prepare_and_run(caller, key, input, &mut record);
        let result = run.await;
        self.finish(record, caller, ending(&result)).await;
        result
    }

    async fn prepare_and_run<P>(
        &self,
        caller: &Caller,
        key: &RetryKey,
        input: &P,
        record: &mut Record,
    ) -> Result<Answer<<P::Command as Command>::Output>, CommandError>
    where
        P: Prepare + Serialize,
        <P::Command as Command>::Output: Serialize + DeserializeOwned,
    {
        let name = P::Command::NAME;
        let fingerprint = fingerprint(name, input)?;
        // Nobody may ask companies, or learn something from an error, without the permission.
        let access = P::Command::ACCESS;
        check(self.read(), caller, access, name, CHECK_WITHIN).await?;
        let command = if self.is_saved(caller, key).await? {
            None
        } else {
            match self.prepare(caller, input).await {
                Ok(command) => Some(command),
                // Another copy of the request can be the reason, because it was faster.
                Err(_) if self.is_saved(caller, key).await.unwrap_or(false) => None,
                Err(error) => return Err(error),
            }
        };
        self.run_once(caller, key, fingerprint, command.as_ref(), record)
            .await
    }

    async fn prepare<P: Prepare>(
        &self,
        caller: &Caller,
        input: &P,
    ) -> Result<P::Command, CommandError> {
        let prepared = timeout(PREPARE_WITHIN, input.prepare(self, caller)).await;
        prepared.unwrap_or(Err(CommandError::Temporary(Temporary::TimeLimit)))
    }

    /// Prepares a command and runs it, without a retry key. If a request is sent twice, it is done twice. For answers that must not
    /// be saved, such as one with a secret.
    pub async fn prepare_and_execute<P: Prepare>(
        &self,
        caller: &Caller,
        input: &P,
    ) -> Result<<P::Command as Command>::Output, CommandError> {
        let name = P::Command::NAME;
        let mut record = Record::new(name, caller);
        let work = async {
            check(self.read(), caller, P::Command::ACCESS, name, CHECK_WITHIN).await?;
            let command = self.prepare(caller, input).await?;
            self.try_execute(caller, &command, &mut record).await
        };
        let result = work.await;
        let ending = result.as_ref().map(|_| "saved");
        self.finish(record, caller, ending).await;
        result
    }

    /// Not from [`read`](Self::read), which can be a little behind one day.
    async fn is_saved(&self, caller: &Caller, key: &RetryKey) -> Result<bool, CommandError> {
        let sql = "SELECT EXISTS (SELECT FROM kernel.request WHERE caller = $1 AND key = $2)";
        let saved = sqlx::query_scalar(sql)
            .bind(caller.to_string())
            .bind(&key.0);
        Ok(saved.fetch_one(self.write()).await?)
    }

    /// Without a command, it only gives the first answer.
    async fn run_once<C>(
        &self,
        caller: &Caller,
        key: &RetryKey,
        fingerprint: Vec<u8>,
        command: Option<&C>,
        record: &mut Record,
    ) -> Result<Answer<C::Output>, CommandError>
    where
        C: Command,
        C::Output: Serialize + DeserializeOwned,
    {
        let once = Once {
            caller: caller.to_string(),
            key,
            command,
            fingerprint,
            knows: AtomicBool::new(false),
        };
        let mut result = self.try_execute(caller, &once, record).await;
        for _ in 1..ATTEMPTS {
            if !matches!(result, Err(CommandError::UnknownResult)) {
                break;
            }
            // Trying again finds the saved answer, or does the work if nothing was saved. If the
            // transaction is still open on the server, the key makes this attempt wait for it.
            once.knows.store(false, Ordering::Relaxed);
            result = self.try_execute(caller, &once, record).await;
            if result.is_err() && !once.knows.load(Ordering::Relaxed) {
                // "Nothing was saved" would be a guess.
                result = Err(CommandError::UnknownResult);
            }
        }
        result
    }

    /// Removes retry keys and answers older than `keep`, and returns how many. A request that is sent
    /// again after that counts as new.
    pub async fn remove_old_requests(&self, keep: Duration) -> Result<u64, CommandError> {
        let mut total = 0;
        loop {
            let removed = self.execute(&CLEAN_UP, &RemoveOldRequests { keep }).await?;
            total += removed;
            if removed < REMOVE_AT_ONCE.unsigned_abs() {
                return Ok(total);
            }
        }
    }
}

/// The word for the log, or the error.
fn ending<T>(result: &Result<Answer<T>, CommandError>) -> Result<&'static str, &CommandError> {
    result.as_ref().map(|answer| match answer.repeated {
        true => "repeated",
        false => "saved",
    })
}

/// `to_value` sorts the fields, so a `HashMap` gives the same text each time.
fn fingerprint(name: &str, input: &impl Serialize) -> Result<Vec<u8>, CommandError> {
    let input = serde_json::to_value(input)
        .map_err(|_| CommandError::internal("cannot turn the input into JSON"))?;
    let text = serde_json::json!([name, input]).to_string();
    Ok(Sha256::digest(text).to_vec())
}

struct Once<'a, C> {
    caller: String,
    key: &'a RetryKey,
    /// `None` if an answer is there already.
    command: Option<&'a C>,
    fingerprint: Vec<u8>,
    /// An attempt has seen whether an earlier one was saved.
    knows: AtomicBool,
}

impl<C> Command for Once<'_, C>
where
    C: Command,
    C::Output: Serialize + DeserializeOwned,
{
    const NAME: &'static str = C::NAME;
    const ACCESS: Access = C::ACCESS;
    const LIMIT: Duration = C::LIMIT;
    type Output = Answer<C::Output>;

    fn validate(&self, problems: &mut Problems) {
        if let Some(command) = self.command {
            command.validate(problems);
        }
    }

    async fn run(&self, tx: &mut Tx) -> Result<Self::Output, CommandError> {
        // This must be the first statement. If another copy is open, PostgreSQL waits here until it
        // is saved or has failed.
        let first = sqlx::query(
            "INSERT INTO kernel.request (caller, key, fingerprint) VALUES ($1, $2, $3)
             ON CONFLICT DO NOTHING",
        )
        .bind(&self.caller)
        .bind(&self.key.0)
        .bind(&self.fingerprint)
        .execute(tx.db())
        .await?;
        if first.rows_affected() == 0 {
            let output = self.first_answer(tx).await?;
            tx.repeated();
            return Ok(Answer {
                output,
                repeated: true,
            });
        }
        self.knows.store(true, Ordering::Relaxed);

        // The first answer was just removed, because it was old. The next request is prepared.
        let command = self.command;
        let command = command.ok_or(CommandError::Temporary(Temporary::Busy))?;
        let output = tx.run(command).await?;
        let answer = serde_json::to_string(&output)
            .map_err(|_| CommandError::internal("cannot turn the answer into JSON"))?;
        sqlx::query("UPDATE kernel.request SET answer = $3::json WHERE caller = $1 AND key = $2")
            .bind(&self.caller)
            .bind(&self.key.0)
            .bind(answer)
            .execute(tx.db())
            .await?;
        Ok(Answer {
            output,
            repeated: false,
        })
    }
}

impl<C: Command> Once<'_, C>
where
    C::Output: DeserializeOwned,
{
    async fn first_answer(&self, tx: &mut Tx) -> Result<C::Output, CommandError> {
        let saved: Option<(Vec<u8>, String)> = sqlx::query_as(
            "SELECT fingerprint, answer::text FROM kernel.request WHERE caller = $1 AND key = $2",
        )
        .bind(&self.caller)
        .bind(&self.key.0)
        .fetch_optional(tx.db())
        .await?;
        // The key was removed just now, because it was old. The next attempt does the work.
        let (fingerprint, answer) = saved.ok_or(CommandError::Temporary(Temporary::Busy))?;
        self.knows.store(true, Ordering::Relaxed);
        if fingerprint != self.fingerprint {
            return Err(CommandError::KeyReused);
        }
        serde_json::from_str(&answer).map_err(|_| CommandError::AlreadyDone)
    }
}

struct RemoveOldRequests {
    keep: Duration,
}

impl Command for RemoveOldRequests {
    const NAME: &'static str = "kernel.remove_old_requests";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = u64;

    async fn run(&self, tx: &mut Tx) -> Result<u64, CommandError> {
        tx.nothing_to_record();
        let removed = sqlx::query(
            "DELETE FROM kernel.request WHERE (caller, key) IN (
                 SELECT caller, key FROM kernel.request
                 WHERE saved_at < clock_timestamp() - make_interval(secs => $1)
                 ORDER BY saved_at LIMIT $2)",
        )
        .bind(self.keep.as_secs_f64())
        .bind(REMOVE_AT_ONCE)
        .execute(tx.db())
        .await?;
        Ok(removed.rows_affected())
    }
}
