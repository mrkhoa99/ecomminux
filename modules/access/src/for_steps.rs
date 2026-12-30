//! What a module needs that adds a step to the sign-in. Every module can use it.

use ecomminux_kernel::command::{CommandError, Database, Problems, Tx};
use ecomminux_kernel::email::read_email;
use sqlx::PgExecutor;

use crate::login::{self, Counted, tell_blocked};
use crate::manage::Manager;
use crate::sign_in::blocked;
use crate::staff::lock_staff;

/// Somebody who has entered the right password, and must still do a step.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct WaitingFor {
    pub staff: i64,
    /// The name of the step.
    pub step: String,
}

/// Who has this `continue` text. `None` if it is unknown, used or older than 5 minutes.
pub async fn waiting_for(
    database: &Database,
    go_on: &str,
) -> Result<Option<WaitingFor>, CommandError> {
    let open = login::open_step(database.read(), go_on).await?;
    Ok(open.map(|open| WaitingFor {
        staff: open.caller_id,
        step: open.step,
    }))
}

/// Refuses a caller who could get more permissions if they acted as this staff member. Use it before a change that makes it easier
/// to sign in as somebody else. Until the end of the command, nobody can give the staff member another role.
pub async fn may_act_as(tx: &mut Tx, staff: i64) -> Result<(), CommandError> {
    let manager = Manager::of(tx)?;
    lock_staff(tx, staff).await?;
    manager.may_enable(tx, staff).await
}

/// An error if somebody has guessed too often for this staff member, see [`count_wrong_answer`].
pub async fn must_not_be_blocked(tx: &mut Tx, staff: i64) -> Result<(), CommandError> {
    match login::is_blocked(tx.db(), staff).await? {
        true => Err(blocked()),
        false => Ok(()),
    }
}

/// For a wrong answer outside of the sign-in. It counts together with wrong passwords. The command must be saved, or nothing is
/// counted. During the sign-in, the platform counts by itself.
pub async fn count_wrong_answer(tx: &mut Tx, staff: i64) -> Result<(), CommandError> {
    if login::count_failure(tx.db(), staff, None).await? == Counted::BlockedNow {
        tell_blocked(staff, None);
    }
    Ok(())
}

pub async fn staff_with_email(
    db: impl PgExecutor<'_>,
    email: &str,
) -> Result<Option<i64>, CommandError> {
    let sql = "SELECT caller_id FROM access.login WHERE email = $1";
    let email = read_email(email, &mut Problems::default());
    Ok(sqlx::query_scalar(sql)
        .bind(email)
        .fetch_optional(db)
        .await?)
}

pub async fn email_of(db: impl PgExecutor<'_>, staff: i64) -> Result<Option<String>, CommandError> {
    let sql = "SELECT email FROM access.login WHERE caller_id = $1";
    Ok(sqlx::query_scalar(sql)
        .bind(staff)
        .fetch_optional(db)
        .await?)
}

/// The IDs of the roles.
pub async fn roles_of(db: impl PgExecutor<'_>, staff: i64) -> Result<Vec<i64>, CommandError> {
    let sql = "SELECT role_id FROM access.caller_role WHERE caller_id = $1 ORDER BY role_id";
    Ok(sqlx::query_scalar(sql).bind(staff).fetch_all(db).await?)
}
