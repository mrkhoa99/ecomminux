//! What products cost, and until when.

use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, SystemTime};

use catalog::api::ShopProduct;
use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::CommandError;
use pricing::api::PricePeriod;
use serde_json::{Value, json};
use sqlx::PgConnection;

use crate::wanted::Wanted;

/// The periods of each variant and market.
pub(crate) type Periods = HashMap<(i64, i64), Vec<PricePeriod>>;

/// The lowest price of a product, until a moment. The next period begins there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Period {
    micros: Option<i64>,
    highest: Option<i64>,
    until: Option<SystemTime>,
}

/// `variants` are the periods of each variant that has any.
fn of_product(variants: &[&[PricePeriod]]) -> Vec<Period> {
    let moments = variants.iter().copied().flatten();
    let moments: BTreeSet<_> = moments.filter_map(|period| period.until).collect();
    let mut periods: Vec<Period> = Vec::new();
    for until in moments.into_iter().map(Some).chain([None]) {
        // The period of a variant that is not over before this moment.
        let price = |own: &&[PricePeriod]| {
            let mut own = own.iter();
            let period =
                own.find(|own| own.until.is_none_or(|end| until.is_some_and(|u| u <= end)));
            Some(period?.price?.micros())
        };
        let prices = || variants.iter().filter_map(price);
        let (micros, highest) = (prices().min(), prices().max());
        match periods.last_mut() {
            Some(last) if (last.micros, last.highest) == (micros, highest) => last.until = until,
            _ => periods.push(Period {
                micros,
                highest,
                until,
            }),
        }
    }
    periods
}

/// The start and end of each period, for a column with times.
fn times(ends: impl Iterator<Item = Option<SystemTime>>) -> impl Iterator<Item = (Value, Value)> {
    let mut start = json!("-infinity");
    ends.map(move |end| {
        let end = end.map_or(json!("infinity"), |end| json!(Time(end)));
        (std::mem::replace(&mut start, end.clone()), end)
    })
}

/// The rows of a product in `search.price` and in `search.variant_price`.
pub(crate) fn rows(product: &ShopProduct, periods: &Periods) -> (Vec<Value>, Vec<Value>) {
    let (mut of_product_rows, mut of_variants) = (Vec::new(), Vec::new());
    let markets: BTreeSet<_> = product.looks.iter().map(|look| look.market).collect();
    for market in markets {
        let mut all = Vec::new();
        for variant in &product.variants {
            let Some(own) = periods.get(&(variant.id, market)) else {
                continue;
            };
            all.push(own.as_slice());
            for (period, (start, end)) in own.iter().zip(times(own.iter().map(|own| own.until))) {
                of_variants.push(json!({
                    "product_id": product.id, "variant_id": variant.id, "market_id": market,
                    "starts_at": start, "ends_at": end,
                    "micros": period.price.map(|price| price.micros()),
                }));
            }
        }
        let own = of_product(&all);
        for (period, (start, end)) in own.iter().zip(times(own.iter().map(|own| own.until))) {
            of_product_rows.push(json!({
                "product_id": product.id, "market_id": market, "starts_at": start,
                "ends_at": end, "micros": period.micros, "highest": period.highest,
            }));
        }
    }
    (of_product_rows, of_variants)
}

/// The price of each of these products now, and whether another variant costs more. Those without a price are
/// left out.
pub(crate) async fn of_page(
    db: &mut PgConnection,
    wanted: &Wanted,
    products: &[i64],
) -> Result<HashMap<i64, (i64, bool)>, CommandError> {
    let sql = "SELECT product_id, micros, highest > micros FROM search.price
         WHERE slot = $1 AND market_id = $2 AND product_id = ANY ($3) AND micros IS NOT NULL
             AND starts_at <= now() AND ends_at > now()";
    let rows = sqlx::query_as(sql).bind(wanted.slot);
    let rows = rows.bind(wanted.channel.market).bind(products);
    let rows: Vec<(i64, i64, bool)> = rows.fetch_all(db).await?;
    let price = |(id, micros, varies)| (id, (micros, varies));
    Ok(rows.into_iter().map(price).collect())
}

/// How long it takes until a price in the market of this channel changes. The database calculates it, because the
/// clocks of the servers can differ.
pub(crate) async fn next_change(
    db: &mut PgConnection,
    wanted: &Wanted,
) -> Result<Option<Duration>, CommandError> {
    let sql = "SELECT (extract(epoch FROM min(ends_at) - now()) * 1000000)::bigint
         FROM search.variant_price
         WHERE slot = $1 AND market_id = $2 AND ends_at > now() AND ends_at < 'infinity'";
    let micros = sqlx::query_scalar(sql).bind(wanted.slot);
    let micros: Option<i64> = micros.bind(wanted.channel.market).fetch_one(db).await?;
    Ok(micros.map(|micros| Duration::from_micros(micros.unsigned_abs())))
}
