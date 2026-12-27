//! The rules for a price. No database here.

use ecomminux_kernel::command::Problems;
use ecomminux_kernel::money::{Currency, UnitPrice};

/// 1,000,000,000,000 of any currency. A million of the dearest thing still has a total.
const MOST: i64 = 1_000_000_000_000_000_000;

const MOST_PROBLEMS: usize = 20;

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
