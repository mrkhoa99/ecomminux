//! Exact money. Nothing here uses floating point, and nothing is rounded without a named rule.
//!
//! ```
//! use ecomminux_kernel::money::{Amount, Currency, Rounding, UnitPrice};
//!
//! let usd: Currency = "USD".parse()?;
//! let line = UnitPrice::parse("0.0125", usd)?.total(1000, Rounding::default())?;
//! let total = line.add(Amount::parse("4.99", usd)?)?;
//! assert_eq!(total.to_string(), "17.49 USD");
//! # Ok::<(), ecomminux_kernel::money::MoneyError>(())
//! ```

mod amount;
mod currency;
mod decimal;
mod rate;
mod rounding;
mod unit_price;

pub use amount::Amount;
pub use currency::Currency;
pub use rate::Rate;
pub use rounding::Rounding;
pub use unit_price::UnitPrice;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum MoneyError {
    #[error("this currency is not supported")]
    UnknownCurrency,
    #[error("cannot use {left} and {right} in one calculation")]
    CurrencyMismatch { left: Currency, right: Currency },
    #[error("the result is too large")]
    TooLarge,
    #[error("too many decimals: at most {allowed} are allowed")]
    TooManyDecimals { allowed: u8 },
    #[error("not a plain decimal number, such as 12.50")]
    InvalidNumber,
    #[error("an amount can only include a percentage of zero or more")]
    NegativeRate,
    #[error("a split needs at least one part with a weight above zero")]
    InvalidSplit,
}
