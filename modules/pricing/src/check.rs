//! The rules for a price. No database here.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::Problems;
use ecomminux_kernel::money::{Currency, UnitPrice};

/// 1,000,000,000,000 of any currency. A million of the dearest thing still has a total.
const MOST: i64 = 1_000_000_000_000_000_000;

const MOST_PROBLEMS: usize = 20;

const LONGEST_NAME: usize = 100;

/// The year 2200. A later one is a typing mistake.
const LAST_MOMENT: i64 = 7_258_118_400_000_000;

/// Microseconds since 1970.
pub(crate) fn moment(time: SystemTime) -> Option<i64> {
    let since = time.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_micros()).ok()
}

pub(crate) fn time(moment: i64) -> Time {
    Time(UNIX_EPOCH + Duration::from_micros(moment.unsigned_abs()))
}

/// Could staff enter this price in a market with this currency?
pub(crate) fn is_allowed(price: UnitPrice, currency: Currency) -> bool {
    price.currency() == currency && (0..=MOST).contains(&price.micros())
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

    /// How many pieces, one if nobody has said it.
    pub(crate) fn quantity(&mut self, quantity: Option<u32>) -> u32 {
        if quantity == Some(0) {
            self.add("quantity", "invalid", "Enter at least 1");
        }
        quantity.unwrap_or(1)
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

    /// Gives the two times as they are saved.
    pub(crate) fn period(
        &mut self,
        starts_at: Option<Time>,
        ends_at: Option<Time>,
    ) -> (Option<i64>, Option<i64>) {
        let mut check = |field, time: Option<Time>| {
            let time = time?;
            let known = moment(time.0).filter(|moment| *moment < LAST_MOMENT);
            if known.is_none() {
                self.add(field, "invalid", "Enter a time from 1970 to 2199");
            }
            known
        };
        let period = (check("starts_at", starts_at), check("ends_at", ends_at));
        if let (Some(starts_at), Some(ends_at)) = period
            && ends_at <= starts_at
        {
            self.add("ends_at", "invalid", "The end must be after the start");
        }
        period
    }

    pub(crate) fn price(&mut self, field: String, price: UnitPrice, currency: Currency) {
        if price.currency() != currency {
            let message = format!("This market has the currency {currency}");
            self.add(field, "wrong_currency", &message);
        } else if price.micros() < 0 {
            self.add(field, "negative", "A price cannot be below zero");
        } else if price.micros() > MOST {
            self.add(field, "too_large", "The highest price is 1000000000000");
        }
    }
}

#[cfg(test)]
mod tests {
    use ecomminux_kernel::money::Rounding;

    use super::*;

    /// FR-002, and that a cart can always calculate with a price.
    #[test]
    fn the_limits_of_a_price() {
        for currency in Currency::all() {
            for (micros, code) in [
                (0, None),
                (MOST, None),
                (-1, Some("negative")),
                (MOST + 1, Some("too_large")),
            ] {
                let price = UnitPrice::from_micros(micros, currency);
                let mut found = Found::default();
                found.price("price".to_owned(), price, currency);
                let problems = found.into_problems();
                assert_eq!(problems.iter().next().map(|problem| problem.code), code);
            }
            let price = UnitPrice::from_micros(MOST, currency);
            assert!(price.total(900, Rounding::default()).is_ok());
        }
    }
}
