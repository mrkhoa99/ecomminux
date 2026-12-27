//! Which price counts.

use std::collections::HashMap;
use std::time::SystemTime;

use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::money::UnitPrice;
use serde::Serialize;
use sqlx::postgres::PgPool;

use crate::check::moment;
use crate::store;

/// What one unit costs at a moment and for a quantity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct CurrentPrice {
    pub price: UnitPrice,
    /// The price list that it comes from. `None` for the base price.
    pub list: Option<i64>,
    /// The lowest price for one piece in the 30 days before this one began to count. Only for a price from
    /// a list that counts from one piece on, and only if it is higher.
    pub former: Option<UnitPrice>,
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
fn choose(candidates: &[Candidate], quantity: u32) -> Option<Candidate> {
    let fitting = candidates.iter();
    let fitting = fitting.filter(|one| one.list.is_none() || one.quantity <= i64::from(quantity));
    fitting
        .min_by_key(|one| {
            let price = one.price.micros();
            (price, one.list.is_some(), one.quantity, one.began, one.list)
        })
        .copied()
}

pub(crate) async fn find(
    db: &PgPool,
    market: i64,
    asked: &[(i64, u32)],
    at: Option<SystemTime>,
) -> Result<Vec<Option<CurrentPrice>>, CommandError> {
    let mut variants: Vec<_> = asked.iter().map(|(variant, _)| *variant).collect();
    variants.sort_unstable();
    variants.dedup();
    let most = asked.iter().map(|(_, quantity)| *quantity).max();
    let at = at.and_then(moment);
    let found = store::current::candidates(db, market, &variants, most.unwrap_or(1), at).await?;
    let mut by_variant: HashMap<i64, Vec<Candidate>> = HashMap::new();
    for one in found {
        by_variant.entry(one.variant).or_default().push(one);
    }
    let chosen = asked.iter().map(|(variant, quantity)| {
        let candidates = by_variant.get(variant)?;
        choose(candidates, *quantity)
    });
    let chosen: Vec<_> = chosen.collect();

    let reduced = |one: &&Candidate| one.list.is_some() && one.quantity == 1;
    let sales: Vec<_> = chosen.iter().flatten().filter(reduced).collect();
    let sales: Vec<_> = sales.iter().map(|one| (one.variant, one.began)).collect();
    let mut lowest = HashMap::new();
    if !sales.is_empty() {
        let found = store::current::lowest_before(db, market, &sales).await?;
        lowest.extend(sales.into_iter().zip(found));
    }
    let prices = chosen.into_iter().map(|one| {
        let one = one?;
        let former = Some(&one).filter(reduced);
        let former = former.and_then(|one| *lowest.get(&(one.variant, one.began))?);
        let former = former.filter(|former| *former > one.price.micros());
        Some(CurrentPrice {
            price: one.price,
            list: one.list,
            former: former.map(|micros| UnitPrice::from_micros(micros, one.price.currency())),
        })
    });
    Ok(prices.collect())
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
