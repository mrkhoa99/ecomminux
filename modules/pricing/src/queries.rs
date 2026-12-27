use std::str::FromStr;
use std::time::SystemTime;

use catalog::api::{delivery_kinds, markets, variants, variants_of_market, variants_of_product};
use ecomminux_kernel::api::{Page, PageRequest, Read, Time};
use ecomminux_kernel::command::{CommandError, Version};
use ecomminux_kernel::money::UnitPrice;
use serde::{Deserialize, Serialize};

use crate::check::{Found, time};
use crate::{current, store};

/// How many variants are compared at once.
const PART: i64 = 5000;

#[derive(Deserialize)]
pub(crate) struct OneProduct {
    id: i64,
}

#[derive(Serialize)]
pub(crate) struct ProductPrices {
    variants: Vec<VariantPrices>,
}

#[derive(Serialize)]
struct VariantPrices {
    id: i64,
    sku: String,
    prices: Vec<MarketPrice>,
}

#[derive(Serialize)]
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

#[derive(Deserialize)]
pub(crate) struct OneMarket {
    market: i64,
}

#[derive(Serialize)]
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

#[derive(Deserialize)]
pub(crate) struct ListPriceLists {
    market: Option<i64>,
}

#[derive(Serialize)]
pub(crate) struct ListedPriceList {
    id: i64,
    version: Version,
    market: i64,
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
        name: list.name,
        starts_at: list.starts_at.map(time),
        ends_at: list.ends_at.map(time),
    });
    Ok(Page::new(lists.collect(), &page, |list| list.id))
}

#[derive(Deserialize)]
pub(crate) struct OneList {
    id: i64,
}

#[derive(Serialize)]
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

#[derive(Deserialize)]
pub(crate) struct OnePrice {
    market: i64,
    variant: i64,
    quantity: Option<u32>,
    at: Option<Time>,
}

#[derive(Serialize)]
pub(crate) struct Price {
    price: Option<UnitPrice>,
    list: Option<i64>,
    former: Option<UnitPrice>,
}

pub(crate) async fn current_price(read: Read<OnePrice>) -> Result<Price, CommandError> {
    let db = read.database.read();
    let OnePrice {
        market,
        variant,
        quantity,
        at,
    } = read.input;
    let mut found = Found::default();
    if quantity == Some(0) {
        found.add("quantity", "invalid", "Enter at least 1");
    }
    if at.is_some_and(|at| at.0 < SystemTime::now()) {
        found.add("at", "past", "Enter a time in the future, or none for now");
    }
    found.into_problems().into_result()?;
    if !markets(db).await?.iter().any(|known| known.id == market) {
        return Err(CommandError::NotFound("market"));
    }
    let kinds = delivery_kinds(read.database.hooks())?;
    if variants(db, &kinds, &[variant]).await?.is_empty() {
        return Err(CommandError::NotFound("variant"));
    }
    let asked = [(variant, quantity.unwrap_or(1))];
    let prices = current::find(db, market, &asked, at.map(|at| at.0)).await?;
    let price = prices.into_iter().next().flatten();
    Ok(Price {
        price: price.map(|price| price.price),
        list: price.and_then(|price| price.list),
        former: price.and_then(|price| price.former),
    })
}
