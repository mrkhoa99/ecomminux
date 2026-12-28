use std::fmt;

use sha2::{Digest, Sha256};

use super::{Access, Caller, session};
use super::{CHECK_WITHIN, check};
use crate::command::{CommandError, Database};

/// Helps tools that search for leaked keys.
pub(super) const START: &str = "ecomminux_";

/// A new access key. This is the only time that it can be seen, because only its fingerprint is saved.
///
/// It cannot be turned into JSON, so [`Database::execute_once`] refuses to save it as an answer:
///
/// ```compile_fail
/// fn can_be_saved<T: serde::Serialize>() {}
/// can_be_saved::<ecomminux_kernel::access::AccessKey>();
/// ```
pub struct AccessKey {
    id: i64,
    text: String,
}

impl AccessKey {
    pub(super) const fn new(id: i64, text: String) -> Self {
        Self { id, text }
    }

    /// For [`CancelKey`](super::CancelKey). It is not secret.
    pub const fn id(&self) -> i64 {
        self.id
    }

    /// The secret text. Show it once, and never log or save it.
    pub fn reveal(&self) -> &str {
        &self.text
    }
}

impl fmt::Debug for AccessKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AccessKey({}, hidden)", self.id)
    }
}

/// The start and 32 random bytes from the operating system, as hexadecimal text.
pub(super) fn random_text(start: &str) -> Result<String, CommandError> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| CommandError::internal("the operating system gave no random bytes"))?;
    let mut text = start.to_owned();
    for byte in bytes {
        text += &format!("{byte:02x}");
    }
    Ok(text)
}

/// Nobody can guess 32 random bytes, so a slow password hash is not needed.
pub(super) fn fingerprint(text: &str) -> Vec<u8> {
    Sha256::digest(text).to_vec()
}

impl Database {
    /// The app or agent that an access key belongs to, or the customer of a [`Session`](super::Session). The error is the same
    /// for a key that is unknown, expired or cancelled.
    pub async fn caller_of(&self, key: &str) -> Result<Caller, CommandError> {
        if session::is_session(key) {
            return self.customer_of(key).await;
        }
        let found: Option<(i64, i64, bool)> = sqlx::query_as(
            "SELECT c.id, k.id, c.kind = 'agent'
             FROM kernel.access_key k JOIN kernel.caller c ON c.id = k.caller_id
             WHERE k.fingerprint = $1",
        )
        .bind(fingerprint(key))
        .fetch_optional(self.read())
        .await?;
        let Some((id, key, is_agent)) = found else {
            tracing::warn!("an unknown access key was used");
            return Err(CommandError::UnknownCaller);
        };
        let caller = if is_agent {
            Caller::agent(id, key)
        } else {
            Caller::app(id, key)
        };
        // The same rules as for a command, so that they are written only once.
        let known = check(self.read(), &caller, Access::Public, "a key", CHECK_WITHIN).await;
        if known == Err(CommandError::UnknownCaller) {
            // The audit record has only commands, so this is the only trace.
            let caller = caller.to_string();
            tracing::warn!(caller, key, "an access key that no longer works was used");
        }
        known.map(|()| caller)
    }
}
