//! Finds what the calculation needs.

use std::collections::HashMap;
use std::time::SystemTime;

use ecomminux_kernel::command::{CommandError, Database};

use crate::calculate::{Candidate, CurrentPrice, PriceContext, calculate, choose};
use crate::check::moment;
use crate::store;

pub(crate) async fn find(
    database: &Database,
    (market, group): (i64, Option<i64>),
    asked: &[(i64, u32)],
    at: Option<SystemTime>,
) -> Result<Vec<Option<CurrentPrice>>, CommandError> {
    let db = database.read();
    let mut variants: Vec<_> = asked.iter().map(|(variant, _)| *variant).collect();
    variants.sort_unstable();
    variants.dedup();
    let most = asked.iter().map(|(_, quantity)| *quantity).max();
    let at = at.and_then(moment);
    let found =
        store::current::candidates(db, (market, group), &variants, most.unwrap_or(1), at).await?;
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
        let found = store::current::lowest_before(db, (market, group), &sales).await?;
        lowest.extend(sales.into_iter().zip(found));
    }
    let lines = asked.iter().zip(&chosen);
    let prices = lines.map(|((variant, quantity), chosen)| {
        let Some(chosen) = chosen else {
            return Ok(None);
        };
        let context = PriceContext {
            market,
            currency: chosen.price.currency(),
            variant: *variant,
            quantity: *quantity,
            group,
        };
        let former = Some(chosen).filter(reduced);
        let former = former.and_then(|one| *lowest.get(&(one.variant, one.began))?);
        let candidates = &by_variant[variant];
        calculate(database.hooks(), &context, candidates, chosen, former).map(Some)
    });
    prices.collect()
}
