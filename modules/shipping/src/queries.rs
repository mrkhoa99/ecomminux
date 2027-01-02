use std::collections::HashSet;

use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::{CommandError, Version};
use ecomminux_kernel::money::Amount;
use pricing::api::current_prices;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::check::WeightPrice;
use crate::commands::MOST_WEIGHTS;
use crate::rates::{self, Address, Goods, Offer, too_large, wrong};
use crate::store::{self, Method};

#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedMethod {
    id: i64,
    version: Version,
    market: i64,
    code: String,
    name: String,
    active: bool,
    countries: Vec<String>,
    only_postcodes: Vec<String>,
    not_postcodes: Vec<String>,
    free_from: Option<Amount>,
    rates: Vec<WeightPrice>,
}

impl From<Method> for ListedMethod {
    fn from(method: Method) -> Self {
        let terms = method.terms;
        Self {
            id: method.id,
            version: method.version,
            market: method.market,
            code: method.code,
            name: terms.name,
            active: terms.active,
            countries: terms.countries,
            only_postcodes: terms.only_postcodes,
            not_postcodes: terms.not_postcodes,
            free_from: terms.free_from,
            rates: terms.rates,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneMethod {
    id: i64,
}

pub(crate) async fn method(read: Read<OneMethod>) -> Result<ListedMethod, CommandError> {
    let found = store::find(read.database.read(), read.input.id).await?;
    let found = found.ok_or(CommandError::NotFound("method"))?;
    Ok(found.into())
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ListMethods {
    /// The ID of a market. Only its shipping methods.
    market: Option<i64>,
}

pub(crate) async fn list_methods(
    read: Read<ListMethods>,
    page: PageRequest,
) -> Result<Page<ListedMethod>, CommandError> {
    let (after, limit) = (page.after()?, page.one_more());
    let found = store::all(read.database.read(), read.input.market, after, limit).await?;
    let found = found.into_iter().map(ListedMethod::from).collect();
    Ok(Page::new(found, &page, |method| method.id))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct SomeVariants {
    /// With commas between them.
    variants: Option<String>,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Weights {
    weights: Vec<Weight>,
}

#[derive(Serialize, JsonSchema)]
struct Weight {
    variant: i64,
    grams: u32,
}

pub(crate) async fn weights(read: Read<SomeVariants>) -> Result<Weights, CommandError> {
    let text = read.input.variants.as_deref().unwrap_or_default();
    let problem = |code, message| Err(wrong("variants", code, message));
    if text.is_empty() {
        return problem("required", "Enter variants, such as 11,12");
    }
    if text.split(',').count() > MOST_WEIGHTS {
        return problem("too_many", "Enter at most 1000 variants");
    }
    let ids: Result<Vec<i64>, _> = text.split(',').map(str::parse).collect();
    let Ok(ids) = ids else {
        return problem("invalid", "Enter variants, such as 11,12");
    };
    let found = store::weights(read.database.read(), &ids).await?;
    let weight = |(variant, grams)| Weight { variant, grams };
    let weights = found.into_iter().map(weight).collect();
    Ok(Weights { weights })
}

/// The most that staff can try.
const MOST_LINES: usize = 100;

#[derive(Deserialize, JsonSchema)]
pub(crate) struct TryAddress {
    market: i64,
    /// Such as `11:2,12:1`.
    lines: Option<String>,
    /// Two letters, such as `FR`.
    country: Option<String>,
    /// Some methods go only to some postcodes.
    postcode: Option<String>,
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

/// The methods that these variants would get, with their prices of now.
pub(crate) async fn try_address(read: Read<TryAddress>) -> Result<Offer, CommandError> {
    let (input, database) = (read.input, &read.database);
    let lines = read_lines(input.lines.as_deref().unwrap_or_default())?;
    // Pricing names the quantity, but here it is a field of the lines.
    let prices = current_prices(database, input.market, None, &lines, None).await;
    let prices = prices.map_err(|error| match error {
        CommandError::Invalid(_) => too_large(),
        other => other,
    })?;
    let all = catalog::api::markets(database.read()).await?;
    let market = all.iter().find(|market| market.id == input.market);
    let currency = market.ok_or(CommandError::NotFound("market"))?.currency;
    let goods = lines
        .iter()
        .zip(prices)
        .map(|((variant, quantity), price)| Goods {
            variant: *variant,
            quantity: *quantity,
            // Without a price, nobody can buy it, so it must not make anything free.
            value: price.map_or(Amount::zero(currency), |price| price.total),
        });
    let goods: Vec<_> = goods.collect();
    let address = Address {
        country: input.country.unwrap_or_default(),
        postcode: input.postcode,
    };
    rates::find(database, input.market, &goods, &address).await
}
