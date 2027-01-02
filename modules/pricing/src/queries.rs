use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use std::time::SystemTime;

use catalog::api::{
    ChannelCode, delivery_kinds, markets, open_channel, variants, variants_of_channel,
    variants_of_market, variants_of_product,
};
use customer::api::group_exists;
use ecomminux_kernel::api::{Page, PageRequest, Read, Time};
use ecomminux_kernel::command::{CommandError, Version};
use ecomminux_kernel::money::{Amount, UnitPrice};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::buyer_group;
use crate::calculate::Reason;
use crate::check::{Found, time};
use crate::{current, store};

/// How many variants are compared at once.
const PART: i64 = 5000;

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneProduct {
    id: i64,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ProductPrices {
    variants: Vec<VariantPrices>,
}

#[derive(Serialize, JsonSchema)]
struct VariantPrices {
    id: i64,
    sku: String,
    prices: Vec<MarketPrice>,
}

#[derive(Serialize, JsonSchema)]
struct MarketPrice {
    market: i64,
    price: UnitPrice,
    version: Version,
}

/// All base prices of a product. A market that is not there has none.
pub(crate) async fn prices_of_product(
    read: Read<OneProduct>,
) -> Result<ProductPrices, CommandError> {
    let db = read.database.read();
    let kinds = delivery_kinds(read.database.hooks())?;
    let variants = variants_of_product(db, &kinds, read.input.id).await?;
    if variants.is_empty() {
        return Err(CommandError::NotFound("product"));
    }
    let ids: Vec<_> = variants.iter().map(|variant| variant.id).collect();
    let mut saved: Vec<_> = store::find(db, &ids).await?.into_iter().collect();
    saved.sort_unstable_by_key(|(place, _)| *place);
    let variants = variants.into_iter().map(|variant| {
        let start = saved.partition_point(|((id, _), _)| *id < variant.id);
        let own = saved[start..].iter();
        let own = own.take_while(|((id, _), _)| *id == variant.id);
        let prices = own.map(|((_, market), saved)| MarketPrice {
            market: *market,
            price: saved.price,
            version: saved.version,
        });
        VariantPrices {
            id: variant.id,
            prices: prices.collect(),
            sku: variant.sku,
        }
    });
    let variants = variants.collect();
    Ok(ProductPrices { variants })
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneMarket {
    market: i64,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct MissingPrice {
    variant: i64,
    product: i64,
    sku: String,
}

/// The variants that could be sold in a market if they had a price.
pub(crate) async fn list_missing_prices(
    read: Read<OneMarket>,
    page: PageRequest,
) -> Result<Page<MissingPrice>, CommandError> {
    let db = read.database.read();
    let market = read.input.market;
    if !markets(db).await?.iter().any(|known| known.id == market) {
        return Err(CommandError::NotFound("market"));
    }
    let kinds = delivery_kinds(read.database.hooks())?;
    let wanted = usize::try_from(page.one_more()).unwrap_or(usize::MAX);
    let mut after = page.after()?.unwrap_or(0);
    let mut missing = Vec::new();
    // The catalog does not know prices, so this takes away those with one, until the page is full.
    while missing.len() < wanted {
        let part = variants_of_market(db, &kinds, market, after, PART).await?;
        let Some(last) = part.last() else { break };
        after = last.id;
        let ids: Vec<_> = part.iter().map(|variant| variant.id).collect();
        let prices = store::of_variants(db, market, &ids).await?;
        let without = part.into_iter().zip(prices);
        let without = without.filter(|(_, price)| price.is_none());
        missing.extend(without.map(|(variant, _)| MissingPrice {
            variant: variant.id,
            product: variant.product_id,
            sku: variant.sku,
        }));
    }
    missing.truncate(wanted);
    Ok(Page::new(missing, &page, |missing| missing.variant))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ListPriceLists {
    /// The ID of a market. Only its price lists.
    market: Option<i64>,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedPriceList {
    id: i64,
    version: Version,
    market: i64,
    group: Option<i64>,
    name: String,
    starts_at: Option<Time>,
    ends_at: Option<Time>,
}

pub(crate) async fn list_price_lists(
    read: Read<ListPriceLists>,
    page: PageRequest,
) -> Result<Page<ListedPriceList>, CommandError> {
    let db = read.database.read();
    let (after, limit) = (page.after()?, page.one_more());
    let lists = store::lists::all(db, read.input.market, after, limit).await?;
    let lists = lists.into_iter().map(|list| ListedPriceList {
        id: list.id,
        version: list.version,
        market: list.market,
        group: list.group,
        name: list.name,
        starts_at: list.starts_at.map(time),
        ends_at: list.ends_at.map(time),
    });
    Ok(Page::new(lists.collect(), &page, |list| list.id))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneList {
    id: i64,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedPrice {
    variant: i64,
    quantity: u32,
    price: UnitPrice,
    version: Version,
}

/// The variant and the quantity of the last price on a page.
struct Place(i64, u32);

impl FromStr for Place {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let (variant, quantity) = text.split_once(' ').ok_or(())?;
        let variant = variant.parse().map_err(|_| ())?;
        Ok(Self(variant, quantity.parse().map_err(|_| ())?))
    }
}

pub(crate) async fn list_list_prices(
    read: Read<OneList>,
    page: PageRequest,
) -> Result<Page<ListedPrice>, CommandError> {
    let db = read.database.read();
    let id = read.input.id;
    if !store::lists::exists(db, id).await? {
        return Err(CommandError::NotFound("price list"));
    }
    let Place(variant, quantity) = page.after()?.unwrap_or(Place(0, 0));
    let prices = store::lists::prices(db, id, (variant, quantity), page.one_more()).await?;
    let prices = prices.into_iter().map(|one| ListedPrice {
        variant: one.step.0,
        quantity: one.step.1,
        price: one.price,
        version: one.version,
    });
    let place = |one: &ListedPrice| format!("{} {}", one.variant, one.quantity);
    Ok(Page::new(prices.collect(), &page, place))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OnePrice {
    market: i64,
    variant: i64,
    /// How many pieces, because more can be cheaper. Without it, 1.
    #[schemars(range(min = 1))]
    quantity: Option<u32>,
    /// As a customer in this group. Without it, as a guest.
    group: Option<i64>,
    at: Option<Time>,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Price {
    price: Option<UnitPrice>,
    total: Option<Amount>,
    list: Option<i64>,
    former: Option<UnitPrice>,
    reasons: Vec<Reason>,
}

pub(crate) async fn current_price(read: Read<OnePrice>) -> Result<Price, CommandError> {
    let db = read.database.read();
    let OnePrice {
        market,
        variant,
        quantity,
        group,
        at,
    } = read.input;
    let mut found = Found::default();
    let quantity = found.quantity(quantity);
    if at.is_some_and(|at| at.0 < SystemTime::now()) {
        found.add("at", "past", "Enter a time in the future, or none for now");
    }
    found.into_problems().into_result()?;
    if !markets(db).await?.iter().any(|known| known.id == market) {
        return Err(CommandError::NotFound("market"));
    }
    if let Some(group) = group
        && !group_exists(db, group).await?
    {
        return Err(CommandError::NotFound("customer group"));
    }
    let kinds = delivery_kinds(read.database.hooks())?;
    if variants(db, &kinds, &[variant]).await?.is_empty() {
        return Err(CommandError::NotFound("variant"));
    }
    let asked = [(variant, quantity)];
    let prices = current::find(&read.database, (market, group), &asked, at.map(|at| at.0)).await?;
    let price = prices.into_iter().next().flatten();
    Ok(Price {
        price: price.as_ref().map(|price| price.price),
        total: price.as_ref().map(|price| price.total),
        list: price.as_ref().and_then(|price| price.list),
        former: price.as_ref().and_then(|price| price.former),
        reasons: price.map(|price| price.reasons).unwrap_or_default(),
    })
}

/// Enough for a product page or a cart.
const MOST_VARIANTS: usize = 100;

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ManyPrices {
    /// The code of a channel, such as `eu_web`.
    channel: ChannelCode,
    /// IDs with commas between them.
    variants: Option<String>,
    /// How many pieces of each, because more can be cheaper. Without it, 1.
    #[schemars(range(min = 1))]
    quantity: Option<u32>,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ShopperPrices {
    prices: Vec<ShopperPrice>,
}

/// Says nothing about lists and reasons, which are for staff.
#[derive(Serialize, JsonSchema)]
struct ShopperPrice {
    variant: i64,
    price: Option<UnitPrice>,
    total: Option<Amount>,
    former: Option<UnitPrice>,
}

fn variant_ids(text: &str, found: &mut Found) -> Vec<i64> {
    let mut problem = |code, message| {
        found.add("variants", code, message);
        Vec::new()
    };
    if text.is_empty() {
        return problem("required", "Enter the IDs of variants");
    }
    if text.split(',').count() > MOST_VARIANTS {
        return problem("too_many", "Enter at most 100 variants");
    }
    let ids = text.split(',').map(str::parse);
    let ids = ids.collect::<Result<Vec<i64>, _>>().ok();
    let Some(ids) = ids.filter(|ids| ids.iter().all(|id| *id > 0)) else {
        return problem("invalid", "Enter IDs with commas between them");
    };
    if ids.iter().collect::<HashSet<_>>().len() < ids.len() {
        return problem("repeated", "Enter each variant once");
    }
    ids
}

/// A variant that is hidden or unknown looks like one without a price. Otherwise a visitor could find out what will come.
pub(crate) async fn prices_for_shoppers(
    read: Read<ManyPrices>,
) -> Result<ShopperPrices, CommandError> {
    let (database, input) = (&read.database, &read.input);
    let mut found = Found::default();
    let ids = variant_ids(input.variants.as_deref().unwrap_or_default(), &mut found);
    let quantity = found.quantity(input.quantity);
    found.into_problems().into_result()?;
    let channel = open_channel(database, &input.channel, None).await?;
    let kinds = delivery_kinds(database.hooks())?;
    let there = variants_of_channel(database.read(), &kinds, channel.id, &ids).await?;
    let asked: Vec<_> = there.iter().map(|own| (own.id, quantity)).collect();
    let group = buyer_group(database, &read.caller).await?;
    let prices = current::find(database, (channel.market, group), &asked, None).await?;
    let known = asked.iter().map(|(variant, _)| *variant).zip(prices);
    let mut known: HashMap<_, _> = known.collect();
    let price = |variant| {
        let price = known.remove(&variant).flatten();
        ShopperPrice {
            variant,
            price: price.as_ref().map(|price| price.price),
            total: price.as_ref().map(|price| price.total),
            former: price.and_then(|price| price.former),
        }
    };
    let prices = ids.into_iter().map(price).collect();
    Ok(ShopperPrices { prices })
}
