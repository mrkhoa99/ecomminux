use catalog::api::{delivery_kinds, markets, variants_of_market, variants_of_product};
use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::{CommandError, Version};
use ecomminux_kernel::money::UnitPrice;
use serde::{Deserialize, Serialize};

use crate::store;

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
