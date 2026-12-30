//! Finds what the calculation needs, and gives the answer for a cart.

use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

use catalog::api::{categories_of_products, delivery_kinds, markets, variants};
use ecomminux_kernel::command::{CommandError, Database, Problems};
use ecomminux_kernel::money::{Amount, Currency, MoneyError};
use pricing::api::{Reason, current_prices};
use schemars::JsonSchema;
use serde::Serialize;

use crate::calculate::{Line, NotUsed, Running, calculate};
use crate::check::moment;
use crate::coupons::normal;
use crate::record::{DiscountRecord, KeptLine};
use crate::store;
use crate::store::coupons::KnownCode;

/// In a cart.
const MOST_CODES: usize = 10;

/// A cart with its discounts. The buyer pays `total` less `discount`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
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
    /// Promotions that need a code are left out if the cart does not have it.
    pub others: Vec<OtherPromotion>,
    /// In the order of the cart.
    pub codes: Vec<CodeResult>,
    /// The facts, for an order. Never for buyers.
    #[serde(skip)]
    pub record: DiscountRecord,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct Discount {
    pub promotion: i64,
    pub name: String,
    /// The coupon whose code was entered. `None` for a promotion that is for everybody.
    pub coupon: Option<i64>,
    pub amount: Amount,
    /// They add up to `amount`. Lines without a part are left out.
    pub lines: Vec<DiscountPart>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct DiscountPart {
    /// The place in the cart, from 0 on. A cart can have a variant twice.
    #[serde(skip)]
    pub line: usize,
    pub variant: i64,
    pub amount: Amount,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct OtherPromotion {
    pub promotion: i64,
    pub name: String,
    pub reason: NotUsed,
}

/// What became of a coupon code.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct CodeResult {
    /// In large letters.
    pub code: String,
    /// `None` if there is no such code. The same for the promotion.
    pub coupon: Option<i64>,
    pub promotion: Option<i64>,
    /// `None` if it counts.
    pub reason: Option<CodeNotUsed>,
}

/// Why a code does not count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CodeNotUsed {
    Unknown,
    Stopped,
    UsedUp,
    /// Its promotion is a draft, has not started or is over.
    NotRunning,
    /// A code before it has the same promotion.
    SamePromotion,
    /// Its promotion does not count.
    #[serde(untagged)]
    Promotion(NotUsed),
}

/// The codes as they are saved.
pub(crate) fn read_codes(codes: &[&str]) -> Result<Vec<String>, CommandError> {
    let codes: Vec<_> = codes.iter().map(|code| normal(code)).collect();
    let different: HashSet<_> = codes.iter().collect();
    let mut problems = Problems::default();
    if codes.len() > MOST_CODES {
        problems.add("codes", "too_many", "Enter at most 10 codes");
    } else if codes.iter().any(String::is_empty) {
        problems.add("codes", "invalid", "Enter codes with commas between them");
    } else if different.len() < codes.len() {
        problems.add("codes", "repeated", "Enter each code once");
    }
    problems.into_result()?;
    Ok(codes)
}

/// Finds the codes of a cart. A reason is there if a code cannot count, whatever is in the cart.
async fn find_codes(
    database: &Database,
    market: i64,
    codes: Vec<String>,
) -> Result<Vec<CodeResult>, CommandError> {
    if codes.is_empty() {
        return Ok(Vec::new());
    }
    let known = store::coupons::known(database.read(), market, &codes).await?;
    let known = known.into_iter().map(|one| (one.code.clone(), one));
    let known: HashMap<String, KnownCode> = known.collect();
    let mut promotions = HashSet::new();
    let results = codes.into_iter().map(|code| {
        let Some(one) = known.get(&code) else {
            return CodeResult {
                code,
                coupon: None,
                promotion: None,
                reason: Some(CodeNotUsed::Unknown),
            };
        };
        let reason = if one.stopped {
            Some(CodeNotUsed::Stopped)
        } else if one.used_up {
            Some(CodeNotUsed::UsedUp)
        } else if !promotions.insert(one.promotion_id) {
            Some(CodeNotUsed::SamePromotion)
        } else {
            None
        };
        CodeResult {
            code,
            coupon: Some(one.id),
            promotion: Some(one.promotion_id),
            reason,
        }
    });
    Ok(results.collect())
}

pub(crate) fn too_large() -> CommandError {
    let mut problems = Problems::default();
    problems.add("lines", "too_large", "The total of the cart is too large");
    CommandError::Invalid(problems)
}

fn keep(
    currency: Currency,
    lines: &[Line],
    reasons: Vec<(i64, Vec<Reason>)>,
    running: &[Running],
) -> DiscountRecord {
    // A product can be in many categories, and most of them have no promotion.
    let counts = |id: &i64| running.iter().any(|one| one.categories.contains(id));
    let lines = lines.iter().zip(reasons);
    let lines = lines.map(|(line, (variant, reasons))| {
        let mut line = line.clone();
        line.categories.retain(counts);
        KeptLine {
            variant,
            line,
            reasons,
        }
    });
    DiscountRecord {
        currency,
        lines: lines.collect(),
        promotions: running.to_vec(),
    }
}

pub(crate) async fn find(
    database: &Database,
    (market, group): (i64, Option<i64>),
    asked: &[(i64, u32)],
    codes: &[&str],
    at: Option<SystemTime>,
) -> Result<Discounts, CommandError> {
    let codes = read_codes(codes)?;
    let db = database.read();
    let all = markets(db).await?;
    let currency = all.iter().find(|known| known.id == market);
    let currency = currency.ok_or(CommandError::NotFound("market"))?.currency;
    // Pricing names the quantity, but here it is a field of the cart.
    let prices = current_prices(database, market, group, asked, at).await;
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
    let mut codes = find_codes(database, market, codes).await?;
    // The coupon of each promotion that may count with a code.
    let good = codes.iter().filter(|code| code.reason.is_none());
    let good = good.filter_map(|code| code.promotion.zip(code.coupon));
    let coupons: HashMap<i64, i64> = good.collect();
    let with_code: Vec<_> = coupons.keys().copied().collect();
    let running = store::running(db, market, at, &products, &categories, &with_code).await?;

    // The places in the cart of the lines that count.
    let mut places = Vec::new();
    let mut lines = Vec::new();
    let mut reasons = Vec::new();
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
        reasons.push((*variant, price.reasons.clone()));
    }
    // If all lines fit together, no discount can be too large.
    let total = Amount::sum(currency, lines.iter().map(|line| line.total));
    let total = total.map_err(|_| too_large())?;
    let wrong = |error: MoneyError| CommandError::internal(error.to_string());
    let found = calculate(currency, &lines, &running).map_err(wrong)?;

    let discounts_record = keep(currency, &lines, reasons, &running);

    for code in codes.iter_mut().filter(|code| code.reason.is_none()) {
        let is_own = |id: i64| Some(id) == code.promotion;
        let mut others = found.others.iter();
        if let Some((_, reason)) = others.find(|(promotion, _)| is_own(promotion.id)) {
            code.reason = Some(CodeNotUsed::Promotion(*reason));
        } else if !running.iter().any(|promotion| is_own(promotion.id)) {
            code.reason = Some(CodeNotUsed::NotRunning);
        }
    }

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
            coupon: coupons.get(&taken.promotion.id).copied(),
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
        codes,
        record: discounts_record,
    })
}
