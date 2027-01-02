use std::collections::HashSet;
use std::time::SystemTime;

use ecomminux_kernel::api::{Page, PageRequest, Read, Time};
use ecomminux_kernel::command::{CommandError, Version};
use ecomminux_kernel::money::Amount;
use pricing::api::current_prices;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::commands::{MOST_PRODUCTS, NewTaxRate};
use crate::store::{self, Country};
use crate::taxes::{self, Address, Order, OrderTax, TaxLine, percent, too_large, wrong};

#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedCountry {
    #[serde(skip)]
    id: i64,
    country: String,
    version: Version,
    rates: Vec<NewTaxRate>,
}

impl From<Country> for ListedCountry {
    fn from(country: Country) -> Self {
        let rates = country.rates.into_iter().map(|one| NewTaxRate {
            class: one.class,
            percent: percent(one.rate),
            starts_at: one.starts_at.map(Time),
        });
        Self {
            id: country.id,
            country: country.country,
            version: country.version,
            rates: rates.collect(),
        }
    }
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneCountry {
    /// Two letters, such as `FR`.
    country: String,
}

pub(crate) async fn country(read: Read<OneCountry>) -> Result<ListedCountry, CommandError> {
    let found = store::country(read.database.read(), &read.input.country).await?;
    let found = found.ok_or(CommandError::NotFound("tax rates"))?;
    Ok(found.into())
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ListCountries {}

pub(crate) async fn list_countries(
    read: Read<ListCountries>,
    page: PageRequest,
) -> Result<Page<ListedCountry>, CommandError> {
    let (after, limit) = (page.after()?, page.one_more());
    let found = store::countries(read.database.read(), after, limit).await?;
    let found = found.into_iter().map(ListedCountry::from).collect();
    Ok(Page::new(found, &page, |country| country.id))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneMarket {
    market: i64,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct MarketSettings {
    market: i64,
    version: Version,
    prices_include_tax: bool,
    shipping_class: Option<String>,
}

pub(crate) async fn market(read: Read<OneMarket>) -> Result<MarketSettings, CommandError> {
    let market = read.input.market;
    let found = store::market(read.database.read(), market).await?;
    let (version, found) = found.ok_or(CommandError::NotFound("tax settings"))?;
    Ok(MarketSettings {
        market,
        version,
        prices_include_tax: found.prices_include_tax,
        shipping_class: found.shipping_class,
    })
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct SomeProducts {
    /// With commas between them.
    products: Option<String>,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Classes {
    products: Vec<ProductClass>,
}

#[derive(Serialize, JsonSchema)]
struct ProductClass {
    product: i64,
    class: String,
}

pub(crate) async fn products(read: Read<SomeProducts>) -> Result<Classes, CommandError> {
    let text = read.input.products.as_deref().unwrap_or_default();
    let problem = |code, message| Err(wrong("products", code, message));
    if text.is_empty() {
        return problem("required", "Enter products, such as 7,8");
    }
    if text.split(',').count() > MOST_PRODUCTS {
        return problem("too_many", "Enter at most 1000 products");
    }
    let ids: Result<Vec<i64>, _> = text.split(',').map(str::parse).collect();
    let Ok(ids) = ids else {
        return problem("invalid", "Enter products, such as 7,8");
    };
    let found = store::classes(read.database.read(), &ids).await?;
    let class = |(product, class)| ProductClass { product, class };
    let products = found.into_iter().map(class).collect();
    Ok(Classes { products })
}

/// The most that staff can try.
const MOST_LINES: usize = 100;

#[derive(Deserialize, JsonSchema)]
pub(crate) struct TryLines {
    market: i64,
    /// Such as `11:2,12:1`.
    lines: Option<String>,
    /// Where the goods go: two letters, such as `FR`.
    country: Option<String>,
    /// What it costs, in the currency of the market.
    shipping: Option<String>,
    at: Option<Time>,
}

fn read_lines(text: &str) -> Result<Vec<(i64, u32)>, CommandError> {
    let problem = |code, message| Err(wrong("lines", code, message));
    let example = "Enter variants and quantities, such as 11:2,12:1";
    if text.is_empty() {
        return problem("required", example);
    }
    if text.split(',').count() > MOST_LINES {
        return problem("too_many", "Enter at most 100 lines");
    }
    let line = |text: &str| {
        let (variant, quantity) = text.split_once(':')?;
        let variant = variant.parse().ok()?;
        let quantity = quantity.parse().ok().filter(|pieces: &u32| *pieces > 0);
        Some((variant, quantity?))
    };
    let Some(lines) = text.split(',').map(line).collect::<Option<Vec<_>>>() else {
        return problem("invalid", example);
    };
    let variants: HashSet<_> = lines.iter().map(|(variant, _)| variant).collect();
    if variants.len() < lines.len() {
        return problem("repeated", "Enter each variant once");
    }
    Ok(lines)
}

/// The tax of these variants, with their prices of now or of a later moment.
pub(crate) async fn try_lines(read: Read<TryLines>) -> Result<OrderTax, CommandError> {
    let (input, database) = (read.input, &read.database);
    let lines = read_lines(input.lines.as_deref().unwrap_or_default())?;
    let at = input.at.map(|at| at.0);
    if at.is_some_and(|at| at < SystemTime::now()) {
        let message = "Enter a time in the future, or none for now";
        return Err(wrong("at", "past", message));
    }
    let all = catalog::api::markets(database.read()).await?;
    let market = all.iter().find(|market| market.id == input.market);
    let currency = market.ok_or(CommandError::NotFound("market"))?.currency;
    let shipping = match input.shipping {
        None => None,
        Some(text) => {
            let amount = Amount::parse(&text, currency).ok();
            let amount = amount.filter(|amount| amount.minor() >= 0);
            let message = "Enter an amount, such as 4.90";
            Some(amount.ok_or_else(|| wrong("shipping", "invalid", message))?)
        }
    };
    // Pricing names the quantity, but here it is a field of the lines.
    let prices = current_prices(database, input.market, None, &lines, at).await;
    let prices = prices.map_err(|error| match error {
        CommandError::Invalid(_) => too_large(),
        other => other,
    })?;
    let lines = lines
        .iter()
        .zip(prices)
        .map(|((variant, _), price)| TaxLine {
            variant: *variant,
            // Without a price, nobody can buy it.
            value: price.map_or(Amount::zero(currency), |price| price.total),
        });
    let order = Order {
        market: input.market,
        address: Address {
            country: input.country.unwrap_or_default(),
            postcode: None,
        },
        lines: lines.collect(),
        shipping,
        at,
    };
    taxes::find(database, &order).await
}
