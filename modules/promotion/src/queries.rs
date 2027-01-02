use std::collections::HashSet;
use std::time::SystemTime;

use ecomminux_kernel::api::{Page, PageRequest, Read, Time};
use ecomminux_kernel::command::{CommandError, Problems, Version};
use ecomminux_kernel::money::Amount;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::calculate::Kind;
use crate::cart::{self, Discounts};
use crate::check::{percent_text, time};
use crate::store::{self, Promotion};

#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedPromotion {
    id: i64,
    version: Version,
    market: i64,
    name: String,
    starts_at: Option<Time>,
    ends_at: Option<Time>,
    percent: Option<String>,
    amount: Option<Amount>,
    buy: Option<u32>,
    free: Option<u32>,
    minimum: Option<Amount>,
    most: Option<Amount>,
    combines: bool,
    needs_code: bool,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct WholePromotion {
    #[serde(flatten)]
    listed: ListedPromotion,
    products: Vec<i64>,
    categories: Vec<i64>,
}

impl From<Promotion> for WholePromotion {
    fn from(promotion: Promotion) -> Self {
        let terms = promotion.terms;
        let (mut percent, mut amount, mut pieces) = (None, None, None);
        match terms.kind {
            Kind::Percent(rate) => percent = Some(percent_text(rate)),
            Kind::Amount(value) => amount = Some(value),
            Kind::Pieces { buy, free } => pieces = Some((buy, free)),
        }
        Self {
            listed: ListedPromotion {
                id: promotion.id,
                version: promotion.version,
                market: promotion.market,
                name: terms.name,
                starts_at: terms.starts_at.map(time),
                ends_at: terms.ends_at.map(time),
                percent,
                amount,
                buy: pieces.map(|(buy, _)| buy),
                free: pieces.map(|(_, free)| free),
                minimum: terms.minimum,
                most: terms.most,
                combines: terms.combines,
                needs_code: promotion.needs_code,
            },
            products: terms.products,
            categories: terms.categories,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OnePromotion {
    id: i64,
}

pub(crate) async fn promotion(read: Read<OnePromotion>) -> Result<WholePromotion, CommandError> {
    let found = store::find(read.database.read(), read.input.id).await?;
    let found = found.ok_or(CommandError::NotFound("promotion"))?;
    Ok(found.into())
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ListPromotions {
    /// The ID of a market. Only its promotions.
    market: Option<i64>,
}

pub(crate) async fn list_promotions(
    read: Read<ListPromotions>,
    page: PageRequest,
) -> Result<Page<ListedPromotion>, CommandError> {
    let (after, limit) = (page.after()?, page.one_more());
    let found = store::all(read.database.read(), read.input.market, after, limit).await?;
    let found = found.into_iter();
    let found = found.map(|promotion| WholePromotion::from(promotion).listed);
    Ok(Page::new(found.collect(), &page, |promotion| promotion.id))
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedCoupon {
    id: i64,
    version: Version,
    code: String,
    uses: Option<u32>,
    used: u32,
    stopped: bool,
}

pub(crate) async fn list_coupons(
    read: Read<OnePromotion>,
    page: PageRequest,
) -> Result<Page<ListedCoupon>, CommandError> {
    let (db, id) = (read.database.read(), read.input.id);
    let promotion = store::coupons::promotion(db, id).await?;
    promotion.ok_or(CommandError::NotFound("promotion"))?;
    let (after, limit) = (page.after()?, page.one_more());
    let found = store::coupons::of_promotion(db, id, after, limit).await?;
    // Numbers of this size are numbers in JSON, and IDs are text.
    let number = |uses: i64| u32::try_from(uses).unwrap_or(u32::MAX);
    let found = found.into_iter().map(|coupon| ListedCoupon {
        id: coupon.id,
        version: coupon.version,
        code: coupon.code,
        uses: coupon.uses.map(number),
        used: number(coupon.used),
        stopped: coupon.stopped,
    });
    Ok(Page::new(found.collect(), &page, |coupon| coupon.id))
}

/// The largest cart that staff can try.
const MOST_LINES: usize = 100;

#[derive(Deserialize, JsonSchema)]
pub(crate) struct TryCart {
    market: i64,
    /// Such as `11:2,12:1`.
    lines: Option<String>,
    /// With commas between them.
    codes: Option<String>,
    at: Option<Time>,
}

fn read_lines(text: &str, problems: &mut Problems) -> Vec<(i64, u32)> {
    let mut problem = |code, message| {
        problems.add("lines", code, message);
        Vec::new()
    };
    if text.is_empty() {
        return problem(
            "required",
            "Enter variants and quantities, such as 11:2,12:1",
        );
    }
    if text.split(',').count() > MOST_LINES {
        return problem("too_many", "Enter at most 100 lines");
    }
    let line = |text: &str| {
        let (variant, quantity) = text.split_once(':')?;
        let variant = variant.parse().ok().filter(|id: &i64| *id > 0);
        let quantity = quantity.parse().ok().filter(|pieces: &u32| *pieces > 0);
        variant.zip(quantity)
    };
    let Some(lines) = text.split(',').map(line).collect::<Option<Vec<_>>>() else {
        return problem(
            "invalid",
            "Enter variants and quantities, such as 11:2,12:1",
        );
    };
    let variants: HashSet<_> = lines.iter().map(|(variant, _)| variant).collect();
    if variants.len() < lines.len() {
        return problem("repeated", "Enter each variant once");
    }
    lines
}

/// The discounts that a cart would have.
pub(crate) async fn try_cart(read: Read<TryCart>) -> Result<Discounts, CommandError> {
    let input = &read.input;
    let mut problems = Problems::default();
    let lines = read_lines(input.lines.as_deref().unwrap_or_default(), &mut problems);
    if input.at.is_some_and(|at| at.0 < SystemTime::now()) {
        let message = "Enter a time in the future, or none for now";
        problems.add("at", "past", message);
    }
    problems.into_result()?;
    let at = input.at.map(|at| at.0);
    let codes = input.codes.iter().flat_map(|codes| codes.split(','));
    let codes: Vec<_> = codes.collect();
    cart::find(&read.database, (input.market, None), &lines, &codes, at).await
}
