use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::amount::Text;
use super::{Amount, Currency, MoneyError, Rounding, decimal};

const DECIMALS: u8 = 6;

/// The price of one item. It can be smaller than anyone can pay, such as USD 0.0125, so it is not
/// an [`Amount`]. [`UnitPrice::total`] makes one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(into = "Text", try_from = "Text")]
pub struct UnitPrice {
    micros: i64,
    currency: Currency,
}

impl UnitPrice {
    /// Reads a price with up to 6 decimals, such as `0.0125`.
    pub fn parse(text: &str, currency: Currency) -> Result<Self, MoneyError> {
        decimal::parse(text, DECIMALS).map(|micros| Self { micros, currency })
    }

    pub const fn from_micros(micros: i64, currency: Currency) -> Self {
        Self { micros, currency }
    }

    /// The value to save, in millionths. USD 0.0125 is 12,500.
    pub const fn micros(self) -> i64 {
        self.micros
    }

    pub const fn currency(self) -> Currency {
        self.currency
    }

    /// The price of `quantity` items, rounded once.
    pub fn total(self, quantity: i64, rounding: Rounding) -> Result<Amount, MoneyError> {
        // Two 64-bit numbers always fit in 128 bits.
        let micros = i128::from(self.micros) * i128::from(quantity);
        let divisor = 10_i128.pow(u32::from(DECIMALS - self.currency.decimals()));
        let minor = rounding.divide(micros, divisor)?;
        Ok(Amount::from_minor(minor, self.currency))
    }

    fn number(self) -> String {
        decimal::format(self.micros, DECIMALS, self.currency.decimals())
    }
}

impl fmt::Display for UnitPrice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.number(), self.currency)
    }
}

impl From<UnitPrice> for Text {
    fn from(price: UnitPrice) -> Self {
        Self {
            amount: price.number(),
            currency: price.currency,
        }
    }
}

impl TryFrom<Text> for UnitPrice {
    type Error = MoneyError;

    fn try_from(text: Text) -> Result<Self, MoneyError> {
        Self::parse(&text.amount, text.currency)
    }
}
