use std::time::Duration;

use sqlx::PgExecutor;

use super::caller::Who;
use super::{Access, Caller, Permission};
use crate::command::{CommandError, Database};

/// The longest time for a check outside a command.
pub(crate) const CHECK_WITHIN: Duration = Duration::from_secs(5);

/// What the database says about a caller and a permission.
struct Answer {
    /// The caller exists and is switched on, and nothing has expired or was cancelled.
    known: bool,
    /// A module has declared the permission.
    declared: bool,
    allowed: bool,
}

impl Database {
    /// Checks a permission before reading data that is not public. Commands are checked without this.
    pub async fn check(
        &self,
        caller: &Caller,
        permission: &'static Permission,
    ) -> Result<(), CommandError> {
        let access = Access::Needs(permission);
        check(self.read(), caller, access, "a check", CHECK_WITHIN).await
    }
}

/// Limits the time of the transaction and checks the caller, in one statement. Nothing is kept in
/// memory, so a change of access counts at once on every copy of the program. `what` names the
/// command, for the log.
pub(crate) async fn check(
    connection: impl PgExecutor<'_>,
    caller: &Caller,
    access: Access,
    what: &str,
    limit: Duration,
) -> Result<(), CommandError> {
    // 0 would mean no limit.
    let limit = limit.as_millis().max(1).to_string();
    let needs = match access {
        Access::Needs(permission) => Some(permission.name()),
        Access::Public => None,
    };
    let answer = match caller.who() {
        Who::Visitor(id) if id.is_empty() => {
            return Err(CommandError::internal("a visitor without an ID"));
        }
        Who::Staff { id } => ask(connection, &limit, *id, None, needs).await?,
        Who::App { id, key } | Who::Agent { id, key } => {
            ask(connection, &limit, *id, Some(*key), needs).await?
        }
        Who::Customer { id, session } => {
            ask_customer(connection, &limit, *id, *session, needs).await?
        }
        Who::System(_) | Who::Visitor(_) => Answer {
            known: true,
            declared: is_declared(connection, &limit, needs).await?,
            allowed: matches!(caller.who(), Who::System(_)),
        },
    };
    if !answer.known {
        return Err(CommandError::UnknownCaller);
    }
    let Some(permission) = needs else {
        return Ok(());
    };
    if !answer.declared {
        return Err(CommandError::internal(format!(
            "{what} needs the permission \"{permission}\", which no module declares"
        )));
    }
    if !answer.allowed {
        return Err(CommandError::NotAllowed(permission.to_owned()));
    }
    Ok(())
}

/// An agent needs the permission itself, and so does the staff member it works for.
async fn ask(
    connection: impl PgExecutor<'_>,
    limit: &str,
    id: i64,
    key: Option<i64>,
    needs: Option<&str>,
) -> Result<Answer, sqlx::Error> {
    let (_, known, declared, allowed): (String, bool, bool, bool) = sqlx::query_as(
        "WITH me AS (
             SELECT c.id, c.works_for FROM kernel.caller c
             WHERE c.id = $2 AND c.active
                 AND (c.expires_at IS NULL OR c.expires_at > statement_timestamp())
                 AND CASE WHEN $3::bigint IS NULL THEN c.kind = 'staff' ELSE EXISTS (
                     SELECT FROM kernel.access_key k
                     WHERE k.id = $3 AND k.caller_id = c.id AND k.cancelled_at IS NULL
                         AND (k.expires_at IS NULL OR k.expires_at > statement_timestamp())) END
                 AND (c.works_for IS NULL OR EXISTS (
                     SELECT FROM kernel.caller s WHERE s.id = c.works_for AND s.active))
         )
         SELECT set_config('transaction_timeout', $1, true),
             EXISTS (SELECT FROM me),
             EXISTS (SELECT FROM kernel.permission WHERE name = $4),
             coalesce((
                 SELECT bool_and(EXISTS (
                     SELECT FROM kernel.caller_role g JOIN kernel.role r ON r.id = g.role_id
                     WHERE g.caller_id = who.id AND (r.owner OR EXISTS (
                         SELECT FROM kernel.role_permission p
                         WHERE p.role_id = r.id AND p.permission = $4))))
                 FROM me, LATERAL (VALUES (me.id), (me.works_for)) who (id)
                 WHERE who.id IS NOT NULL), false)",
    )
    .bind(limit)
    .bind(id)
    .bind(key)
    .bind(needs)
    .fetch_one(connection)
    .await?;
    Ok(Answer {
        known,
        declared,
        allowed,
    })
}

/// A customer never has a permission.
async fn ask_customer(
    connection: impl PgExecutor<'_>,
    limit: &str,
    id: i64,
    session: i64,
    needs: Option<&str>,
) -> Result<Answer, sqlx::Error> {
    let (_, known, declared): (String, bool, bool) = sqlx::query_as(
        "SELECT set_config('transaction_timeout', $1, true),
             EXISTS (SELECT FROM kernel.session
                 WHERE id = $2 AND customer_id = $3 AND expires_at > statement_timestamp()),
             EXISTS (SELECT FROM kernel.permission WHERE name = $4)",
    )
    .bind(limit)
    .bind(session)
    .bind(id)
    .bind(needs)
    .fetch_one(connection)
    .await?;
    Ok(Answer {
        known,
        declared,
        allowed: false,
    })
}

async fn is_declared(
    connection: impl PgExecutor<'_>,
    limit: &str,
    needs: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let Some(permission) = needs else {
        sqlx::query("SELECT set_config('transaction_timeout', $1, true)")
            .bind(limit)
            .execute(connection)
            .await?;
        return Ok(false);
    };
    let (_, declared): (String, bool) = sqlx::query_as(
        "SELECT set_config('transaction_timeout', $1, true),
             EXISTS (SELECT FROM kernel.permission WHERE name = $2)",
    )
    .bind(limit)
    .bind(permission)
    .fetch_one(connection)
    .await?;
    Ok(declared)
}
