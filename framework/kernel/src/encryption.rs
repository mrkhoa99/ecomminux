//! Encrypts what a module must save but nobody may read, such as a password for another company. The keys are only in the
//! environment, so a backup of the database is not enough to decrypt it. A module gets an [`Encryption`] from
//! [`Database::encryption`](crate::command::Database::encryption) or [`Tx::encryption`](crate::command::Tx::encryption).

use std::fmt;

use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use sha2::{Digest, Sha256};

use crate::command::CommandError;

/// The variable with the keys, separated by commas. The first one encrypts, and each one can decrypt.
pub(crate) const KEYS_VARIABLE: &str = "ECOMMINUX_ENCRYPTION_KEYS";

/// If the way to encrypt changes one day, this number does too.
const FORMAT: u8 = 1;
const ID_LENGTH: usize = 8;
const START: usize = 1 + ID_LENGTH + NONCE_LEN;

const NO_KEY: CommandError =
    CommandError::Conflict("the operator must set ECOMMINUX_ENCRYPTION_KEYS first");
const UNKNOWN_KEY: CommandError = CommandError::Conflict(
    "a saved secret is damaged, or its key is not in ECOMMINUX_ENCRYPTION_KEYS any more",
);

/// Has no value in it, because it is printed.
#[derive(Debug, thiserror::Error)]
#[error(
    "ECOMMINUX_ENCRYPTION_KEYS is not valid. Expected keys from the command new-key, separated by commas"
)]
pub(crate) struct InvalidKeys;

struct Key {
    /// Says which key a value needs. Nobody can get from it to the key.
    id: [u8; ID_LENGTH],
    key: LessSafeKey,
}

/// Encrypts with the first key, and decrypts with each one.
#[derive(Default)]
pub struct Encryption(Vec<Key>);

/// Only how many keys there are.
impl fmt::Debug for Encryption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Encryption({} keys)", self.0.len())
    }
}

/// A new key, as text for the variable.
pub fn new_key() -> Result<String, CommandError> {
    let bytes = random::<32>()?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn random<const N: usize>() -> Result<[u8; N], CommandError> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes)
        .map_err(|_| CommandError::internal("the operating system gave no random bytes"))?;
    Ok(bytes)
}

fn read_key(text: &str) -> Option<Key> {
    let digits: Option<Vec<u8>> = text
        .chars()
        .map(|c| c.to_digit(16).and_then(|digit| u8::try_from(digit).ok()))
        .collect();
    let digits = digits.filter(|digits| digits.len() == 64)?;
    let bytes: Vec<u8> = digits.chunks(2).map(|two| two[0] * 16 + two[1]).collect();
    let key = UnboundKey::new(&CHACHA20_POLY1305, &bytes).ok()?;
    let mark = Sha256::new()
        .chain_update("ecomminux encryption key")
        .chain_update(&bytes)
        .finalize();
    let mut id = [0; ID_LENGTH];
    id.copy_from_slice(&mark[..ID_LENGTH]);
    Some(Key {
        id,
        key: LessSafeKey::new(key),
    })
}

/// The purpose is part of it, so nobody can move an encrypted value to another place and use it there.
fn bound_to(purpose: &str) -> Aad<Vec<u8>> {
    Aad::from([&[FORMAT], purpose.as_bytes()].concat())
}

impl Encryption {
    pub(crate) fn read(text: &str) -> Result<Self, InvalidKeys> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        let keys = text.split(',').map(|one| read_key(one.trim()));
        keys.collect::<Option<_>>().map(Self).ok_or(InvalidKeys)
    }

    /// `purpose` says what it is, such as `setting.value:email.password`. The same one is needed to decrypt it. Without a key, the
    /// error tells people which variable is missing.
    pub fn encrypt(&self, purpose: &str, secret: &str) -> Result<Vec<u8>, CommandError> {
        let first = self.0.first().ok_or(NO_KEY)?;
        let nonce = random::<NONCE_LEN>()?;
        let mut text = secret.as_bytes().to_vec();
        first
            .key
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                bound_to(purpose),
                &mut text,
            )
            .map_err(|_| CommandError::internal("a secret could not be encrypted"))?;
        Ok([&[FORMAT], &first.id[..], &nonce, &text].concat())
    }

    /// The error does not say whether the key, the purpose or the bytes are wrong.
    pub fn decrypt(&self, purpose: &str, sealed: &[u8]) -> Result<String, CommandError> {
        self.try_decrypt(purpose, sealed).ok_or(UNKNOWN_KEY)
    }

    fn try_decrypt(&self, purpose: &str, sealed: &[u8]) -> Option<String> {
        let (start, text) = sealed.split_at_checked(START)?;
        let (id, nonce) = start.strip_prefix(&[FORMAT])?.split_at(ID_LENGTH);
        let key = &self.0.iter().find(|key| key.id == id)?.key;
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let mut text = text.to_vec();
        let secret = key
            .open_in_place(nonce, bound_to(purpose), &mut text)
            .ok()?;
        String::from_utf8(secret.to_vec()).ok()
    }

    /// Has the first key encrypted it?
    pub fn is_newest(&self, sealed: &[u8]) -> bool {
        let id = sealed.get(1..=ID_LENGTH);
        self.0.first().is_some_and(|key| id == Some(&key.id[..]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_right_key_and_purpose_decrypt() {
        let (old, new) = (new_key().unwrap(), new_key().unwrap());
        let before = Encryption::read(&old).unwrap();
        let sealed = before.encrypt("password", "abc").unwrap();
        assert_eq!(before.decrypt("password", &sealed).unwrap(), "abc");
        assert!(before.decrypt("other", &sealed).is_err());
        // The same secret never looks the same.
        assert_ne!(before.encrypt("password", "abc").unwrap(), sealed);
        for place in 0..sealed.len() {
            let mut damaged = sealed.clone();
            damaged[place] ^= 1;
            assert!(before.decrypt("password", &damaged).is_err(), "{place}");
            assert!(before.decrypt("password", &sealed[..place]).is_err());
        }

        let both = Encryption::read(&format!("{new}, {old}")).unwrap();
        assert_eq!(both.decrypt("password", &sealed).unwrap(), "abc");
        assert!(before.is_newest(&sealed) && !both.is_newest(&sealed));
        let again = both.encrypt("password", "abc").unwrap();
        assert!(before.decrypt("password", &again).is_err());
        let after = Encryption::read(&new).unwrap();
        assert_eq!(after.decrypt("password", &again).unwrap(), "abc");
        assert!(after.decrypt("password", &sealed).is_err());
    }

    #[test]
    fn wrong_keys_are_refused() {
        let key = new_key().unwrap();
        let wrong = [
            &key[1..],
            &format!("{key},"),
            &format!("{key}0"),
            &"é".repeat(32),
            "a-wrong-key",
        ];
        for wrong in wrong {
            let error = Encryption::read(wrong).err().unwrap();
            assert!(!error.to_string().contains(wrong));
        }
        assert!(
            Encryption::read(" ")
                .unwrap()
                .encrypt("password", "abc")
                .is_err()
        );
    }
}
