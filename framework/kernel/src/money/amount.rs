use std::cmp::{Ordering, Reverse};
use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Currency, MoneyError, Rate, Rounding, decimal};

/// An exact amount of money: a whole number of the currency's smallest unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(into = "Text", try_from = "Text")]
pub struct Amount {
    minor: i64,
    currency: Currency,
}

// Calculations can fail, and the operators `+`, `-` and `*` could only crash the program then.
#[allow(clippy::should_implement_trait)]
impl Amount {
    /// Reads an amount such as `12.50`. More decimals than the currency has are refused.
    pub fn parse(text: &str, currency: Currency) -> Result<Self, MoneyError> {
        decimal::parse(text, currency.decimals()).map(|minor| Self { minor, currency })
    }

    /// `from_minor(1250, usd)` is USD 12.50, and `from_minor(1250, jpy)` is JPY 1250.
    pub const fn from_minor(minor: i64, currency: Currency) -> Self {
        Self { minor, currency }
    }

    pub const fn zero(currency: Currency) -> Self {
        Self::from_minor(0, currency)
    }

    /// The value to save, in the currency's smallest unit.
    pub const fn minor(self) -> i64 {
        self.minor
    }

    pub const fn currency(self) -> Currency {
        self.currency
    }

    pub fn add(self, other: Self) -> Result<Self, MoneyError> {
        self.check_currency(other)?;
        self.with(self.minor.checked_add(other.minor))
    }

    pub fn subtract(self, other: Self) -> Result<Self, MoneyError> {
        self.check_currency(other)?;
        self.with(self.minor.checked_sub(other.minor))
    }

    pub fn multiply(self, quantity: i64) -> Result<Self, MoneyError> {
        self.with(self.minor.checked_mul(quantity))
    }

    pub fn negate(self) -> Result<Self, MoneyError> {
        self.with(self.minor.checked_neg())
    }

    /// There is no `<` or `>`, because they could not refuse two currencies.
    pub fn compare(self, other: Self) -> Result<Ordering, MoneyError> {
        self.check_currency(other)?;
        Ok(self.minor.cmp(&other.minor))
    }

    /// Adds a list. Only the final result must fit, so the order does not matter.
    pub fn sum(
        currency: Currency,
        amounts: impl IntoIterator<Item = Self>,
    ) -> Result<Self, MoneyError> {
        let zero = Self::zero(currency);
        let mut total: i128 = 0;
        for amount in amounts {
            zero.check_currency(amount)?;
            total += i128::from(amount.minor);
        }
        zero.with(i64::try_from(total).ok())
    }

    /// A percentage of this amount, rounded once.
    pub fn percentage(self, rate: Rate, rounding: Rounding) -> Result<Self, MoneyError> {
        let number = i128::from(self.minor) * i128::from(rate.millionths());
        let minor = rounding.divide(number, Rate::ONE)?;
        Ok(Self { minor, ..self })
    }

    /// The part of this amount that a percentage has added to it, rounded once. EUR 12.00 with 20% has EUR 2.00 inside.
    pub fn percentage_inside(self, rate: Rate, rounding: Rounding) -> Result<Self, MoneyError> {
        let rate = i128::from(rate.millionths());
        if rate < 0 {
            return Err(MoneyError::NegativeRate);
        }
        let minor = rounding.divide(i128::from(self.minor) * rate, Rate::ONE + rate)?;
        Ok(Self { minor, ..self })
    }

    /// Splits into equal parts. The first parts get the units that are left over.
    pub fn split_evenly(self, parts: usize) -> Result<Vec<Self>, MoneyError> {
        self.split_by(&vec![1; parts])
    }

    /// Splits in proportion to `weights`, such as the values of order lines. The parts always add up
    /// to this amount.
    ///
    /// Each part is rounded toward zero. The units left over go to the parts with the largest
    /// remainders, and to the earlier part when they are equal.
    pub fn split_by(self, weights: &[u64]) -> Result<Vec<Self>, MoneyError> {
        let total_weight: u128 = weights.iter().map(|&weight| u128::from(weight)).sum();
        if total_weight == 0 {
            return Err(MoneyError::InvalidSplit);
        }
        let units = u128::from(self.minor.unsigned_abs());
        let shares = weights.iter().map(|&weight| units * u128::from(weight));
        let mut parts: Vec<u128> = shares.clone().map(|share| share / total_weight).collect();

        let mut largest_first: Vec<(usize, u128)> = shares
            .map(|share| share % total_weight)
            .enumerate()
            .collect();
        // A stable sort, so equal remainders keep their order.
        largest_first.sort_by_key(|&(_, remainder)| Reverse(remainder));
        // Fewer units are left than there are parts with a remainder, so a part with weight zero
        // never gets one.
        let mut left = units - parts.iter().sum::<u128>();
        for (index, _) in largest_first {
            if left == 0 {
                break;
            }
            parts[index] += 1;
            left -= 1;
        }

        // No part is larger than the whole, so every part fits.
        let sign = i128::from(self.minor.signum());
        parts
            .into_iter()
            .map(|part| {
                let part = i128::try_from(part).ok().map(|part| part * sign);
                self.with(part.and_then(|part| i64::try_from(part).ok()))
            })
            .collect()
    }

    fn check_currency(self, other: Self) -> Result<(), MoneyError> {
        if self.currency == other.currency {
            return Ok(());
        }
        Err(MoneyError::CurrencyMismatch {
            left: self.currency,
            right: other.currency,
        })
    }

    /// The same currency with a new value. `None` means that the value did not fit.
    fn with(self, minor: Option<i64>) -> Result<Self, MoneyError> {
        let minor = minor.ok_or(MoneyError::TooLarge)?;
        Ok(Self { minor, ..self })
    }

    fn number(self) -> String {
        let decimals = self.currency.decimals();
        decimal::format(self.minor, decimals, decimals)
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.number(), self.currency)
    }
}

/// The JSON form. The number is text, because JavaScript cannot hold every 64-bit number.
/// An amount of money.
#[derive(Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "Money", inline)]
pub(super) struct Text {
    /// A decimal number, such as `19.90`.
    pub(super) amount: String,
    pub(super) currency: Currency,
}

impl From<Amount> for Text {
    fn from(amount: Amount) -> Self {
        Self {
            amount: amount.number(),
            currency: amount.currency,
        }
    }
}

impl TryFrom<Text> for Amount {
    type Error = MoneyError;

    fn try_from(text: Text) -> Result<Self, MoneyError> {
        Self::parse(&text.amount, text.currency)
    }
}
