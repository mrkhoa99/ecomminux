//! What a cart costs now, and what is wrong with it.

use std::collections::HashMap;

use catalog::api::{OpenChannel, delivery_kinds, variants_of_channel};
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::money::{Amount, UnitPrice};
use inventory::api::available_stock;
use pricing::api::{buyer_group, current_prices};
use schemars::JsonSchema;
use serde::Serialize;

use crate::store;

/// The cart of a buyer in a channel, as it is now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct CartNow {
    /// In the order in which they were added.
    pub lines: Vec<LineNow>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct LineNow {
    pub variant: i64,
    /// `None` if the channel does not offer the variant now, so that nobody learns about it.
    pub product: Option<i64>,
    pub sku: Option<String>,
    pub quantity: u32,
    pub price: Option<UnitPrice>,
    pub total: Option<Amount>,
    pub problem: Option<LineProblem>,
    /// Only if there are fewer than the buyer wants.
    pub available: Option<u32>,
}

/// Why a line cannot be bought now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum LineProblem {
    NotForSale,
    NoPrice,
    NotEnough,
}

/// The cart of a buyer. Without one, it has no lines. This is a look, so everything can change right after it. For an order, use
/// [`lock_cart`](crate::api::lock_cart).
pub async fn look(
    database: &Database,
    caller: &Caller,
    channel: &OpenChannel,
) -> Result<CartNow, CommandError> {
    let owner = caller.to_string();
    let wanted = store::lines_of(database.read(), &owner, channel.id).await?;
    let ids: Vec<_> = wanted.iter().map(|line| line.variant).collect();
    let kinds = delivery_kinds(database.hooks())?;
    let offered = variants_of_channel(database.read(), &kinds, channel.id, &ids).await?;
    let mut offered: HashMap<_, _> = offered.into_iter().map(|own| (own.id, own)).collect();
    let pieces = |quantity: i64| u32::try_from(quantity).unwrap_or(u32::MAX);
    let asked = wanted
        .iter()
        .map(|line| (line.variant, pieces(line.quantity)));
    let asked: Vec<_> = asked.filter(|(id, _)| offered.contains_key(id)).collect();
    let ids: Vec<_> = asked.iter().map(|(id, _)| *id).collect();
    let group = buyer_group(database, caller).await?;
    let prices = current_prices(database, channel.market, group, &asked, None).await?;
    let stock = available_stock(database, channel.market, &ids).await?;
    let mut prices: HashMap<_, _> = ids.into_iter().zip(prices).collect();
    let stock: HashMap<_, _> = stock.iter().map(|one| (one.variant, one.pieces)).collect();
    let lines = wanted.into_iter().map(|line| {
        let known = offered.remove(&line.variant);
        let price = prices.remove(&line.variant).flatten();
        let left = stock.get(&line.variant).copied().flatten();
        let short = left.filter(|left| *left < line.quantity);
        let problem = match (&known, &price, short) {
            (None, _, _) => Some(LineProblem::NotForSale),
            (_, None, _) => Some(LineProblem::NoPrice),
            (_, _, Some(_)) => Some(LineProblem::NotEnough),
            _ => None,
        };
        let is_short = matches!(problem, Some(LineProblem::NotEnough));
        LineNow {
            variant: line.variant,
            product: known.as_ref().map(|own| own.product_id),
            sku: known.map(|own| own.sku),
            quantity: pieces(line.quantity),
            price: price.as_ref().map(|price| price.price),
            total: price.map(|price| price.total),
            problem,
            available: short.filter(|_| is_short).map(pieces),
        }
    });
    let lines = lines.collect();
    Ok(CartNow { lines })
}
