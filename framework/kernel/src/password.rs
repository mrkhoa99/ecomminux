//! Checks passwords of people. A secret text that the platform has made needs only a [`fingerprint`](crate::secret::fingerprint).

use std::sync::{Arc, LazyLock};

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use tokio::sync::Semaphore;

use crate::command::CommandError;

/// Each one needs 19 MB of memory and a processor, and strangers can ask for it.
const AT_ONCE: usize = 4;

/// Fits no password that anybody can enter, because it is too short.
static NOBODY: LazyLock<Option<String>> = LazyLock::new(|| hash("").ok());

/// Does 4 checks at the same time, and lets the others wait. Each kind of account has its own one, so that many sign-ins of
/// shoppers do not keep the staff out:
///
/// ```
/// use std::sync::LazyLock;
/// use ecomminux_kernel::password::Passwords;
///
/// static PASSWORDS: LazyLock<Passwords> = LazyLock::new(Passwords::default);
/// ```
pub struct Passwords(Arc<Semaphore>);

impl Default for Passwords {
    fn default() -> Self {
        Self(Arc::new(Semaphore::new(AT_ONCE)))
    }
}

impl Passwords {
    /// The text to save. It takes tens of milliseconds, so never call it in a command.
    pub async fn protect(&self, password: String) -> Result<String, CommandError> {
        self.slowly(move || hash(&password)).await
    }

    /// Without a saved text, it takes as long and says no. Never call it in a command.
    pub async fn fits(
        &self,
        password: String,
        saved: Option<String>,
    ) -> Result<bool, CommandError> {
        self.slowly(move || {
            let is_known = saved.is_some();
            let saved = saved.as_ref().or(NOBODY.as_ref());
            let saved = saved.and_then(|saved| PasswordHash::new(saved).ok());
            let saved =
                saved.ok_or_else(|| CommandError::internal("a saved password is damaged"))?;
            let fits = Argon2::default().verify_password(password.as_bytes(), &saved);
            Ok(is_known && fits.is_ok())
        })
        .await
    }

    /// The work goes on when nobody waits for it any more, so it keeps its place until the end.
    async fn slowly<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> Result<T, CommandError> + Send + 'static,
    ) -> Result<T, CommandError> {
        let place = Arc::clone(&self.0).acquire_owned().await;
        let place = place.map_err(|_| CommandError::internal("no more passwords are checked"))?;
        let work = tokio::task::spawn_blocking(move || {
            let _place = place;
            work()
        });
        work.await
            .map_err(|_| CommandError::internal("the check of a password has stopped"))?
    }
}

/// The default of the crate is what OWASP recommends: Argon2id with 19 MB and 2 rounds. The text has the settings and the salt.
fn hash(password: &str) -> Result<String, CommandError> {
    let hash = Argon2::default().hash_password(password.as_bytes());
    let hash = hash.map_err(|_| CommandError::internal("cannot make the hash of a password"))?;
    Ok(hash.to_string())
}
