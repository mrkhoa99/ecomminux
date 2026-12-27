//! What a cart costs now, and what is wrong with it.

use std::collections::HashMap;

use catalog::api::{delivery_kinds, open_channel, variants_of_channel};
use ecomminux_kernel::api::Read;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::money::{Amount, UnitPrice};
use inventory::api::available_stock;
use pricing::api::current_prices;
use serde::{Deserialize, Serialize};

use crate::store;

#[derive(Deserialize)]
pub(crate) struct OneChannel {
    channel: i64,
}

#[derive(Serialize)]
pub(crate) struct Cart {
    lines: Vec<Line>,
}

#[derive(Serialize)]
struct Line {
    variant: i64,
    /// `None` if the channel does not offer the variant now, so that nobody learns about it.
    product: Option<i64>,
    sku: Option<String>,
    quantity: u32,
    price: Option<UnitPrice>,
    total: Option<Amount>,
    problem: Option<Problem>,
    /// Only if there are fewer than the buyer wants.
    available: Option<u32>,
}

/// Why a line cannot be bought now.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Problem {
    NotForSale,
    NoPrice,
    NotEnough,
}

/// The cart of the caller. Without one, it has no lines.
pub(crate) async fn cart(read: Read<OneChannel>) -> Result<Cart, CommandError> {
    let database = &read.database;
    let channel = open_channel(database, read.input.channel, None).await?;
    let owner = read.caller.to_string();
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
    let prices = current_prices(database, channel.market, &asked, None).await?;
    let stock = available_stock(database, channel.market, &ids).await?;
    let mut prices: HashMap<_, _> = ids.into_iter().zip(prices).collect();
    let stock: HashMap<_, _> = stock.iter().map(|one| (one.variant, one.pieces)).collect();
    let lines = wanted.into_iter().map(|line| {
        let known = offered.remove(&line.variant);
        let price = prices.remove(&line.variant).flatten();
        let left = stock.get(&line.variant).copied().flatten();
        let short = left.filter(|left| *left < line.quantity);
        let problem = match (&known, &price, short) {
            (None, _, _) => Some(Problem::NotForSale),
            (_, None, _) => Some(Problem::NoPrice),
            (_, _, Some(_)) => Some(Problem::NotEnough),
            _ => None,
        };
        let is_short = matches!(problem, Some(Problem::NotEnough));
        Line {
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
    Ok(Cart { lines })
}
