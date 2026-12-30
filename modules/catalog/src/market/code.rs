use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How a client names a channel, such as `fr`. A type of its own, so that nobody mixes it up with an ID, because a code can be a number.
#[derive(
    Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, sqlx::Type,
)]
#[serde(transparent)]
#[sqlx(transparent)]
#[derive(JsonSchema)]
pub struct ChannelCode(String);

impl ChannelCode {
    /// Whether there is such a channel is checked where it is used.
    pub fn new(code: impl Into<String>) -> Self {
        Self(code.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The channel that every new shop has.
impl Default for ChannelCode {
    fn default() -> Self {
        Self::new("default")
    }
}

impl fmt::Display for ChannelCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
