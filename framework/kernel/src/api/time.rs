use std::time::SystemTime;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// A time in the input or the answer of an endpoint. It is text in UTC, such as
/// `2026-12-20T14:05:00Z`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time(pub SystemTime);

impl Serialize for Time {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let whole = humantime::format_rfc3339_seconds(self.0).to_string();
        let text = match humantime::parse_rfc3339(&whole) {
            Ok(time) if time == self.0 => whole,
            _ => humantime::format_rfc3339_micros(self.0).to_string(),
        };
        serializer.serialize_str(&text)
    }
}

impl<'de> Deserialize<'de> for Time {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let time = humantime::parse_rfc3339(&text);
        time.map(Self)
            .map_err(|_| de::Error::custom("expected a time in UTC"))
    }
}
