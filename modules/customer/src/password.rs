//! Passwords, and the codes with which a customer chooses a new one.

use std::sync::LazyLock;

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use ecomminux_kernel::command::{CommandError, Problems};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;

/// Each one needs 19 MB of memory and a processor, and strangers can ask for it.
static AT_ONCE: Semaphore = Semaphore::const_new(4);

/// Fits no password that anybody can enter, because it is too short.
static NOBODY: LazyLock<Option<String>> = LazyLock::new(|| hash("").ok());

pub(crate) fn check_new(password: &str, problems: &mut Problems) {
    let valid = (8..=200).contains(&password.chars().count());
    problems.check(valid, "password", "invalid", "Enter 8 to 200 characters");
}

/// The default of the crate is what OWASP recommends: Argon2id with 19 MB and 2 rounds. The text has the settings and the salt.
fn hash(password: &str) -> Result<String, CommandError> {
    let hash = Argon2::default().hash_password(password.as_bytes());
    let hash = hash.map_err(|_| CommandError::internal("cannot make the hash of a password"))?;
    Ok(hash.to_string())
}

/// The work goes on when nobody waits for it any more, so it keeps its place until the end.
async fn slowly<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, CommandError> + Send + 'static,
) -> Result<T, CommandError> {
    let place = AT_ONCE.acquire().await;
    let place = place.map_err(|_| CommandError::internal("no more passwords are checked"))?;
    let work = tokio::task::spawn_blocking(move || {
        let _place = place;
        work()
    });
    work.await
        .map_err(|_| CommandError::internal("the check of a password has stopped"))?
}

/// Takes tens of milliseconds, so never call it in a command.
pub(crate) async fn protect(password: String) -> Result<String, CommandError> {
    slowly(move || hash(&password)).await
}

/// Without a saved hash, it takes as long and says no. Never call it in a command.
pub(crate) async fn fits(password: String, saved: Option<String>) -> Result<bool, CommandError> {
    slowly(move || {
        let is_known = saved.is_some();
        let saved = saved.as_ref().or(NOBODY.as_ref());
        let saved = saved.and_then(|saved| PasswordHash::new(saved).ok());
        let saved = saved.ok_or_else(|| CommandError::internal("a saved password is damaged"))?;
        let fits = Argon2::default().verify_password(password.as_bytes(), &saved);
        Ok(is_known && fits.is_ok())
    })
    .await
}

/// 32 random bytes as text, so that nobody can guess it.
pub(crate) fn new_code() -> Result<String, CommandError> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| CommandError::internal("the operating system gave no random bytes"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// What is saved of a code.
pub(crate) fn fingerprint(code: &str) -> Vec<u8> {
    Sha256::digest(code).to_vec()
}
