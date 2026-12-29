//! Tells one module how each command ended, so that it can keep a record. The framework keeps none itself.

use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use sqlx::PgConnection;
use sqlx::postgres::PgPool;
use tokio::time::timeout;
use tracing::Instrument;

use crate::access::{Caller, Gatekeeper};
use crate::command::{CommandError, PlannedChange};

/// How a command ended. It never has the input or the output.
#[derive(Clone, Copy, Debug)]
pub struct Ended<'a> {
    /// Such as `catalog.rename_product`.
    pub command: &'a str,
    pub caller: &'a Caller,
    /// The staff member who ran it, or the one that the agent works for.
    pub staff: Option<i64>,
    /// `saved`, `repeated`, or the [kind of the error](CommandError::kind).
    pub result: &'static str,
    /// The permission that was missing.
    pub missing: Option<&'a str>,
    /// In the order in which the command named them. Empty after a failure.
    pub changes: &'a [PlannedChange],
}

pub type Recording<'a, T> = Pin<Box<dyn Future<Output = Result<T, CommandError>> + Send + 'a>>;

/// Hears of every command of every caller. Which of them it records is its own decision. A project has one at most,
/// see [`Module::recorder`](crate::Module::recorder).
pub trait Recorder: Send + Sync + 'static {
    /// Runs in the transaction of the command, just before it is saved. After an error, nothing is saved. It must not
    /// call another service.
    ///
    /// Saving can still fail afterwards, and the command can be tried again. So write only to `db`, which is then
    /// undone too.
    ///
    /// It can give back the ID of its entry, for `lost` in [`failed`](Self::failed).
    fn saved<'a>(
        &'a self,
        db: &'a mut PgConnection,
        ended: Ended<'a>,
    ) -> Recording<'a, Option<i64>>;

    /// Runs after a failure, when the transaction is gone. It has one second.
    ///
    /// `lost` is the ID from [`saved`](Self::saved), if nobody knows whether that transaction was saved. If it was, its
    /// entry is there already, and there must not be a second one.
    fn failed<'a>(
        &'a self,
        db: &'a PgPool,
        ended: Ended<'a>,
        lost: Option<i64>,
    ) -> Recording<'a, ()>;
}

/// The caller waits for the record of a failed command, so it cannot take long.
const WITHIN: Duration = Duration::from_secs(1);

pub(crate) struct Failure {
    pub(crate) command: &'static str,
    pub(crate) caller: Caller,
    pub(crate) error: CommandError,
    pub(crate) lost: Option<i64>,
}

/// Tells the recorder of a failure. If that is not possible, the log has the attempt.
pub(crate) async fn tell_failure(
    recorder: Arc<dyn Recorder>,
    gatekeeper: Option<Arc<dyn Gatekeeper>>,
    db: PgPool,
    failure: Failure,
) {
    let Failure {
        command,
        caller,
        error,
        lost,
    } = failure;
    let result = error.kind();
    // A task of its own, so that a caller who leaves now cannot stop it.
    let work = async move {
        let told = async {
            let missing = match &error {
                CommandError::NotAllowed(permission) => Some(permission.as_str()),
                _ => None,
            };
            let staff = match (&gatekeeper, caller.id()) {
                (Some(gatekeeper), Some(id)) => gatekeeper.staff_behind(&db, id).await?,
                _ => None,
            };
            let ended = Ended {
                command,
                caller: &caller,
                staff,
                result,
                missing,
                changes: &[],
            };
            recorder.failed(&db, ended, lost).await
        };
        let cause = match timeout(WITHIN, told).await {
            Ok(Ok(())) => return,
            // `CommandError` hides values that PostgreSQL repeats in its messages.
            Ok(Err(error)) => format!("{error:?}"),
            Err(_) => "it took too long".to_owned(),
        };
        let caller = caller.to_string();
        tracing::error!(command, caller, result, cause, "no audit entry");
    };
    // The log lines of the task still belong to the request.
    let _ = tokio::spawn(work.in_current_span()).await;
}
