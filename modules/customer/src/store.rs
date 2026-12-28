//! The only place with SQL.

use ecomminux_kernel::command::CommandError;
use sqlx::postgres::{PgConnection, PgExecutor};

use crate::queries::Me;

/// How many old resets go when a new one comes.
const MOST_DELETED: i64 = 10;

/// What a sign-in needs to know. Not `Debug`, because the hash helps somebody who guesses.
#[derive(sqlx::FromRow)]
pub(crate) struct Account {
    pub(crate) id: i64,
    pub(crate) password: String,
    /// After 10 wrong passwords in a row, for 15 minutes.
    pub(crate) blocked: bool,
}

/// Gives nothing if the address has an account.
pub(crate) async fn add_account(
    db: &mut PgConnection,
    email: &str,
    name: &str,
    password: &str,
) -> Result<Option<i64>, CommandError> {
    let sql = "INSERT INTO customer.account (email, name, password) VALUES ($1, $2, $3)
         ON CONFLICT ON CONSTRAINT account_email DO NOTHING RETURNING id";
    let row = sqlx::query_scalar(sql).bind(email).bind(name);
    Ok(row.bind(password).fetch_optional(db).await?)
}

pub(crate) async fn by_email(
    db: impl PgExecutor<'_>,
    email: &str,
) -> Result<Option<Account>, CommandError> {
    let sql = "SELECT id, password, coalesce(failures >= 10
             AND failed_at > clock_timestamp() - interval '15 minutes', false) AS blocked
         FROM customer.account WHERE email = $1";
    Ok(sqlx::query_as(sql).bind(email).fetch_optional(db).await?)
}

/// Nobody else can sign in, count a wrong password or change the password until the end of the command.
pub(crate) async fn lock(db: &mut PgConnection, id: i64) -> Result<Account, CommandError> {
    let sql = "SELECT id, password, coalesce(failures >= 10
             AND failed_at > clock_timestamp() - interval '15 minutes', false) AS blocked
         FROM customer.account WHERE id = $1 FOR UPDATE";
    let found = sqlx::query_as(sql).bind(id).fetch_optional(db).await?;
    found.ok_or(CommandError::NotFound("customer"))
}

pub(crate) async fn lock_by_email(
    db: &mut PgConnection,
    email: &str,
) -> Result<Option<i64>, CommandError> {
    let sql = "SELECT id FROM customer.account WHERE email = $1 FOR UPDATE";
    let row = sqlx::query_scalar(sql).bind(email);
    Ok(row.fetch_optional(db).await?)
}

/// Says false, and counts nothing, if the account is blocked already.
pub(crate) async fn count_failure(db: &mut PgConnection, id: i64) -> Result<bool, CommandError> {
    let sql = "UPDATE customer.account SET failed_at = clock_timestamp(), failures = CASE
             WHEN failed_at > clock_timestamp() - interval '15 minutes' THEN failures + 1 ELSE 1 END
         WHERE id = $1 AND (failures < 10 OR failed_at <= clock_timestamp() - interval '15 minutes')";
    let done = sqlx::query(sql).bind(id).execute(db).await?;
    Ok(done.rows_affected() > 0)
}

pub(crate) async fn forget_failures(db: &mut PgConnection, id: i64) -> Result<(), CommandError> {
    let sql = "UPDATE customer.account SET failures = 0, failed_at = NULL
         WHERE id = $1 AND failures > 0";
    sqlx::query(sql).bind(id).execute(db).await?;
    Ok(())
}

pub(crate) async fn set_password(
    db: &mut PgConnection,
    id: i64,
    password: &str,
) -> Result<(), CommandError> {
    let sql = "UPDATE customer.account SET password = $2, failures = 0, failed_at = NULL
         WHERE id = $1";
    let save = sqlx::query(sql).bind(id).bind(password);
    save.execute(db).await?;
    Ok(())
}

pub(crate) async fn me(db: impl PgExecutor<'_>, id: i64) -> Result<Option<Me>, CommandError> {
    let sql = "SELECT id AS customer, name, email FROM customer.account WHERE id = $1";
    Ok(sqlx::query_as(sql).bind(id).fetch_optional(db).await?)
}

/// Never waits for somebody who holds one.
pub(crate) async fn delete_old_resets(db: &mut PgConnection) -> Result<(), CommandError> {
    let sql = "DELETE FROM customer.reset WHERE id IN (
             SELECT id FROM customer.reset WHERE asked_at < now() - interval '1 day'
             ORDER BY asked_at LIMIT $1 FOR UPDATE SKIP LOCKED)";
    sqlx::query(sql).bind(MOST_DELETED).execute(db).await?;
    Ok(())
}

pub(crate) async fn resets_of_last_hour(
    db: &mut PgConnection,
    account: i64,
) -> Result<i64, CommandError> {
    let sql = "SELECT count(*) FROM customer.reset
         WHERE account_id = $1 AND asked_at > clock_timestamp() - interval '1 hour'";
    Ok(sqlx::query_scalar(sql).bind(account).fetch_one(db).await?)
}

pub(crate) async fn add_reset(
    db: &mut PgConnection,
    account: i64,
    channel: i64,
) -> Result<i64, CommandError> {
    let sql = "INSERT INTO customer.reset (account_id, channel_id) VALUES ($1, $2) RETURNING id";
    let row = sqlx::query_scalar(sql).bind(account).bind(channel);
    Ok(row.fetch_one(db).await?)
}

/// Gives the address and the name of the customer, and the channel. Nothing if the reset is gone.
pub(crate) async fn save_code(
    db: &mut PgConnection,
    reset: i64,
    fingerprint: &[u8],
) -> Result<Option<((String, String), i64)>, CommandError> {
    let sql = "UPDATE customer.reset r SET fingerprint = $2,
             expires_at = clock_timestamp() + interval '1 hour'
         FROM customer.account a WHERE r.id = $1 AND a.id = r.account_id
         RETURNING a.email, a.name, r.channel_id";
    let row = sqlx::query_as(sql).bind(reset).bind(fingerprint);
    let found: Option<(String, String, i64)> = row.fetch_optional(db).await?;
    Ok(found.map(|(email, name, channel)| ((email, name), channel)))
}

/// Nothing for a code that is unknown, used or too old.
pub(crate) async fn account_of_code(
    db: impl PgExecutor<'_>,
    fingerprint: &[u8],
) -> Result<Option<i64>, CommandError> {
    let sql = "SELECT account_id FROM customer.reset
         WHERE fingerprint = $1 AND expires_at > clock_timestamp()";
    let row = sqlx::query_scalar(sql).bind(fingerprint);
    Ok(row.fetch_optional(db).await?)
}

pub(crate) async fn delete_resets(db: &mut PgConnection, account: i64) -> Result<(), CommandError> {
    let sql = "DELETE FROM customer.reset WHERE account_id = $1";
    sqlx::query(sql).bind(account).execute(db).await?;
    Ok(())
}
