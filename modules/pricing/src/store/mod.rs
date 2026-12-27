//! The only place with SQL.
//!
//! Moments are microseconds since 1970. They come from the clock of the database, read after the locks, so that
//! they have the same order as the changes, also with several servers.

pub(crate) mod current;
pub(crate) mod lists;

use std::collections::HashMap;

use ecomminux_kernel::command::{CommandError, Version};
use ecomminux_kernel::money::{Currency, UnitPrice};
use sqlx::postgres::{PgConnection, PgExecutor};

/// A variant and a market.
pub(crate) type Place = (i64, i64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BasePrice {
    pub(crate) price: UnitPrice,
    pub(crate) version: Version,
}

type Row = (i64, i64, i64, Currency, Version);

fn from_row((variant, market, micros, currency, version): Row) -> (Place, BasePrice) {
    let price = UnitPrice::from_micros(micros, currency);
    ((variant, market), BasePrice { price, version })
}

fn apart(places: impl IntoIterator<Item = Place>) -> (Vec<i64>, Vec<i64>) {
    places.into_iter().unzip()
}

/// The prices that exist. Nobody else can change them until the end of the command.
pub(crate) async fn lock(
    db: &mut PgConnection,
    places: &[Place],
) -> Result<HashMap<Place, BasePrice>, CommandError> {
    let (variants, markets) = apart(places.iter().copied());
    // Always in the same order, so that two commands never wait for each other.
    let sql = "SELECT variant_id, market_id, micros, currency, version FROM pricing.base_price
         WHERE (variant_id, market_id) IN (SELECT * FROM unnest($1::bigint[], $2::bigint[]))
         ORDER BY variant_id, market_id FOR UPDATE";
    let rows: Vec<Row> = sqlx::query_as(sql)
        .bind(variants)
        .bind(markets)
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().map(from_row).collect())
}

pub(crate) async fn find(
    db: impl PgExecutor<'_>,
    variants: &[i64],
) -> Result<HashMap<Place, BasePrice>, CommandError> {
    let sql = "SELECT variant_id, market_id, micros, currency, version FROM pricing.base_price
         WHERE variant_id = ANY($1)";
    let rows: Vec<Row> = sqlx::query_as(sql).bind(variants).fetch_all(db).await?;
    Ok(rows.into_iter().map(from_row).collect())
}

pub(crate) async fn of_variants(
    db: impl PgExecutor<'_>,
    market: i64,
    variants: &[i64],
) -> Result<Vec<Option<UnitPrice>>, CommandError> {
    let sql =
        "SELECT p.micros, p.currency FROM unnest($2::bigint[]) WITH ORDINALITY AS n (id, place)
         LEFT JOIN pricing.base_price p ON p.variant_id = n.id AND p.market_id = $1
         ORDER BY n.place";
    let rows = sqlx::query_as(sql).bind(market).bind(variants);
    let rows: Vec<(Option<i64>, Option<Currency>)> = rows.fetch_all(db).await?;
    let price = |(micros, currency): (Option<i64>, _)| micros.zip(currency);
    let prices = rows.into_iter().map(price);
    Ok(prices
        .map(|price| price.map(|(micros, currency)| UnitPrice::from_micros(micros, currency)))
        .collect())
}

/// The present. Read it after the locks.
pub(crate) async fn now(db: &mut PgConnection) -> Result<i64, CommandError> {
    let sql = "SELECT (extract(epoch FROM clock_timestamp()) * 1000000)::bigint";
    Ok(sqlx::query_scalar(sql).fetch_one(db).await?)
}

/// Keeps what these prices were until now, for former prices.
async fn keep_past(
    db: &mut PgConnection,
    places: impl IntoIterator<Item = Place>,
    now: i64,
) -> Result<(), CommandError> {
    let (variants, markets) = apart(places);
    let sql = "INSERT INTO pricing.past_price
             (variant_id, market_id, micros, currency, counted_from, counted_until)
         SELECT p.variant_id, p.market_id, p.micros, p.currency, p.since, n.now
         FROM pricing.base_price p,
             (SELECT timestamptz 'epoch' + interval '1 microsecond' * $3 AS now) n
         WHERE (p.variant_id, p.market_id) IN (SELECT * FROM unnest($1::bigint[], $2::bigint[]))
             AND p.since < n.now";
    let keep = sqlx::query(sql).bind(variants).bind(markets).bind(now);
    keep.execute(db).await?;
    Ok(())
}

/// Sets and removes prices that are locked, and adds new ones. Gives the new versions, or `None` if somebody
/// else was faster to add one. Then nothing may be saved.
pub(crate) async fn save(
    db: &mut PgConnection,
    before: &HashMap<Place, BasePrice>,
    changes: &[(Place, Option<UnitPrice>)],
) -> Result<Option<HashMap<Place, Version>>, CommandError> {
    let now = now(db).await?;
    let places = changes.iter().map(|(place, _)| *place);
    let old: Vec<_> = places.filter(|place| before.contains_key(place)).collect();
    if !old.is_empty() {
        keep_past(db, old, now).await?;
    }
    let gone = changes.iter().filter(|(_, price)| price.is_none());
    let (variants, markets) = apart(gone.map(|(place, _)| *place));
    if !variants.is_empty() {
        let sql = "DELETE FROM pricing.base_price
             WHERE (variant_id, market_id) IN (SELECT * FROM unnest($1::bigint[], $2::bigint[]))";
        let delete = sqlx::query(sql).bind(variants).bind(markets);
        delete.execute(&mut *db).await?;
    }
    let set = changes
        .iter()
        .filter_map(|(place, price)| Some((*place, (*price)?)));
    let (known, new): (Vec<_>, Vec<_>) = set.partition(|(place, _)| before.contains_key(place));
    let update = "UPDATE pricing.base_price p
         SET micros = n.micros, currency = n.currency, version = nextval('pricing.price_version'),
             since = timestamptz 'epoch' + interval '1 microsecond' * $5
         FROM unnest($1::bigint[], $2::bigint[], $3::bigint[], $4::text[])
             AS n (variant_id, market_id, micros, currency)
         WHERE p.variant_id = n.variant_id AND p.market_id = n.market_id
         RETURNING p.variant_id, p.market_id, p.version";
    let insert = "INSERT INTO pricing.base_price (variant_id, market_id, micros, currency, since)
         SELECT n.*, timestamptz 'epoch' + interval '1 microsecond' * $5
         FROM unnest($1::bigint[], $2::bigint[], $3::bigint[], $4::text[])
             AS n (variant_id, market_id, micros, currency) ORDER BY variant_id, market_id
         ON CONFLICT DO NOTHING RETURNING variant_id, market_id, version";
    let mut versions = HashMap::new();
    for (sql, prices) in [(update, known), (insert, new)] {
        if prices.is_empty() {
            continue;
        }
        let (variants, markets) = apart(prices.iter().map(|(place, _)| *place));
        let micros: Vec<_> = prices.iter().map(|(_, price)| price.micros()).collect();
        let currencies = prices.iter().map(|(_, price)| price.currency().code());
        let saved: Vec<(i64, i64, Version)> = sqlx::query_as(sql)
            .bind(variants)
            .bind(markets)
            .bind(micros)
            .bind(currencies.collect::<Vec<_>>())
            .bind(now)
            .fetch_all(&mut *db)
            .await?;
        if saved.len() != prices.len() {
            return Ok(None);
        }
        let saved = saved.into_iter();
        versions.extend(saved.map(|(variant, market, version)| ((variant, market), version)));
    }
    Ok(Some(versions))
}
