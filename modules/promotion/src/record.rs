//! The facts behind the discounts of a cart. An order keeps them, so that it can be calculated again.

use ecomminux_kernel::money::{Amount, Currency, MoneyError, Rounding};
use pricing::api::Reason;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::calculate::{Line, Running, calculate};

/// Orders keep this for ever, so it must always be possible to read an old one. See the samples in the tests of the checkout.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiscountRecord {
    pub(crate) currency: Currency,
    pub(crate) lines: Vec<KeptLine>,
    /// All that were running for these lines, also those that did not count.
    pub(crate) promotions: Vec<Running>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "KeptDiscountLine")]
pub(crate) struct KeptLine {
    pub(crate) variant: i64,
    #[serde(flatten)]
    pub(crate) line: Line,
    /// How the price came about.
    pub(crate) reasons: Vec<Reason>,
}

/// The result of calculating again.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct DiscountsAgain {
    /// For each line, what it costs before discounts, and its discount.
    pub lines: Vec<(Amount, Amount)>,
    pub total: Amount,
    pub discount: Amount,
    /// The name of each promotion that counts, and what it takes off.
    pub discounts: Vec<(String, Amount)>,
}

impl DiscountRecord {
    /// The same calculation as for a cart, with nothing but these facts.
    pub fn again(&self) -> Result<DiscountsAgain, MoneyError> {
        let mut lines = Vec::with_capacity(self.lines.len());
        for kept in &self.lines {
            let mut line = kept.line.clone();
            line.total = line
                .price
                .total(i64::from(line.quantity), Rounding::default())?;
            lines.push(line);
        }
        let found = calculate(self.currency, &lines, &self.promotions)?;
        let mut answer = Vec::with_capacity(lines.len());
        for (place, line) in lines.iter().enumerate() {
            let parts = found.taken.iter().map(|taken| taken.parts[place]);
            answer.push((line.total, Amount::sum(self.currency, parts)?));
        }
        let taken = found.taken.iter();
        let discounts = taken.map(|taken| (taken.promotion.name.clone(), taken.amount));
        Ok(DiscountsAgain {
            total: Amount::sum(self.currency, answer.iter().map(|(total, _)| *total))?,
            discount: Amount::sum(self.currency, found.taken.iter().map(|taken| taken.amount))?,
            lines: answer,
            discounts: discounts.collect(),
        })
    }
}
