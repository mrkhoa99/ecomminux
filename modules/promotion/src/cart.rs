//! Finds what the calculation needs, and gives the answer for a cart.

use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

use catalog::api::{categories_of_products, delivery_kinds, markets, variants};
use ecomminux_kernel::command::{CommandError, Database, Problems};
use ecomminux_kernel::money::{Amount, MoneyError};
use pricing::api::current_prices;
use serde::Serialize;

use crate::calculate::{Line, NotUsed, calculate};
use crate::check::moment;
use crate::store;

/// A cart with its discounts. The buyer pays `total` less `discount`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Discounts {
    /// In the order of the cart.
    pub lines: Vec<DiscountedLine>,
    /// Of all lines with a price, before discounts.
    pub total: Amount,
    pub discount: Amount,
    /// In the order in which they were taken off.
    pub discounts: Vec<Discount>,
    /// The other promotions that are running, in the order of their IDs.
    pub others: Vec<OtherPromotion>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct DiscountedLine {
    pub variant: i64,
    pub quantity: u32,
    /// Before discounts. `None` if the variant has no price. It cannot be sold then, and is never free.
    pub total: Option<Amount>,
    /// Of all promotions together. Never more than `total`.
    pub discount: Option<Amount>,
}

/// What one promotion takes off.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Discount {
    pub promotion: i64,
    pub name: String,
    pub amount: Amount,
    /// They add up to `amount`. Lines without a part are left out.
    pub lines: Vec<DiscountPart>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct DiscountPart {
    /// The place in the cart, from 0 on. A cart can have a variant twice.
    #[serde(skip)]
    pub line: usize,
    pub variant: i64,
    pub amount: Amount,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct OtherPromotion {
    pub promotion: i64,
    pub name: String,
    pub reason: NotUsed,
}

pub(crate) fn too_large() -> CommandError {
    let mut problems = Problems::default();
    problems.add("lines", "too_large", "The total of the cart is too large");
    CommandError::Invalid(problems)
}

pub(crate) async fn find(
    database: &Database,
    market: i64,
    asked: &[(i64, u32)],
    at: Option<SystemTime>,
) -> Result<Discounts, CommandError> {
    let db = database.read();
    let all = markets(db).await?;
    let currency = all.iter().find(|known| known.id == market);
    let currency = currency.ok_or(CommandError::NotFound("market"))?.currency;
    // Pricing names the quantity, but here it is a field of the cart.
    let prices = current_prices(database, market, asked, at).await;
    let prices = prices.map_err(|error| match error {
        CommandError::Invalid(_) => too_large(),
        other => other,
    })?;

    let mut ids: Vec<_> = asked.iter().map(|(variant, _)| *variant).collect();
    ids.sort_unstable();
    ids.dedup();
    let kinds = delivery_kinds(database.hooks())?;
    let known = variants(db, &kinds, &ids).await?.into_iter();
    let product: HashMap<_, _> = known.map(|one| (one.id, one.product_id)).collect();
    let products: HashSet<_> = product.values().copied().collect();
    let products: Vec<_> = products.into_iter().collect();
    let inside = categories_of_products(db, &products).await?;
    let categories: HashSet<_> = inside.values().flatten().copied().collect();
    let categories: Vec<_> = categories.into_iter().collect();
    let at = at.and_then(moment);
    let running = store::running(db, market, at, &products, &categories).await?;

    // The places in the cart of the lines that count.
    let mut places = Vec::new();
    let mut lines = Vec::new();
    for (place, ((variant, quantity), price)) in asked.iter().zip(&prices).enumerate() {
        let Some((price, product)) = price.as_ref().zip(product.get(variant)) else {
            continue;
        };
        places.push(place);
        lines.push(Line {
            product: *product,
            categories: inside.get(product).cloned().unwrap_or_default(),
            price: price.price,
            quantity: *quantity,
            total: price.total,
        });
    }
    // If all lines fit together, no discount can be too large.
    let total = Amount::sum(currency, lines.iter().map(|line| line.total));
    let total = total.map_err(|_| too_large())?;
    let wrong = |error: MoneyError| CommandError::internal(error.to_string());
    let found = calculate(currency, &lines, &running).map_err(wrong)?;

    let mut answer: Vec<_> = asked
        .iter()
        .map(|(variant, quantity)| DiscountedLine {
            variant: *variant,
            quantity: *quantity,
            total: None,
            discount: None,
        })
        .collect();
    for (number, place) in places.iter().enumerate() {
        let parts = found.taken.iter().map(|taken| taken.parts[number]);
        answer[*place].total = Some(lines[number].total);
        answer[*place].discount = Some(Amount::sum(currency, parts).map_err(wrong)?);
    }
    let discount = Amount::sum(currency, found.taken.iter().map(|taken| taken.amount));
    let discounts = found.taken.into_iter().map(|taken| {
        let parts = places.iter().zip(taken.parts);
        let parts = parts.filter(|(_, amount)| amount.minor() != 0);
        let parts = parts.map(|(place, amount)| DiscountPart {
            line: *place,
            variant: asked[*place].0,
            amount,
        });
        Discount {
            promotion: taken.promotion.id,
            name: taken.promotion.name.clone(),
            amount: taken.amount,
            lines: parts.collect(),
        }
    });
    let others = found.others.into_iter();
    let others = others.map(|(promotion, reason)| OtherPromotion {
        promotion: promotion.id,
        name: promotion.name.clone(),
        reason,
    });
    Ok(Discounts {
        lines: answer,
        total,
        discount: discount.map_err(wrong)?,
        discounts: discounts.collect(),
        others: others.collect(),
    })
}
