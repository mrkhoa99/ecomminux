use std::fmt;

use super::{MoneyError, decimal};

/// Decimals of a percentage. With the two that `%` stands for, a rate counts millionths.
const PERCENT_DECIMALS: u8 = 4;

/// A percentage, exact to 0.0001%.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Rate {
    millionths: i64,
}

impl Rate {
    /// 1, or 100%, in millionths.
    pub(super) const ONE: i128 = 1_000_000;

    /// Reads a percentage without the sign, such as `8.875`.
    pub fn percent(text: &str) -> Result<Self, MoneyError> {
        decimal::parse(text, PERCENT_DECIMALS).map(Self::from_millionths)
    }

    pub const fn from_millionths(millionths: i64) -> Self {
        Self { millionths }
    }

    /// The value to save. 8.875% is 88,750.
    pub const fn millionths(self) -> i64 {
        self.millionths
    }
}

impl fmt::Display for Rate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let percent = decimal::format(self.millionths, PERCENT_DECIMALS, 0);
        write!(f, "{percent}%")
    }
}
