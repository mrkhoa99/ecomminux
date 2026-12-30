//! Passwords, and the codes with which a customer chooses a new one.

use std::sync::LazyLock;

use ecomminux_kernel::command::{CommandError, Problems};
use ecomminux_kernel::password::Passwords;
pub(crate) use ecomminux_kernel::secret::fingerprint;
use ecomminux_kernel::secret::random_text;

pub(crate) static PASSWORDS: LazyLock<Passwords> = LazyLock::new(Passwords::default);

pub(crate) fn check_new(field: &str, password: &str, problems: &mut Problems) {
    let valid = (8..=200).contains(&password.chars().count());
    problems.check(valid, field, "invalid", "Enter 8 to 200 characters");
}

/// 32 random bytes as text, so that nobody can guess it.
pub(crate) fn new_code() -> Result<String, CommandError> {
    random_text("")
}
