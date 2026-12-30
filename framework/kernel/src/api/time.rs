use std::borrow::Cow;
use std::time::SystemTime;

use jiff::{Timestamp, tz};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use sqlx::encode::IsNull;
use sqlx::error::BoxDynError;
use sqlx::postgres::{PgArgumentBuffer, PgTypeInfo, PgValueRef, Postgres};

/// A time in the input or the answer of an endpoint. It is text in UTC, such as
/// `2026-12-20T14:05:00Z`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time(pub SystemTime);

impl Time {
    /// What a person in this time zone sees. Every module that shows a time of an order or of what belongs to it uses this, so the
    /// same moment never has two dates. Without a part of a second, which is cut off and not rounded.
    pub fn local(self, zone: &TimeZone) -> LocalTime {
        // Only a time after the year 9999 does not fit.
        let moment = Timestamp::try_from(self.0).unwrap_or(Timestamp::MAX);
        let local = moment.to_zoned_datetime(zone.0.clone());
        LocalTime(local.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string())
    }
}

/// Only for showing, such as `2026-12-31T00:30:00+01:00`. For everything else, use [`Time`]. It comes from [`Time::local`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct LocalTime(String);

impl LocalTime {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Such as `2026-12-31`. A later day is also a later text.
    pub fn day(&self) -> &str {
        self.0.split('T').next().unwrap_or_default()
    }
}

/// A time zone of the IANA list, such as `Europe/Paris`. It knows when the clock changes. The default is UTC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeZone(tz::TimeZone);

impl Default for TimeZone {
    fn default() -> Self {
        Self(tz::TimeZone::UTC)
    }
}

impl TimeZone {
    /// `None` if there is no such time zone. Capital letters do not matter.
    pub fn find(name: &str) -> Option<Self> {
        let found = tz::TimeZone::get(name).ok()?;
        Some(Self(found)).filter(|zone| !zone.0.is_unknown())
    }

    pub fn name(&self) -> &str {
        self.0.iana_name().unwrap_or("UTC")
    }
}

impl JsonSchema for TimeZone {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> Cow<'static, str> {
        "TimeZone".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({"type": "string", "description": "A time zone, such as `Europe/Paris`"})
    }
}

impl JsonSchema for Time {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> Cow<'static, str> {
        "Time".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({"type": "string", "format": "date-time", "description": "In UTC, such as `2026-12-31T23:30:00Z`"})
    }
}

impl Serialize for TimeZone {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for TimeZone {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Self::find(&name).ok_or_else(|| de::Error::custom("expected a time zone"))
    }
}

impl sqlx::Type<Postgres> for TimeZone {
    fn type_info() -> PgTypeInfo {
        <str as sqlx::Type<Postgres>>::type_info()
    }
    fn compatible(ty: &PgTypeInfo) -> bool {
        <str as sqlx::Type<Postgres>>::compatible(ty)
    }
}

impl sqlx::Encode<'_, Postgres> for TimeZone {
    fn encode_by_ref(&self, buffer: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        <&str as sqlx::Encode<Postgres>>::encode(self.name(), buffer)
    }
}

impl sqlx::Decode<'_, Postgres> for TimeZone {
    fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
        let name = <&str as sqlx::Decode<Postgres>>::decode(value)?;
        Self::find(name).ok_or_else(|| format!("an unknown time zone: {name}").into())
    }
}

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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

    use super::*;

    fn local(utc: &str, zone: &str) -> String {
        let time = Time(humantime::parse_rfc3339(utc).unwrap());
        time.local(&TimeZone::find(zone).unwrap()).0
    }

    #[test]
    fn the_day_can_be_another_one() {
        for (utc, zone, shown) in [
            (
                "2026-12-30T23:30:00Z",
                "Europe/Paris",
                "2026-12-31T00:30:00+01:00",
            ),
            (
                "2026-12-31T23:30:00Z",
                "Asia/Tokyo",
                "2027-01-01T08:30:00+09:00",
            ),
            (
                "2027-01-01T03:00:00Z",
                "America/New_York",
                "2026-12-31T22:00:00-05:00",
            ),
            (
                "2026-06-30T20:00:00Z",
                "Asia/Kolkata",
                "2026-07-01T01:30:00+05:30",
            ),
            // Just before and after the clock changes, in spring and in autumn.
            (
                "2026-03-29T00:59:59Z",
                "Europe/Paris",
                "2026-03-29T01:59:59+01:00",
            ),
            (
                "2026-03-29T01:00:00Z",
                "Europe/Paris",
                "2026-03-29T03:00:00+02:00",
            ),
            (
                "2026-10-25T00:30:00Z",
                "Europe/Paris",
                "2026-10-25T02:30:00+02:00",
            ),
            (
                "2026-10-25T01:30:00Z",
                "Europe/Paris",
                "2026-10-25T02:30:00+01:00",
            ),
            // Also years from now, for which the list has only a rule.
            (
                "2060-07-01T12:00:00Z",
                "Europe/Paris",
                "2060-07-01T14:00:00+02:00",
            ),
            // Rounding would make it the next day.
            (
                "2026-12-31T22:59:59.999999Z",
                "Europe/Paris",
                "2026-12-31T23:59:59+01:00",
            ),
            ("2026-12-31T23:59:59Z", "UTC", "2026-12-31T23:59:59+00:00"),
        ] {
            assert_eq!(local(utc, zone), shown);
        }
    }

    #[test]
    fn a_time_zone_has_one_name() {
        assert_eq!(
            TimeZone::find("europe/paris").unwrap().name(),
            "Europe/Paris"
        );
        assert_eq!(TimeZone::default().name(), "UTC");
        assert_eq!(TimeZone::find("UTC"), Some(TimeZone::default()));
        for wrong in [
            "",
            "Paris",
            "Europe/Atlantis",
            "+01:00",
            "Etc/Unknown",
            "../Paris",
        ] {
            assert_eq!(TimeZone::find(wrong), None, "{wrong}");
        }
        let json = serde_json::to_string(&TimeZone::find("Asia/Tokyo")).unwrap();
        assert_eq!(json, "\"Asia/Tokyo\"");
        assert!(serde_json::from_str::<TimeZone>("\"Atlantis\"").is_err());
    }
}
