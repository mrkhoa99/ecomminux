use std::fmt;
use std::time::{Duration, SystemTime};

use super::Caller;
use super::caller::Who;
use crate::command::{CommandError, Database, Tx};
use crate::secret::{fingerprint, random_text};

/// Not the start of an access key, so that one look at the text says where to search.
const START: &str = "ecomminux_customer_";

/// How many expired sessions go when a new one comes.
const MOST_DELETED: i64 = 10;

/// A customer who has just signed in on one device. This is the only time that the text can be seen, because only its fingerprint
/// is saved.
///
/// It cannot be turned into JSON, so no endpoint can save it as an answer by mistake.
pub struct Session {
    text: String,
    expires_at: SystemTime,
}

impl Session {
    /// The secret text. The client sends it like an access key. Never log or save it.
    pub fn reveal(&self) -> &str {
        &self.text
    }

    pub const fn expires_at(&self) -> SystemTime {
        self.expires_at
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Session(hidden)")
    }
}

pub(super) fn is_session(key: &str) -> bool {
    key.starts_with(START)
}

impl Tx {
    /// Signs a customer in. Only for code that has just checked who it is, and that holds a lock which
    /// [`end_sessions`](Self::end_sessions) also needs. Without the lock, a session with an old password could stay.
    pub async fn start_session(
        &mut self,
        customer: i64,
        keep: Duration,
    ) -> Result<Session, CommandError> {
        let sql = "DELETE FROM kernel.session WHERE id IN (
                 SELECT id FROM kernel.session WHERE expires_at < now()
                 ORDER BY expires_at LIMIT $1 FOR UPDATE SKIP LOCKED)";
        let old = sqlx::query(sql).bind(MOST_DELETED);
        old.execute(self.db()).await?;
        let text = random_text(START)?;
        let sql = "INSERT INTO kernel.session (customer_id, fingerprint, expires_at)
             VALUES ($1, $2, now() + make_interval(secs => $3))";
        let new = sqlx::query(sql).bind(customer).bind(fingerprint(&text));
        let new = new.bind(keep.as_secs_f64());
        new.execute(self.db()).await?;
        let expires_at = SystemTime::now() + keep;
        Ok(Session { text, expires_at })
    }

    /// Signs the caller out on this device. Does nothing for a caller who is not a customer.
    pub async fn end_session(&mut self) -> Result<(), CommandError> {
        if let Who::Customer { session, .. } = *self.caller().who() {
            let sql = "DELETE FROM kernel.session WHERE id = $1";
            sqlx::query(sql).bind(session).execute(self.db()).await?;
        }
        Ok(())
    }

    /// Signs a customer out on every device. It counts for every request that starts after the command.
    pub async fn end_sessions(&mut self, customer: i64) -> Result<(), CommandError> {
        let sql = "DELETE FROM kernel.session WHERE customer_id = $1";
        sqlx::query(sql).bind(customer).execute(self.db()).await?;
        Ok(())
    }
}

impl Database {
    /// The error is the same for a session that is unknown, expired or ended.
    pub(super) async fn customer_of(&self, text: &str) -> Result<Caller, CommandError> {
        let sql = "SELECT customer_id, id FROM kernel.session
             WHERE fingerprint = $1 AND expires_at > statement_timestamp()";
        let found: Option<(i64, i64)> = sqlx::query_as(sql)
            .bind(fingerprint(text))
            .fetch_optional(self.read())
            .await?;
        let (customer, session) = found.ok_or(CommandError::UnknownCaller)?;
        Ok(Caller::customer(customer, session))
    }
}
