//! Checks one value.

use std::collections::HashSet;
use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Attribute, AttributeKind};

/// What a product or variant has for an attribute. Numbers and dates are text, such as `1.25` and
/// `2026-12-25`. A choice is its code.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum AttributeValue {
    YesNo(bool),
    Text(String),
    Choices(Vec<String>),
}

/// An exact number with up to 18 digits before the point and 10 after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Number(i128);

const DIGITS: usize = 18;
pub(super) const DECIMALS: u32 = 10;
const ONE: i128 = 10_i128.pow(DECIMALS);

impl FromStr for Number {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let (minus, digits) = match text.strip_prefix('-') {
            Some(digits) => (true, digits),
            None => (false, text),
        };
        let (whole, part) = match digits.split_once('.') {
            Some((_, "")) => return Err(()),
            Some((whole, part)) => (whole, part.trim_end_matches('0')),
            None => (digits, ""),
        };
        let is_number = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
        if whole.is_empty()
            || whole.trim_start_matches('0').len() > DIGITS
            || part.len() > DECIMALS as usize
            || !is_number(whole)
            || !is_number(part)
        {
            return Err(());
        }
        let whole: i128 = whole.parse().map_err(|_| ())?;
        let part: i128 = format!("{part:0<10}").parse().map_err(|_| ())?;
        let number = whole * ONE + part;
        Ok(Self(if minus { -number } else { number }))
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let number = self.0.unsigned_abs();
        let one = ONE.unsigned_abs();
        let part = format!("{:010}", number % one);
        let part = part.trim_end_matches('0');
        let point = if part.is_empty() { "" } else { "." };
        write!(f, "{sign}{}{point}{part}", number / one)
    }
}

impl Number {
    fn decimals(self) -> usize {
        let text = self.to_string();
        text.split_once('.').map_or(0, |(_, part)| part.len())
    }
}

impl AttributeKind {
    /// A value of this kind in the form in which it is saved, or `None` if it is wrong. It does not look at
    /// the other rules of the attribute, so a choice may not exist.
    pub fn usual_value(self, text: &str) -> Option<String> {
        match self {
            Self::Number => Some(text.parse::<Number>().ok()?.to_string()),
            Self::Date => is_date(text).then(|| text.to_owned()),
            Self::YesNo => matches!(text, "true" | "false").then(|| text.to_owned()),
            Self::Text | Self::Choice | Self::Choices => {
                (!text.is_empty()).then(|| text.to_owned())
            }
        }
    }
}

type Wrong = (&'static str, String);

/// The value as it is saved, or `None` if it is empty. An error has a code and a message.
pub(crate) fn check(attribute: &Attribute, value: &Value) -> Result<Option<AttributeValue>, Wrong> {
    if value.as_str().is_some_and(|text| text.trim().is_empty()) {
        return Ok(None);
    }
    let text = |message: &str| {
        let text = value.as_str().map(str::trim);
        text.ok_or_else(|| ("invalid", message.to_owned()))
    };
    let value = match attribute.kind {
        AttributeKind::Text => {
            let text = text("Enter a text")?;
            let most = attribute.max_length.unwrap_or_default();
            if text.chars().count() > most as usize {
                return Err(("too_long", format!("Enter at most {most} characters")));
            }
            if text.contains(|c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t')) {
                let message = "Control characters are not allowed";
                return Err(("invalid", message.to_owned()));
            }
            AttributeValue::Text(text.to_owned())
        }
        AttributeKind::Number => {
            let text = text("Send the number as text, such as \"1.25\"")?;
            AttributeValue::Text(number(attribute, text)?.to_string())
        }
        AttributeKind::Date => {
            let message = "Enter a date such as 2026-12-25";
            let text = text(message)?;
            if !is_date(text) {
                return Err(("invalid", message.to_owned()));
            }
            AttributeValue::Text(text.to_owned())
        }
        AttributeKind::YesNo => {
            let message = "Send true or false";
            let yes = value.as_bool();
            AttributeValue::YesNo(yes.ok_or_else(|| ("invalid", message.to_owned()))?)
        }
        AttributeKind::Choice => {
            let code = text("Send the code of a choice")?;
            if !attribute.has_choice(code) {
                return Err(unknown_choice());
            }
            AttributeValue::Text(code.to_owned())
        }
        AttributeKind::Choices => return choices(attribute, value),
    };
    Ok(Some(value))
}

fn unknown_choice() -> Wrong {
    let message = "This attribute does not have this choice";
    ("unknown", message.to_owned())
}

fn number(attribute: &Attribute, text: &str) -> Result<Number, Wrong> {
    let number: Number = text.parse().map_err(|()| {
        let message = "Enter a number with up to 18 digits, and up to 10 after the point";
        ("invalid", message.to_owned())
    })?;
    let decimals = attribute.decimals.unwrap_or(DECIMALS);
    if number.decimals() > decimals as usize {
        let message = format!("Enter at most {decimals} digits after the point");
        return Err(("invalid", message));
    }
    let limit = |limit: &Option<String>| limit.as_ref().and_then(|text| text.parse().ok());
    if let Some(min) = limit(&attribute.min).filter(|min| number < *min) {
        return Err(("too_small", format!("Enter {min} or more")));
    }
    if let Some(max) = limit(&attribute.max).filter(|max| number > *max) {
        return Err(("too_large", format!("Enter {max} or less")));
    }
    Ok(number)
}

/// Sorts the choices like the attribute does.
fn choices(attribute: &Attribute, value: &Value) -> Result<Option<AttributeValue>, Wrong> {
    let codes: Option<HashSet<&str>> = value
        .as_array()
        .and_then(|list| list.iter().map(Value::as_str).collect());
    let codes = codes.ok_or_else(|| ("invalid", "Send a list of codes".to_owned()))?;
    if value.as_array().map(Vec::len) != Some(codes.len()) {
        return Err(("invalid", "Name each choice once".to_owned()));
    }
    if !codes.iter().all(|code| attribute.has_choice(code)) {
        return Err(unknown_choice());
    }
    let sorted = attribute.choices.iter().map(|choice| &choice.code);
    let sorted: Vec<_> = sorted
        .filter(|code| codes.contains(code.as_str()))
        .cloned()
        .collect();
    Ok(Some(sorted)
        .filter(|codes| !codes.is_empty())
        .map(AttributeValue::Choices))
}

/// `YYYY-MM-DD`, with a day that exists.
fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    let has_form = bytes.len() == 10
        && bytes.iter().enumerate().all(|(place, byte)| match place {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        });
    if !has_form {
        return false;
    }
    let part = |from, to| text[from..to].parse::<u32>().unwrap_or(0);
    let (year, month, day) = (part(0, 4), part(5, 7), part(8, 10));
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 if is_leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    year > 0 && (1..=days).contains(&day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_exact() {
        let most = "999999999999999999.9999999999";
        for (text, shown) in [
            ("0", "0"),
            ("-0", "0"),
            ("-0.0", "0"),
            ("007", "7"),
            ("1.50", "1.5"),
            ("-0.05", "-0.05"),
            ("0.0000000001", "0.0000000001"),
            ("0.10000000000000", "0.1"),
            (most, most),
        ] {
            assert_eq!(text.parse::<Number>().unwrap().to_string(), shown);
        }
        for wrong in [
            "",
            "-",
            ".",
            "1.",
            ".5",
            "+1",
            "1e3",
            "1,5",
            "--1",
            "1.-5",
            "1 000",
            "NaN",
            "٣",
            "1000000000000000000",
            "0.00000000001",
        ] {
            assert!(wrong.parse::<Number>().is_err(), "{wrong}");
        }
        let sorted = ["-10", "-9.5", "-0.1", "0", "0.09", "0.1", "9", "10"];
        let sorted = sorted.map(|text| text.parse::<Number>().unwrap());
        assert!(sorted.is_sorted());
    }

    #[test]
    fn a_date_must_exist() {
        for date in [
            "2026-12-25",
            "2024-02-29",
            "2000-02-29",
            "0001-01-01",
            "9999-12-31",
        ] {
            assert!(is_date(date), "{date}");
        }
        for wrong in [
            "2026-02-29",
            "1900-02-29",
            "2026-04-31",
            "2026-13-01",
            "2026-00-01",
            "2026-01-00",
            "0000-01-01",
            "2026-1-01",
            "26-01-01",
            "2026/01/01",
            "2026-01-01T",
            "２026-01-0",
        ] {
            assert!(!is_date(wrong), "{wrong}");
        }
    }
}
