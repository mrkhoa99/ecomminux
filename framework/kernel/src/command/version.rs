use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::CommandError;

/// Goes up by one with each edit of a record. The column is `version bigint NOT NULL DEFAULT 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, JsonSchema)]
#[serde(transparent)]
#[sqlx(transparent)]
pub struct Version(i64);

impl Version {
    pub const fn new(number: i64) -> Self {
        Self(number)
    }

    pub const fn number(self) -> i64 {
        self.0
    }

    /// Compares the version that the caller read with the one in the locked row. Returns the version
    /// to save, or a conflict if someone else saved first.
    pub fn check(self, current: Self) -> Result<Self, CommandError> {
        if self == current {
            Ok(Self(self.0 + 1))
        } else {
            Err(CommandError::Conflict("the record has changed"))
        }
    }
}
