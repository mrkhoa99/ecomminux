//! What a price will be, for modules that keep a copy.

use std::collections::HashMap;
use std::time::SystemTime;

use ecomminux_kernel::change::Change;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::hook::Hooks;
use ecomminux_kernel::money::UnitPrice;
use sqlx::postgres::{PgExecutor, PgPool};

use crate::api::{PRICE_LIST, VARIANT};
use crate::calculate::{PriceContext, with_rules};
use crate::check::time;
use crate::store;

/// A time in which a price stays the same. It begins where the one before it ends, and the first one is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PricePeriod {
    /// `None` means that the variant cannot be sold. Never treat it as free.
    pub price: Option<UnitPrice>,
    /// The first moment when it does not count any more. `None` for the last period.
    pub until: Option<SystemTime>,
}

/// A price for one piece, and when it counts. Moments are microseconds since 1970.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Offer {
    pub(crate) price: UnitPrice,
    /// `None` if it counts now.
    pub(crate) from: Option<i64>,
    pub(crate) until: Option<i64>,
}

/// The prices for one piece of some variants that count now or later for everybody. Those of groups are not in it. It only gives them together with the rules.
#[derive(Clone, Debug, Default)]
pub struct PriceOffers(HashMap<(i64, i64), Vec<Offer>>);

/// Reads what [`PriceOffers::periods`] needs.
pub async fn price_offers(
    db: impl PgExecutor<'_>,
    variants: &[i64],
) -> Result<PriceOffers, CommandError> {
    let mut offers = PriceOffers::default();
    for (own, offer) in store::current::offers(db, variants).await? {
        offers.0.entry(own).or_default().push(offer);
    }
    Ok(offers)
}

impl PriceOffers {
    /// What one piece costs from now on, by the variant and the market. Those that have no price now or later are left
    /// out. It is the same as asking [`current_prices`](crate::api::current_prices) at every moment.
    ///
    /// It has the rules of this program at [`UNIT_PRICE`](crate::api::UNIT_PRICE). The change log does not say when another
    /// program has other rules.
    ///
    /// Future prices are a secret of staff. Do not show them to shoppers.
    pub fn periods(
        &self,
        hooks: &Hooks,
    ) -> Result<HashMap<(i64, i64), Vec<PricePeriod>>, CommandError> {
        let own = |(own, offers): (&(i64, i64), &Vec<Offer>)| {
            let with_rules = |price: UnitPrice| {
                let context = PriceContext {
                    market: own.1,
                    currency: price.currency(),
                    variant: own.0,
                    quantity: 1,
                    group: None,
                };
                with_rules(hooks, &context, price)
            };
            Ok((*own, periods(offers, with_rules)?))
        };
        self.0.iter().map(own).collect()
    }
}

/// The variants whose prices for one piece and for everybody may be others after these changes, now or later. First those that were
/// changed themselves, and then those of changed lists. It can name one more than once.
pub async fn price_changes(db: &PgPool, changes: &[Change]) -> Result<Vec<i64>, CommandError> {
    let (mut variants, mut lists) = (Vec::new(), Vec::new());
    for change in changes {
        match (change.kind.as_str(), change.action.as_str()) {
            (VARIANT, _) => variants.push(change.record_id),
            (PRICE_LIST, "period_changed") => lists.push(change.record_id),
            _ => {}
        }
    }
    if !lists.is_empty() {
        variants.extend(store::lists::variants(db, &lists).await?);
    }
    Ok(variants)
}

fn periods(
    offers: &[Offer],
    with_rules: impl Fn(UnitPrice) -> Result<UnitPrice, CommandError>,
) -> Result<Vec<PricePeriod>, CommandError> {
    let moments = offers.iter().flat_map(|offer| [offer.from, offer.until]);
    let mut moments: Vec<_> = moments.flatten().collect();
    moments.sort_unstable();
    moments.dedup();
    let mut periods: Vec<PricePeriod> = Vec::new();
    let mut from = i64::MIN;
    for end in moments.into_iter().map(Some).chain([None]) {
        let counting = offers.iter().filter(|offer| {
            offer.from.is_none_or(|own| own <= from) && offer.until.is_none_or(|own| own > from)
        });
        let price = counting
            .map(|offer| offer.price)
            .min_by_key(|price| price.micros());
        let price = price.map(&with_rules).transpose()?;
        let until = end.map(|end| time(end).0);
        match periods.last_mut() {
            Some(last) if last.price == price => last.until = until,
            _ => periods.push(PricePeriod { price, until }),
        }
        from = end.unwrap_or(from);
    }
    Ok(periods)
}

#[cfg(test)]
mod tests {
    use ecomminux_kernel::money::Currency;

    use super::*;

    /// Such as `9 until 10, 7 until 20, 9`.
    fn shown(offers: &[(i64, Option<i64>, Option<i64>)]) -> String {
        let euro = Currency::all().find(|currency| currency.code() == "EUR");
        let offer = |(micros, from, until): &(i64, Option<i64>, Option<i64>)| Offer {
            price: UnitPrice::from_micros(*micros, euro.unwrap()),
            from: *from,
            until: *until,
        };
        let offers: Vec<_> = offers.iter().map(offer).collect();
        let period = |period: &PricePeriod| {
            let price = period.price.map(|price| price.micros().to_string());
            let mut text = price.unwrap_or("none".to_owned());
            if let Some(until) = period.until {
                let until = until.duration_since(SystemTime::UNIX_EPOCH).unwrap();
                text += &format!(" until {}", until.as_micros());
            }
            text
        };
        let periods: Vec<_> = periods(&offers, Ok).unwrap().iter().map(period).collect();
        periods.join(", ")
    }

    #[test]
    fn the_lowest_price_counts_at_each_moment() {
        let base = (9, None, None);
        for (offers, expected) in [
            (vec![], "none"),
            (vec![base], "9"),
            (
                vec![base, (7, Some(10), Some(20))],
                "9 until 10, 7 until 20, 9",
            ),
            (vec![base, (7, None, Some(20))], "7 until 20, 9"),
            (vec![base, (7, Some(10), None)], "9 until 10, 7"),
            // A dearer or equal list changes nothing.
            (
                vec![base, (9, Some(10), Some(20)), (12, Some(5), None)],
                "9",
            ),
            // Without a gap.
            (
                vec![base, (7, Some(10), Some(20)), (7, Some(20), Some(30))],
                "9 until 10, 7 until 30, 9",
            ),
            (
                vec![base, (7, Some(10), Some(30)), (5, Some(20), Some(40))],
                "9 until 10, 7 until 20, 5 until 40, 9",
            ),
            (
                vec![(7, Some(10), Some(20))],
                "none until 10, 7 until 20, none",
            ),
        ] {
            assert_eq!(shown(&offers), expected);
        }
    }
}
