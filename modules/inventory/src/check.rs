//! The rules for locations and levels. No database here.

use std::time::{Duration, UNIX_EPOCH};

use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::Problems;

/// The highest level, and the largest change.
pub(crate) const MOST: i64 = 1_000_000_000;

const MOST_PROBLEMS: usize = 20;

const LONGEST_CODE: usize = 40;
const LONGEST_NAME: usize = 100;
const LONGEST_NOTE: usize = 200;

/// `moment` is in microseconds since 1970.
pub(crate) fn time(moment: i64) -> Time {
    Time(UNIX_EPOCH + Duration::from_micros(moment.unsigned_abs()))
}

/// Collects problems, up to a limit.
#[derive(Default)]
pub(crate) struct Found(Problems);

impl Found {
    pub(crate) fn add(&mut self, field: impl Into<String>, code: &'static str, message: &str) {
        if self.0.iter().count() < MOST_PROBLEMS {
            self.0.add(field, code, message);
        }
    }

    pub(crate) fn into_problems(self) -> Problems {
        self.0
    }

    pub(crate) fn code(&mut self, code: &str) {
        let is_known = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        if !(1..=LONGEST_CODE).contains(&code.len()) || !code.chars().all(is_known) {
            let message = "Enter 1 to 40 small letters, digits and _";
            self.add("code", "invalid", message);
        }
    }

    /// Gives the name as it is saved.
    pub(crate) fn name<'a>(&mut self, name: &'a str) -> &'a str {
        let name = name.trim();
        if name.is_empty() {
            self.add("name", "required", "Enter a name");
        } else if name.chars().count() > LONGEST_NAME {
            self.add("name", "too_long", "Enter at most 100 characters");
        } else if name.chars().any(char::is_control) {
            self.add("name", "invalid", "Enter one line of text");
        }
        name
    }

    /// Gives the note as it is saved.
    pub(crate) fn note<'a>(&mut self, note: Option<&'a str>) -> Option<&'a str> {
        let note = note.map(str::trim).filter(|note| !note.is_empty())?;
        if note.chars().count() > LONGEST_NOTE {
            self.add("note", "too_long", "Enter at most 200 characters");
        }
        Some(note)
    }

    pub(crate) fn quantity(&mut self, field: String, quantity: i32) {
        if !(0..=MOST).contains(&i64::from(quantity)) {
            self.add(field, "invalid", "Enter 0 to 1000000000");
        }
    }
}
