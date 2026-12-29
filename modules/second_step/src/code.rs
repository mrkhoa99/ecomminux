//! The codes of an app on a phone, as in RFC 6238 and RFC 4226.

use std::time::{SystemTime, UNIX_EPOCH};

use ecomminux_kernel::command::CommandError;
use ring::hmac::{HMAC_SHA1_FOR_LEGACY_USE_ONLY, Key, sign};

const SECONDS: u64 = 30;
/// As long as the result of SHA-1, which the standard recommends.
const SECRET_BYTES: usize = 20;
/// Nobody can guess 80 random bits, and people can still type them.
const SPARE_BYTES: usize = 10;
const LETTERS: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// The number of the current 30 seconds.
pub(crate) fn current_step() -> Result<i64, CommandError> {
    let wrong = || CommandError::internal("the clock of the server is wrong");
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let step = now.map_err(|_| wrong())?.as_secs() / SECONDS;
    i64::try_from(step).map_err(|_| wrong())
}

fn code_at(secret: &[u8], step: i64) -> String {
    let key = Key::new(HMAC_SHA1_FOR_LEGACY_USE_ONLY, secret);
    let hash = sign(&key, &step.to_be_bytes());
    let hash = hash.as_ref();
    // The last 4 bits say where the number begins.
    let start = usize::from(hash[hash.len() - 1] & 15);
    let number = hash[start..start + 4]
        .iter()
        .fold(0_u32, |number, &byte| number << 8 | u32::from(byte));
    format!("{:06}", (number & 0x7fff_ffff) % 1_000_000)
}

/// Which 30 seconds after `last` the code belongs to. A phone can be half a minute early or late.
pub(crate) fn step_of(secret: &str, code: &str, now: i64, last: i64) -> Option<i64> {
    let secret = from_letters(secret)?;
    (now - 1..=now + 1).find(|&step| step > last && code_at(&secret, step) == code)
}

/// Without what people and apps put between the letters.
pub(crate) fn clean(answer: &str) -> String {
    let is_between = |letter: &char| letter.is_whitespace() || *letter == '-';
    let answer = answer.chars().filter(|letter| !is_between(letter));
    answer.collect::<String>().to_uppercase()
}

pub(crate) fn is_from_app(clean: &str) -> bool {
    clean.len() == 6 && clean.bytes().all(|byte| byte.is_ascii_digit())
}

fn random<const N: usize>() -> Result<[u8; N], CommandError> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes)
        .map_err(|_| CommandError::internal("the operating system gave no random bytes"))?;
    Ok(bytes)
}

/// As people type it into the app.
pub(crate) fn new_secret() -> Result<String, CommandError> {
    Ok(to_letters(&random::<SECRET_BYTES>()?))
}

/// Such as `ABCD-EFGH-IJKL-MNOP`.
pub(crate) fn new_spare() -> Result<String, CommandError> {
    let text = to_letters(&random::<SPARE_BYTES>()?);
    let parts = (0..text.len()).step_by(4).map(|at| &text[at..at + 4]);
    Ok(parts.collect::<Vec<_>>().join("-"))
}

/// Base32 (RFC 4648). The length must be a multiple of 5 bytes, so that nothing is left.
fn to_letters(bytes: &[u8]) -> String {
    let mut text = String::new();
    for five in bytes.chunks(5) {
        let number = five
            .iter()
            .fold(0_u64, |all, &byte| all << 8 | u64::from(byte));
        for at in (0..8).rev() {
            let letter = usize::try_from(number >> (at * 5) & 31).unwrap_or_default();
            text.push(char::from(LETTERS[letter]));
        }
    }
    text
}

fn from_letters(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for eight in text.as_bytes().chunks(8) {
        let mut number = 0_u64;
        for letter in eight {
            let value = LETTERS.iter().position(|one| one == letter)?;
            number = number << 5 | u64::try_from(value).ok()?;
        }
        bytes.extend_from_slice(&number.to_be_bytes()[3..]);
    }
    Some(bytes)
}

/// What the picture for the phone says. Apps read it as an address.
pub(crate) fn url(shop: &str, email: &str, secret: &str) -> String {
    let (shop, email) = (escape(shop), escape(email));
    format!("otpauth://totp/{shop}:{email}?secret={secret}&issuer={shop}")
}

fn escape(text: &str) -> String {
    let mut escaped = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            escaped.push(char::from(byte));
        } else {
            escaped += &format!("%{byte:02X}");
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "12345678901234567890", the secret of the examples in both standards.
    const EXAMPLE: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    #[test]
    fn the_codes_are_those_of_the_standard() {
        let secret = from_letters(EXAMPLE).unwrap();
        assert_eq!(secret, b"12345678901234567890");
        assert_eq!(to_letters(&secret), EXAMPLE);
        // RFC 6238 has 8 digits. The last 6 are the same.
        for (seconds, code) in [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (1_111_111_111, "050471"),
            (1_234_567_890, "005924"),
            (2_000_000_000, "279037"),
            (20_000_000_000, "353130"),
        ] {
            assert_eq!(code_at(&secret, seconds / 30), code);
        }
        // RFC 4226.
        let codes: Vec<_> = (0..4).map(|step| code_at(&secret, step)).collect();
        assert_eq!(codes, ["755224", "287082", "359152", "969429"]);
    }

    #[test]
    fn a_code_counts_for_90_seconds_and_once() {
        let find = |code, now, last| step_of(EXAMPLE, code, now, last);
        assert_eq!(find("287082", 0, -1), Some(1));
        assert_eq!(find("287082", 1, 0), Some(1));
        assert_eq!(find("287082", 2, 0), Some(1));
        assert_eq!(find("287082", 3, 0), None);
        assert_eq!(find("287082", 1, 1), None);
        assert_eq!(find("287082", 1, 2), None);
        assert_eq!(find("287083", 1, 0), None);
    }

    #[test]
    fn people_can_type_a_code_in_their_own_way() {
        assert_eq!(clean(" 123 456 "), "123456");
        assert_eq!(clean("abcd-efgh IJKL"), "ABCDEFGHIJKL");
        assert!(is_from_app("012345") && !is_from_app("12345") && !is_from_app("ABCDEF"));
        assert!(!is_from_app("١٢٣"));
        let spare = new_spare().unwrap();
        assert_eq!((spare.len(), clean(&spare).len()), (19, 16));
        assert_ne!(spare, new_spare().unwrap());
        assert_eq!(new_secret().unwrap().len(), 32);
    }

    #[test]
    fn a_name_cannot_change_the_address_for_the_phone() {
        assert_eq!(
            url("Tea & Co?", "a+b@example.com", "ABC"),
            "otpauth://totp/Tea%20%26%20Co%3F:a%2Bb%40example.com?secret=ABC&issuer=Tea%20%26%20Co%3F"
        );
    }
}
