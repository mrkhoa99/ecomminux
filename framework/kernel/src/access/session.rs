use sqlx::PgConnection;
use sqlx::postgres::PgPool;
use tokio::time::timeout;

use super::check::CHECK_WITHIN;
use super::{Answering, Caller};
use crate::command::{CommandError, Database, Temporary};

/// The text of each session begins with it, and no access key does. So one look says whom to ask, and [`Sessions`] never sees
/// the key of an app.
pub const SESSION_START: &str = "ecomminux_customer_";

/// A customer who has signed in on one device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionOwner {
    pub customer: i64,
    /// The ID of the session.
    pub session: i64,
}

/// Knows which customers are signed in. A project has one at most, see [`Module::sessions`](crate::Module::sessions). Without
/// one, every session is refused, and visitors can still shop.
///
/// It says only who somebody is. A customer never has a permission, and the framework decides that. An error always means
/// "refused".
pub trait Sessions: Send + Sync + 'static {
    /// `text` is the secret text, and begins with [`SESSION_START`]. Gives nothing for a session that is unknown, expired or
    /// ended.
    fn owner_of<'a>(&'a self, db: &'a PgPool, text: &'a str)
    -> Answering<'a, Option<SessionOwner>>;

    /// Is the customer still signed in? Runs before each command of a customer, in its transaction. It must not change
    /// anything or call another service, and it must not remember an answer: a session that has ended counts at once. It may take a lock that lasts
    /// until the end of the command.
    fn is_open<'a>(&'a self, db: &'a mut PgConnection, owner: SessionOwner) -> Answering<'a, bool>;
}

pub(super) fn is_session(key: &str) -> bool {
    key.starts_with(SESSION_START)
}

impl Database {
    /// The error is the same for a session that is unknown, expired or ended.
    pub(super) async fn customer_of(&self, text: &str) -> Result<Caller, CommandError> {
        let sessions = self.sessions().ok_or(CommandError::UnknownCaller)?;
        let found = timeout(CHECK_WITHIN, sessions.owner_of(self.read(), text)).await;
        let found = found.map_err(|_| CommandError::Temporary(Temporary::TimeLimit))??;
        let owner = found.ok_or(CommandError::UnknownCaller)?;
        Ok(Caller::customer(owner.customer, owner.session))
    }
}
