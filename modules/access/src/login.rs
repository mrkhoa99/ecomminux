//! The SQL for signing in. Every command locks the caller before the login.

use std::time::{Duration, SystemTime};

use ecomminux_kernel::command::{CommandError, Problems};
use ecomminux_kernel::secret::{fingerprint, random_text};
use sqlx::postgres::{PgConnection, PgExecutor};

/// The text of each sign-in begins with it, and that of an access key does not.
pub(crate) const STAFF_START: &str = "ecomminux_staff_";
/// This text is only good for answering a step.
const STEP_START: &str = "ecomminux_step_";

/// A working day.
const KEEP: Duration = Duration::from_secs(12 * 60 * 60);
const STEP_WITHIN: Duration = Duration::from_secs(5 * 60);

/// How many old rows go when a new one comes.
const MOST_DELETED: i64 = 10;

/// Not `Debug`, because the hash helps somebody who guesses.
#[derive(sqlx::FromRow)]
pub(crate) struct Login {
    pub(crate) caller_id: i64,
    /// Nothing for somebody who has not used the invitation.
    pub(crate) password: Option<String>,
    /// After 10 failures, for 15 minutes.
    pub(crate) blocked: bool,
}

/// Nothing for somebody who is switched off.
pub(crate) async fn by_email(
    db: impl PgExecutor<'_>,
    email: &str,
) -> Result<Option<Login>, CommandError> {
    let sql = "SELECT l.caller_id, l.password, coalesce(l.failures >= 10
             AND l.failed_at > clock_timestamp() - interval '15 minutes', false) AS blocked
         FROM access.login l JOIN access.caller c ON c.id = l.caller_id WHERE l.email = $1 AND c.active";
    Ok(sqlx::query_as(sql).bind(email).fetch_optional(db).await?)
}

/// Until the end of the command, nobody can switch the staff member off, sign them in or change the password. Nothing if they
/// are switched off or have no login.
pub(crate) async fn lock(db: &mut PgConnection, staff: i64) -> Result<Option<Login>, CommandError> {
    let sql = "SELECT id FROM access.caller WHERE id = $1 AND active FOR SHARE";
    let caller: Option<i64> = sqlx::query_scalar(sql)
        .bind(staff)
        .fetch_optional(&mut *db)
        .await?;
    if caller.is_none() {
        return Ok(None);
    }
    let sql = "SELECT caller_id, password, coalesce(failures >= 10
             AND failed_at > clock_timestamp() - interval '15 minutes', false) AS blocked
         FROM access.login WHERE caller_id = $1 FOR UPDATE";
    Ok(sqlx::query_as(sql).bind(staff).fetch_optional(db).await?)
}

pub(crate) async fn is_blocked(db: impl PgExecutor<'_>, staff: i64) -> Result<bool, CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM access.login WHERE caller_id = $1 AND failures >= 10
             AND failed_at > clock_timestamp() - interval '15 minutes')";
    Ok(sqlx::query_scalar(sql).bind(staff).fetch_one(db).await?)
}

/// What a wrong answer has done to a login.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Counted {
    /// Also for a login that does not exist.
    Open,
    /// This one has blocked it.
    BlockedNow,
    /// It was blocked already, so this one did not count.
    BlockedBefore,
}

pub(crate) async fn count_failure(
    db: &mut PgConnection,
    staff: i64,
) -> Result<Counted, CommandError> {
    let sql = "UPDATE access.login SET failed_at = clock_timestamp(), failures = CASE
             WHEN failed_at > clock_timestamp() - interval '15 minutes' THEN failures + 1 ELSE 1 END
         WHERE caller_id = $1 AND (failures < 10 OR failed_at <= clock_timestamp() - interval '15 minutes')
         RETURNING failures >= 10";
    let done = sqlx::query_scalar(sql).bind(staff);
    Ok(match done.fetch_optional(db).await? {
        Some(false) => Counted::Open,
        Some(true) => Counted::BlockedNow,
        None => Counted::BlockedBefore,
    })
}

/// Only the ID, because an email address is private. The line also has the ID of the request.
pub(crate) fn tell_blocked(staff: i64) {
    tracing::warn!(
        staff,
        "a staff member is blocked for 15 minutes after 10 wrong passwords or codes"
    );
}

pub(crate) async fn forget_failures(db: &mut PgConnection, staff: i64) -> Result<(), CommandError> {
    let sql = "UPDATE access.login SET failures = 0, failed_at = NULL
         WHERE caller_id = $1 AND failures > 0";
    sqlx::query(sql).bind(staff).execute(db).await?;
    Ok(())
}

/// Ends everything that has begun with the old password.
pub(crate) async fn set_password(
    db: &mut PgConnection,
    staff: i64,
    password: &str,
) -> Result<(), CommandError> {
    let sql = "UPDATE access.login SET password = $2, failures = 0, failed_at = NULL
         WHERE caller_id = $1";
    let save = sqlx::query(sql).bind(staff).bind(password);
    save.execute(&mut *db).await?;
    end_all(db, staff).await
}

/// Gives the text and when it ends. Only its fingerprint is saved.
pub(crate) async fn add_session(
    db: &mut PgConnection,
    staff: i64,
) -> Result<(String, SystemTime), CommandError> {
    let sql = "DELETE FROM access.session WHERE id IN (
             SELECT id FROM access.session WHERE expires_at < now()
             ORDER BY expires_at LIMIT $1 FOR UPDATE SKIP LOCKED)";
    sqlx::query(sql)
        .bind(MOST_DELETED)
        .execute(&mut *db)
        .await?;
    let text = random_text(STAFF_START)?;
    let sql = "INSERT INTO access.session (caller_id, fingerprint, expires_at)
         VALUES ($1, $2, clock_timestamp() + make_interval(secs => $3))";
    let row = sqlx::query(sql).bind(staff).bind(fingerprint(&text));
    row.bind(KEEP.as_secs_f64()).execute(db).await?;
    Ok((text, SystemTime::now() + KEEP))
}

/// The staff member and the ID. It can have ended.
pub(crate) async fn session_owner(
    db: impl PgExecutor<'_>,
    fingerprint: &[u8],
) -> Result<Option<(i64, i64)>, CommandError> {
    let sql = "SELECT caller_id, id FROM access.session WHERE fingerprint = $1";
    let row = sqlx::query_as(sql).bind(fingerprint);
    Ok(row.fetch_optional(db).await?)
}

pub(crate) async fn end_session(db: &mut PgConnection, id: i64) -> Result<(), CommandError> {
    let sql = "DELETE FROM access.session WHERE id = $1";
    sqlx::query(sql).bind(id).execute(db).await?;
    Ok(())
}

/// Signs somebody out everywhere, and ends their codes and open steps.
pub(crate) async fn end_all(db: &mut PgConnection, staff: i64) -> Result<(), CommandError> {
    for sql in [
        "DELETE FROM access.session WHERE caller_id = $1",
        "DELETE FROM access.open_step WHERE caller_id = $1",
        "DELETE FROM access.code WHERE caller_id = $1",
    ] {
        sqlx::query(sql).bind(staff).execute(&mut *db).await?;
    }
    Ok(())
}

/// Gives the text with which the step can be answered.
pub(crate) async fn add_step(
    db: &mut PgConnection,
    staff: i64,
    step: &str,
    done: &[String],
) -> Result<(String, SystemTime), CommandError> {
    let sql = "DELETE FROM access.open_step WHERE id IN (
             SELECT id FROM access.open_step WHERE expires_at < now()
             ORDER BY expires_at LIMIT $1 FOR UPDATE SKIP LOCKED)";
    sqlx::query(sql)
        .bind(MOST_DELETED)
        .execute(&mut *db)
        .await?;
    let text = random_text(STEP_START)?;
    let sql = "INSERT INTO access.open_step (caller_id, fingerprint, step, done, expires_at)
         VALUES ($1, $2, $3, $4, clock_timestamp() + make_interval(secs => $5))";
    let row = sqlx::query(sql)
        .bind(staff)
        .bind(fingerprint(&text))
        .bind(step)
        .bind(done);
    row.bind(STEP_WITHIN.as_secs_f64()).execute(db).await?;
    Ok((text, SystemTime::now() + STEP_WITHIN))
}

#[derive(sqlx::FromRow)]
pub(crate) struct OpenStep {
    pub(crate) id: i64,
    pub(crate) caller_id: i64,
    pub(crate) step: String,
    pub(crate) done: Vec<String>,
}

pub(crate) async fn open_step(
    db: impl PgExecutor<'_>,
    text: &str,
) -> Result<Option<OpenStep>, CommandError> {
    let sql = "SELECT s.id, s.caller_id, s.step, s.done FROM access.open_step s
         JOIN access.caller c ON c.id = s.caller_id
         WHERE s.fingerprint = $1 AND s.expires_at > clock_timestamp() AND c.active";
    let row = sqlx::query_as(sql).bind(fingerprint(text));
    Ok(row.fetch_optional(db).await?)
}

/// Says false if somebody else has used it already.
pub(crate) async fn use_step(db: &mut PgConnection, id: i64) -> Result<bool, CommandError> {
    let sql = "DELETE FROM access.open_step WHERE id = $1 AND expires_at > clock_timestamp()";
    let done = sqlx::query(sql).bind(id).execute(db).await?;
    Ok(done.rows_affected() > 0)
}

/// Saves the address of a staff member. An open code went to the old one, so it ends.
pub(crate) async fn set_email(
    db: &mut PgConnection,
    staff: i64,
    email: &str,
) -> Result<(), CommandError> {
    let sql = "INSERT INTO access.login (caller_id, email) VALUES ($1, $2)
         ON CONFLICT (caller_id) DO UPDATE SET email = excluded.email";
    let save = sqlx::query(sql).bind(staff).bind(email);
    save.execute(&mut *db).await.map_err(|error| {
        let constraint = error.as_database_error().and_then(|e| e.constraint());
        if constraint != Some("login_email") {
            return error.into();
        }
        let mut problems = Problems::default();
        let message = "Another staff member has this address";
        problems.add("email", "taken", message);
        CommandError::Invalid(problems)
    })?;
    let sql = "DELETE FROM access.code WHERE caller_id = $1";
    sqlx::query(sql).bind(staff).execute(db).await?;
    Ok(())
}
