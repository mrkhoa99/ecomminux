//! Exact decimal text. A value is a whole number of units of 10^-`decimals`.

use super::MoneyError;

/// Accepts an optional `-`, digits, and at most `decimals` digits after a point. Nothing else.
pub(super) fn parse(text: &str, decimals: u8) -> Result<i64, MoneyError> {
    let (negative, number) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, fraction) = match number.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (number, None),
    };
    let is_digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if !is_digits(whole) || !fraction.is_none_or(is_digits) {
        return Err(MoneyError::InvalidNumber);
    }
    let fraction = fraction.unwrap_or("");
    if fraction.len() > usize::from(decimals) {
        return Err(MoneyError::TooManyDecimals { allowed: decimals });
    }
    let zeros = std::iter::repeat_n(b'0', usize::from(decimals) - fraction.len());
    let mut value: i64 = 0;
    for digit in whole.bytes().chain(fraction.bytes()).chain(zeros) {
        let digit = i64::from(digit - b'0');
        // Counts downwards for negative numbers, because the lowest i64 has no positive twin.
        value = value
            .checked_mul(10)
            .and_then(|v| v.checked_add(if negative { -digit } else { digit }))
            .ok_or(MoneyError::TooLarge)?;
    }
    Ok(value)
}

/// Writes all `decimals`, but leaves out zeros at the end after the first `keep` of them.
pub(super) fn format(value: i64, decimals: u8, keep: u8) -> String {
    let (decimals, keep) = (usize::from(decimals), usize::from(keep));
    let digits = format!("{:0>width$}", value.unsigned_abs(), width = decimals + 1);
    let (whole, mut fraction) = digits.split_at(digits.len() - decimals);
    while fraction.len() > keep && fraction.ends_with('0') {
        fraction = &fraction[..fraction.len() - 1];
    }
    let sign = if value < 0 { "-" } else { "" };
    let point = if fraction.is_empty() { "" } else { "." };
    format!("{sign}{whole}{point}{fraction}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_numbers_are_read_exactly() {
        for (text, decimals, value) in [
            ("12.50", 2, 1250),
            ("12.5", 2, 1250),
            ("12", 2, 1200),
            ("0.01", 2, 1),
            ("-0.01", 2, -1),
            ("-0", 2, 0),
            ("1000", 0, 1000),
            ("1.234", 3, 1234),
            ("9223372036854775807", 0, i64::MAX),
            ("-92233720368547758.08", 2, i64::MIN),
        ] {
            assert_eq!(parse(text, decimals), Ok(value), "{text}");
        }
    }

    #[test]
    fn everything_else_is_refused() {
        for text in [
            "", "-", ".", ".5", "5.", "+1", "--1", "1e3", "1,000.00", " 1", "1 ", "1.2.3", "$1",
            "٣", "0x1", "NaN",
        ] {
            assert_eq!(parse(text, 2), Err(MoneyError::InvalidNumber), "{text:?}");
        }
        let too_many = |allowed| Err(MoneyError::TooManyDecimals { allowed });
        assert_eq!(parse("12.505", 2), too_many(2));
        assert_eq!(parse("12.500", 2), too_many(2));
        assert_eq!(parse("1.0", 0), too_many(0));
        for text in ["9223372036854775808", "-9223372036854775809"] {
            assert_eq!(parse(text, 0), Err(MoneyError::TooLarge));
        }
        assert_eq!(parse(&"9".repeat(100), 2), Err(MoneyError::TooLarge));
    }

    #[test]
    fn numbers_are_written_with_their_decimals() {
        for (value, decimals, keep, text) in [
            (1250, 2, 2, "12.50"),
            (5, 2, 2, "0.05"),
            (-5, 2, 2, "-0.05"),
            (0, 2, 2, "0.00"),
            (1000, 0, 0, "1000"),
            (12_500, 6, 2, "0.0125"),
            (12_500_000, 6, 2, "12.50"),
            (12_000_000, 6, 0, "12"),
            (i64::MIN, 2, 2, "-92233720368547758.08"),
        ] {
            assert_eq!(format(value, decimals, keep), text);
        }
    }
}
