//! Who is signed in, and the answers for the framework.

use std::time::{Duration, SystemTime};

use ecomminux_kernel::access::{Answering, SESSION_START, SessionOwner, Sessions};
use ecomminux_kernel::command::{CommandError, Tx};
use ecomminux_kernel::secret::{fingerprint, random_text};
use sqlx::PgConnection;
use sqlx::postgres::PgPool;

use crate::store;

/// How long a customer stays signed in on a device.
const KEEP: Duration = Duration::from_secs(90 * 24 * 60 * 60);

/// Gives the secret text and when it ends. Only its fingerprint is saved, so nobody can read the text again.
///
/// Only for code that has just checked who it is, and that holds the lock of the account. Without the lock, a session with
/// an old password could stay.
pub(crate) async fn open(tx: &mut Tx, customer: i64) -> Result<(String, SystemTime), CommandError> {
    store::delete_old_sessions(tx.db()).await?;
    let text = random_text(SESSION_START)?;
    store::add_session(tx.db(), customer, &fingerprint(&text), KEEP).await?;
    Ok((text, SystemTime::now() + KEEP))
}

pub(crate) struct Desk;

impl Sessions for Desk {
    fn owner_of<'a>(
        &'a self,
        db: &'a PgPool,
        text: &'a str,
    ) -> Answering<'a, Option<SessionOwner>> {
        Box::pin(async move { store::session_owner(db, &fingerprint(text)).await })
    }

    fn is_open<'a>(&'a self, db: &'a mut PgConnection, owner: SessionOwner) -> Answering<'a, bool> {
        Box::pin(store::is_open(db, owner))
    }
}
