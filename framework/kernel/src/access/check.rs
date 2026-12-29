use std::sync::Arc;
use std::time::Duration;

use sqlx::{Acquire, PgConnection};
use tokio::time::timeout;

use super::caller::Who;
use super::session::{SessionOwner, Sessions, is_session};
use super::{Access, Caller, Gatekeeper, KeyKind, Permission, Question};
use crate::command::{CommandError, Database, Temporary, Tx};

/// The longest time for a check outside a command.
pub(super) const CHECK_WITHIN: Duration = Duration::from_secs(5);

/// The modules that know who a caller is.
#[derive(Clone, Default)]
pub(crate) struct Guards {
    pub(crate) gatekeeper: Option<Arc<dyn Gatekeeper>>,
    pub(crate) sessions: Option<Arc<dyn Sessions>>,
}

/// What is known about a caller and a permission.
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
        self.check_read(caller, access, "a check").await
    }

    /// The same check as for a command, outside of one.
    pub(crate) async fn check_read(
        &self,
        caller: &Caller,
        access: Access,
        what: &str,
    ) -> Result<(), CommandError> {
        let guards = self.guards();
        let mut connection = self.read().acquire().await?;
        let check = async {
            if caller.is_visitor() || caller.is_system() {
                let db = &mut *connection;
                return check(db, guards, caller, access, what, CHECK_WITHIN).await;
            }
            // The time limit counts for the statements of the modules too.
            let mut transaction = connection.begin().await?;
            let db = &mut *transaction;
            let staff = check(db, guards, caller, access, what, CHECK_WITHIN).await?;
            transaction.rollback().await?;
            Ok(staff)
        };
        // PostgreSQL stops a slow statement first, and then gives a better error.
        timeout(CHECK_WITHIN + Duration::from_secs(1), check)
            .await
            .map_err(|_| CommandError::Temporary(Temporary::TimeLimit))?
            .map(drop)
    }

    /// The app or agent that an access key belongs to, the staff member who has signed in, or the customer of a
    /// [session](Sessions). The error is the same for a key that is unknown, expired or cancelled.
    pub async fn caller_of(&self, key: &str) -> Result<Caller, CommandError> {
        if is_session(key) {
            return self.customer_of(key).await;
        }
        let found = match self.gatekeeper() {
            Some(gatekeeper) => timeout(CHECK_WITHIN, gatekeeper.owner_of(self.read(), key))
                .await
                .map_err(|_| CommandError::Temporary(Temporary::TimeLimit))??,
            None => None,
        };
        let Some(owner) = found else {
            tracing::warn!("an unknown access key was used");
            return Err(CommandError::UnknownCaller);
        };
        let caller = match owner.kind {
            KeyKind::Agent => Caller::agent(owner.caller, owner.key),
            KeyKind::App => Caller::app(owner.caller, owner.key),
            KeyKind::SignIn => Caller::signed_in(owner.caller, owner.key),
        };
        // The same rules as for a command, so that they are written only once.
        let known = self.check_read(&caller, Access::Public, "a key").await;
        if known == Err(CommandError::UnknownCaller) {
            // The audit record has only commands, so this is the only trace.
            let (caller, key) = (caller.to_string(), owner.key);
            if owner.kind == KeyKind::SignIn {
                // Normal after 12 hours.
                tracing::info!(caller, key, "a sign-in that has ended was used");
            } else {
                tracing::warn!(caller, key, "an access key that no longer works was used");
            }
        }
        known.map(|()| caller)
    }
}

/// Limits the time of the transaction and checks the caller. Nothing is kept in memory, so a change of access counts at once
/// on every copy of the program. `what` names the command, for the log.
///
/// A module says whether a customer is still signed in, and the framework decides the rest about everybody who is not staff,
/// an app or an agent. Returns the staff member behind the caller.
pub(crate) async fn check(
    db: &mut PgConnection,
    guards: &Guards,
    caller: &Caller,
    access: Access,
    what: &str,
    limit: Duration,
) -> Result<Option<i64>, CommandError> {
    // 0 would mean no limit.
    let limit = limit.as_millis().max(1).to_string();
    let needs = match access {
        Access::Needs(permission) => Some(permission.name()),
        Access::Public => None,
    };
    let mut staff = None;
    let answer = match caller.who() {
        Who::Visitor(id) if id.is_empty() => {
            return Err(CommandError::internal("a visitor without an ID"));
        }
        Who::Staff { .. } | Who::App { .. } | Who::Agent { .. } => {
            let (Some(gatekeeper), Some(id)) = (&guards.gatekeeper, caller.id()) else {
                return Err(CommandError::UnknownCaller);
            };
            let declared = is_declared(db, &limit, needs).await?;
            let question = Question {
                caller: id,
                key: caller.key(),
                sign_in: caller.sign_in_id(),
                permission: needs,
            };
            let decision = gatekeeper.ask(db, question).await?;
            staff = decision.staff;
            Answer {
                known: decision.known,
                declared,
                allowed: decision.allowed,
            }
        }
        Who::Customer { id, session } => {
            let sessions = guards.sessions.as_ref();
            let sessions = sessions.ok_or(CommandError::UnknownCaller)?;
            let (customer, session) = (*id, *session);
            let declared = is_declared(db, &limit, needs).await?;
            Answer {
                known: sessions
                    .is_open(db, SessionOwner { customer, session })
                    .await?,
                declared,
                // A customer never has a permission, whatever the module says.
                allowed: false,
            }
        }
        Who::System(_) | Who::Visitor(_) => Answer {
            known: true,
            declared: is_declared(db, &limit, needs).await?,
            allowed: matches!(caller.who(), Who::System(_)),
        },
    };
    if !answer.known {
        return Err(CommandError::UnknownCaller);
    }
    let Some(permission) = needs else {
        return Ok(staff);
    };
    if !answer.declared {
        return Err(CommandError::internal(format!(
            "{what} needs the permission \"{permission}\", which no module declares"
        )));
    }
    if !answer.allowed {
        return Err(CommandError::NotAllowed(permission.to_owned()));
    }
    Ok(staff)
}

impl Database {
    /// The name and the description of every permission, in the order of their names. It can still have those of a module that
    /// was removed.
    pub async fn permissions(&self) -> Result<Vec<(String, String)>, CommandError> {
        let sql = "SELECT name, description FROM kernel.permission ORDER BY name";
        Ok(sqlx::query_as(sql).fetch_all(self.read()).await?)
    }
}

impl Tx {
    /// Those of these permissions that a module has declared.
    pub async fn declared_permissions(
        &mut self,
        names: &[String],
    ) -> Result<Vec<String>, CommandError> {
        let sql = "SELECT name FROM kernel.permission WHERE name = ANY ($1)";
        let declared = sqlx::query_scalar(sql).bind(names).fetch_all(self.db());
        Ok(declared.await?)
    }
}

async fn is_declared(
    db: &mut PgConnection,
    limit: &str,
    needs: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let Some(permission) = needs else {
        sqlx::query("SELECT set_config('transaction_timeout', $1, true)")
            .bind(limit)
            .execute(db)
            .await?;
        return Ok(false);
    };
    let (_, declared): (String, bool) = sqlx::query_as(
        "SELECT set_config('transaction_timeout', $1, true),
             EXISTS (SELECT FROM kernel.permission WHERE name = $2)",
    )
    .bind(limit)
    .bind(permission)
    .fetch_one(db)
    .await?;
    Ok(declared)
}
