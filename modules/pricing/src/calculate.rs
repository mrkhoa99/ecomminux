//! What a buyer pays for a line, and why. No database and no clock here, so the same input always gives the same price.

use std::borrow::Cow;

use ecomminux_kernel::command::{CommandError, Problems};
use ecomminux_kernel::hook::{AdjustPlace, Hooks};
use ecomminux_kernel::money::{Amount, Currency, Rounding, UnitPrice};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::check::is_allowed;

/// Other modules change the price of one piece here. Lists for shoppers show the price for a quantity of 1.
///
/// The price for the same [`PriceContext`] must always change in the same way. A price that changes with time is a
/// price list.
pub const UNIT_PRICE: AdjustPlace<PriceContext, Calculated> = AdjustPlace::new(
    "pricing.unit_price",
    "After the lowest price of a variant was chosen",
    |context, calculated| is_allowed(calculated.price, context.currency),
);

/// What a rule can know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PriceContext {
    pub market: i64,
    /// That of the market.
    pub currency: Currency,
    pub variant: i64,
    pub quantity: u32,
    /// Of the customer. `None` for a guest, and in lists of products, which have the prices for everybody.
    pub group: Option<i64>,
}

/// A price on its way through the rules. Each change has a reason, and nobody can take one away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calculated {
    price: UnitPrice,
    reasons: Vec<Reason>,
}

impl Calculated {
    /// The price of one piece until now.
    pub const fn price(&self) -> UnitPrice {
        self.price
    }

    /// Sets another price. `reason` is for staff and programs, such as `swiss.five_cents`, and begins with the name of the
    /// module. If the price stays the same, there is no reason.
    #[must_use]
    pub fn change(mut self, price: UnitPrice, reason: &'static str) -> Self {
        if price != self.price {
            self.price = price;
            let code = Cow::Borrowed(reason);
            self.reasons.push(Reason::Rule { code, price });
        }
        self
    }
}

/// A step of the calculation, with the price after it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
#[schemars(rename = "PriceReason")]
pub enum Reason {
    BasePrice {
        price: UnitPrice,
    },
    /// Its price is lower than the base price.
    PriceList {
        list: i64,
        /// From how many pieces on it counts.
        quantity: u32,
        price: UnitPrice,
    },
    /// What another module has changed.
    Rule {
        code: Cow<'static, str>,
        price: UnitPrice,
    },
}

/// What a line costs at a moment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct CurrentPrice {
    /// Of one piece, after all rules.
    pub price: UnitPrice,
    /// For the quantity, rounded once.
    pub total: Amount,
    /// The price list that it comes from. `None` for the base price.
    pub list: Option<i64>,
    /// The lowest price for one piece in the 30 days before this one began to count. Only for a price from
    /// a list that counts from one piece on, and only if it is higher. It went through the same rules.
    pub former: Option<UnitPrice>,
    /// How the price came about, in order. The last one has this price.
    pub reasons: Vec<Reason>,
}

/// A price that counts at the moment in question.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Candidate {
    pub(crate) variant: i64,
    pub(crate) price: UnitPrice,
    /// `None` for the base price.
    pub(crate) list: Option<i64>,
    /// From how many pieces on it counts.
    pub(crate) quantity: i64,
    /// When it began to count, in microseconds since 1970. Not used for the base price.
    pub(crate) began: i64,
}

/// The lowest one counts. If several are the same, it is the base price, or the one that buyers of a single piece
/// also get, or the oldest.
pub(crate) fn choose(candidates: &[Candidate], quantity: u32) -> Option<Candidate> {
    let fitting = candidates.iter();
    let fitting = fitting.filter(|one| one.list.is_none() || one.quantity <= i64::from(quantity));
    fitting
        .min_by_key(|one| {
            let price = one.price.micros();
            (price, one.list.is_some(), one.quantity, one.began, one.list)
        })
        .copied()
}

/// The price of a line. `candidates` are those of its variant, `chosen` is one of them, and `lowest` is the lowest price before
/// it began to count, in millionths.
pub(crate) fn calculate(
    hooks: &Hooks,
    context: &PriceContext,
    candidates: &[Candidate],
    chosen: &Candidate,
    lowest: Option<i64>,
) -> Result<CurrentPrice, CommandError> {
    let base = candidates.iter().find(|one| one.list.is_none());
    let mut reasons = Vec::with_capacity(2);
    reasons.extend(base.map(|base| Reason::BasePrice { price: base.price }));
    if let Some(list) = chosen.list {
        reasons.push(Reason::PriceList {
            list,
            quantity: u32::try_from(chosen.quantity).unwrap_or(u32::MAX),
            price: chosen.price,
        });
    }
    let start = Calculated {
        price: chosen.price,
        reasons,
    };
    let Calculated { price, reasons } = UNIT_PRICE.run(hooks, context, start)?;
    let quantity = i64::from(context.quantity);
    let Ok(total) = price.total(quantity, Rounding::default()) else {
        let mut problems = Problems::default();
        let message = "The total for so many pieces is too large";
        problems.add("quantity", "too_large", message);
        return Err(CommandError::Invalid(problems));
    };
    let former = lowest.map(|micros| {
        let former = UnitPrice::from_micros(micros, chosen.price.currency());
        with_rules(hooks, context, former)
    });
    let former = former.transpose()?;
    Ok(CurrentPrice {
        price,
        total,
        list: chosen.list,
        former: former.filter(|former| former.micros() > price.micros()),
        reasons,
    })
}

/// A price after all rules, when nobody asks for the reasons.
pub(crate) fn with_rules(
    hooks: &Hooks,
    context: &PriceContext,
    price: UnitPrice,
) -> Result<UnitPrice, CommandError> {
    let reasons = Vec::new();
    let start = Calculated { price, reasons };
    Ok(UNIT_PRICE.run(hooks, context, start)?.price)
}

#[cfg(test)]
mod tests {
    use ecomminux_kernel::money::Currency;

    use super::*;

    /// The price, the list, from how many pieces on, and since when.
    fn chosen(all: &[(i64, Option<i64>, i64, i64)], quantity: u32) -> Option<Option<i64>> {
        let euro = Currency::all().find(|currency| currency.code() == "EUR");
        let candidate =
            |(micros, list, quantity, began): &(i64, Option<i64>, i64, i64)| Candidate {
                variant: 1,
                price: UnitPrice::from_micros(*micros, euro.unwrap()),
                list: *list,
                quantity: *quantity,
                began: *began,
            };
        let candidates: Vec<_> = all.iter().map(candidate).collect();
        choose(&candidates, quantity).map(|one| one.list)
    }

    #[test]
    fn the_lowest_price_counts() {
        let (base, one) = ((9, None, 1, 0), (8, Some(1), 1, 50));
        let ten = (7, Some(2), 10, 50);
        assert_eq!(chosen(&[], 1), None);
        assert_eq!(chosen(&[ten], 9), None);
        assert_eq!(chosen(&[ten, base, one], 9), Some(Some(1)));
        assert_eq!(chosen(&[ten, base, one], 10), Some(Some(2)));
    }

    #[test]
    fn of_the_same_prices() {
        let base = (9, None, 1, 0);
        let (ten, new) = ((9, Some(1), 10, 10), (9, Some(2), 1, 60));
        let (old, other) = ((9, Some(3), 1, 50), (9, Some(4), 1, 50));
        assert_eq!(chosen(&[ten, new, old, other, base], 10), Some(None));
        assert_eq!(chosen(&[ten, other, new, old], 10), Some(Some(3)));
        assert_eq!(chosen(&[ten, new], 10), Some(Some(2)));
    }
}
