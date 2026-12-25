use std::time::Duration;

use sqlx::postgres::PgPool;
use tokio::time::timeout;
use tracing::Instrument;

use crate::access::Caller;
use crate::command::CommandError;

/// The caller waits for the entry of a failed command, so it cannot take long.
const WITHIN: Duration = Duration::from_secs(1);

/// Writes the entry of a command that failed. Its transaction is gone, so this is a new one. If it
/// is not possible, the log has the attempt.
///
/// `lost` is the ID of the entry in an attempt with an unknown result. If that attempt was saved, its
/// entry stays and this one is not written. PostgreSQL waits if the attempt is still open.
pub(crate) async fn save_failure(
    pool: PgPool,
    command: &'static str,
    caller: Caller,
    error: CommandError,
    lost: Option<i64>,
) {
    let result = error.kind();
    // A task of its own, so that a caller who leaves now cannot stop it.
    let work = async move {
        let entry = insert(&pool, command, &caller, &error, lost);
        let cause = match timeout(WITHIN, entry).await {
            Ok(Ok(())) => return,
            // `CommandError` hides values that PostgreSQL repeats in its messages.
            Ok(Err(error)) => format!("{:?}", CommandError::from(error)),
            Err(_) => "it took too long".to_owned(),
        };
        let caller = caller.to_string();
        tracing::error!(command, caller, result, cause, "no audit entry");
    };
    // The log lines of the task still belong to the request.
    let _ = tokio::spawn(work.in_current_span()).await;
}

async fn insert(
    pool: &PgPool,
    command: &str,
    caller: &Caller,
    error: &CommandError,
    lost: Option<i64>,
) -> Result<(), sqlx::Error> {
    let missing = match error {
        CommandError::NotAllowed(permission) => Some(permission),
        _ => None,
    };
    sqlx::query(
        "INSERT INTO kernel.audit (id, command, caller, staff_id, result, missing, changes)
         OVERRIDING SYSTEM VALUE
         VALUES (coalesce($1, nextval(pg_get_serial_sequence('kernel.audit', 'id'))), $2, $3,
             (SELECT CASE kind WHEN 'staff' THEN id ELSE works_for END
              FROM kernel.caller WHERE id = $4), $5, $6, 0)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(lost)
    .bind(command)
    .bind(caller.to_string())
    .bind(caller.id())
    .bind(error.kind())
    .bind(missing)
    .execute(pool)
    .await?;
    Ok(())
}
