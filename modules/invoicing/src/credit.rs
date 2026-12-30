//! What a credit note takes back of each tax rate. No database here.

use ecomminux_kernel::money::{Amount, Currency, MoneyError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The sums of a tax rate. `gross` is `net` with `tax`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct RateSums {
    /// Without the sign, such as `5.5`.
    pub(crate) percent: String,
    pub(crate) net: Amount,
    pub(crate) tax: Amount,
    pub(crate) gross: Amount,
}

/// What is left of an invoice after these credit notes.
pub(crate) fn left<'a>(
    invoice: &[RateSums],
    credited: impl Iterator<Item = &'a RateSums>,
) -> Result<Vec<RateSums>, MoneyError> {
    let mut left = invoice.to_vec();
    for gone in credited {
        for rate in left.iter_mut().filter(|one| one.percent == gone.percent) {
            rate.net = rate.net.subtract(gone.net)?;
            rate.tax = rate.tax.subtract(gone.tax)?;
            rate.gross = rate.gross.subtract(gone.gross)?;
        }
    }
    Ok(left)
}

pub(crate) fn total(
    rates: &[RateSums],
    currency: Currency,
    of: fn(&RateSums) -> Amount,
) -> Result<Amount, MoneyError> {
    Amount::sum(currency, rates.iter().map(of))
}

/// Splits an amount in proportion to what is left. It is above zero, and not more than what is left.
///
/// No part is more than its rest, because each is rounded by less than one unit. So the last credit note takes exactly the rest.
pub(crate) fn split(amount: Amount, left: &[RateSums]) -> Result<Vec<RateSums>, MoneyError> {
    let weight = |amount: Amount| u64::try_from(amount.minor()).unwrap_or(0);
    let weights: Vec<_> = left.iter().map(|rate| weight(rate.gross)).collect();
    let mut parts = Vec::new();
    for (rate, gross) in left.iter().zip(amount.split_by(&weights)?) {
        if gross.minor() == 0 {
            continue;
        }
        let tax = gross.split_by(&[weight(rate.net), weight(rate.tax)])?[1];
        parts.push(RateSums {
            percent: rate.percent.clone(),
            net: gross.subtract(tax)?,
            tax,
            gross,
        });
    }
    Ok(parts)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]
mod tests {
    use super::*;

    fn rate(percent: &str, net: i64, tax: i64) -> RateSums {
        let euro = |minor| Amount::from_minor(minor, "EUR".parse().unwrap());
        RateSums {
            percent: percent.to_owned(),
            net: euro(net),
            tax: euro(tax),
            gross: euro(net + tax),
        }
    }

    #[test]
    fn an_amount_is_split_over_the_rates() {
        let invoice = [rate("20", 5000, 1000), rate("5.5", 3791, 209)];
        let amount = Amount::from_minor(1000, "EUR".parse().unwrap());
        // 6 of 10 parts, and 4 of 10.
        let expected = [rate("20", 500, 100), rate("5.5", 379, 21)];
        assert_eq!(split(amount, &invoice).unwrap(), expected);
    }

    /// Every way to take back a small invoice with equal steps ends at zero, and never below it on the way.
    #[test]
    fn all_parts_add_up() {
        for invoice in [
            vec![rate("20", 83, 17), rate("5.5", 9, 1), rate("0", 7, 0)],
            vec![rate("20", 1, 0), rate("10", 0, 1), rate("0", 0, 0)],
        ] {
            let currency = invoice[0].net.currency();
            let all = total(&invoice, currency, |one| one.gross).unwrap().minor();
            for step in 1..=all {
                let mut rest = invoice.clone();
                let mut open = all;
                while open > 0 {
                    let amount = Amount::from_minor(step.min(open), currency);
                    let parts = split(amount, &rest).unwrap();
                    assert_eq!(total(&parts, currency, |one| one.gross), Ok(amount));
                    rest = left(&rest, parts.iter()).unwrap();
                    open -= amount.minor();
                    for one in &rest {
                        let sums = [one.net, one.tax, one.gross].map(Amount::minor);
                        assert!(sums.iter().all(|sum| *sum >= 0), "{step}: {rest:?}");
                        assert_eq!(sums[0] + sums[1], sums[2]);
                    }
                }
                assert!(rest.iter().all(|one| one.gross.minor() == 0));
            }
        }
    }
}
