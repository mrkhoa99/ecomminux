//! Secret texts that prove who somebody is, such as an access key or a session. Only a fingerprint of them is saved.

use sha2::{Digest, Sha256};

use crate::command::CommandError;

/// `start` and 32 random bytes from the operating system, as hexadecimal text. The start helps tools that search for
/// leaked keys.
pub fn random_text(start: &str) -> Result<String, CommandError> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| CommandError::internal("the operating system gave no random bytes"))?;
    let mut text = start.to_owned();
    for byte in bytes {
        text += &format!("{byte:02x}");
    }
    Ok(text)
}

/// Only for a [`random_text`]. Nobody can guess 32 random bytes, so a slow password hash is not needed. A password needs one.
pub fn fingerprint(text: &str) -> Vec<u8> {
    Sha256::digest(text).to_vec()
}
