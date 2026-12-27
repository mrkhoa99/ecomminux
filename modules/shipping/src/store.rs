//! The only place with SQL. Amounts are in the smallest unit of the currency.

use std::iter;

use ecomminux_kernel::command::{CommandError, Version};
use ecomminux_kernel::money::{Amount, Currency};
use sqlx::AssertSqlSafe;
use sqlx::postgres::{PgConnection, PgExecutor};

use crate::check::{Terms, WeightPrice};

#[derive(Clone, Debug)]
pub(crate) struct Method {
    pub(crate) id: i64,
    pub(crate) version: Version,
    pub(crate) market: i64,
    pub(crate) currency: Currency,
    pub(crate) code: String,
    pub(crate) terms: Terms,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    version: Version,
    market_id: i64,
    currency: Currency,
    code: String,
    name: String,
    active: bool,
    countries: Vec<String>,
    only_postcodes: Vec<String>,
    not_postcodes: Vec<String>,
    free_from: Option<i64>,
    limits: Vec<Option<i64>>,
    prices: Vec<i64>,
}

const COLUMNS: &str =
    "id, version, market_id, currency, code, name, active, countries, only_postcodes,
     not_postcodes, free_from, limits, prices";

impl From<Row> for Method {
    fn from(row: Row) -> Self {
        let money = |minor| Amount::from_minor(minor, row.currency);
        // The database has the numbers of `check`, so they fit.
        let grams = |grams| u32::try_from(grams).unwrap_or(u32::MAX);
        let rates = iter::zip(row.limits, row.prices).map(|(limit, price)| WeightPrice {
            up_to: limit.map(grams),
            price: money(price),
        });
        Self {
            id: row.id,
            version: row.version,
            market: row.market_id,
            currency: row.currency,
            code: row.code,
            terms: Terms {
                name: row.name,
                active: row.active,
                countries: row.countries,
                only_postcodes: row.only_postcodes,
                not_postcodes: row.not_postcodes,
                free_from: row.free_from.map(money),
                rates: rates.collect(),
            },
        }
    }
}

/// `$1` to `$8` in the order of the columns.
macro_rules! bind_terms {
    ($query:expr, $terms:expr) => {{
        let rates = $terms.rates.iter();
        let limits: Vec<_> = rates
            .clone()
            .map(|rate| rate.up_to.map(i64::from))
            .collect();
        let prices: Vec<_> = rates.map(|rate| rate.price.minor()).collect();
        $query
            .bind(&$terms.name)
            .bind($terms.active)
            .bind(&$terms.countries)
            .bind(&$terms.only_postcodes)
            .bind(&$terms.not_postcodes)
            .bind($terms.free_from.map(Amount::minor))
            .bind(limits)
            .bind(prices)
    }};
}

/// `None` if the market has a method with this code.
pub(crate) async fn add(
    db: &mut PgConnection,
    market: i64,
    currency: Currency,
    code: &str,
    terms: &Terms,
) -> Result<Option<(i64, Version)>, CommandError> {
    let sql = "INSERT INTO shipping.method (name, active, countries, only_postcodes, not_postcodes, free_from,
             limits, prices, market_id, currency, code)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
         ON CONFLICT ON CONSTRAINT method_code DO NOTHING RETURNING id, version";
    let row = bind_terms!(sqlx::query_as(sql), terms);
    let row = row.bind(market).bind(currency).bind(code);
    Ok(row.fetch_optional(db).await?)
}

pub(crate) async fn save(
    db: &mut PgConnection,
    id: i64,
    version: Version,
    terms: &Terms,
) -> Result<(), CommandError> {
    let sql =
        "UPDATE shipping.method SET name = $1, active = $2, countries = $3, only_postcodes = $4,
         not_postcodes = $5, free_from = $6, limits = $7, prices = $8, version = $10 WHERE id = $9";
    let row = bind_terms!(sqlx::query(sql), terms);
    row.bind(id).bind(version).execute(db).await?;
    Ok(())
}

pub(crate) async fn find(db: impl PgExecutor<'_>, id: i64) -> Result<Option<Method>, CommandError> {
    one(db, id, "").await
}

/// Nobody else can change it until the end of the command.
pub(crate) async fn lock(db: &mut PgConnection, id: i64) -> Result<Option<Method>, CommandError> {
    one(db, id, "FOR UPDATE").await
}

async fn one(
    db: impl PgExecutor<'_>,
    id: i64,
    lock: &'static str,
) -> Result<Option<Method>, CommandError> {
    let sql = format!("SELECT {COLUMNS} FROM shipping.method WHERE id = $1 {lock}");
    let row: Option<Row> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(db)
        .await?;
    Ok(row.map(Method::from))
}

pub(crate) async fn all(
    db: impl PgExecutor<'_>,
    market: Option<i64>,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<Method>, CommandError> {
    let sql = format!(
        "SELECT {COLUMNS} FROM shipping.method
         WHERE id > coalesce($1::bigint, 0) AND ($2::bigint IS NULL OR market_id = $2) ORDER BY id LIMIT $3"
    );
    let rows = sqlx::query_as(AssertSqlSafe(sql)).bind(after).bind(market);
    let rows: Vec<Row> = rows.bind(limit).fetch_all(db).await?;
    Ok(rows.into_iter().map(Method::from).collect())
}

/// The active methods of a market.
pub(crate) async fn active(
    db: impl PgExecutor<'_>,
    market: i64,
) -> Result<Vec<Method>, CommandError> {
    let sql = format!("SELECT {COLUMNS} FROM shipping.method WHERE market_id = $1 AND active");
    let rows = sqlx::query_as(AssertSqlSafe(sql)).bind(market);
    let rows: Vec<Row> = rows.fetch_all(db).await?;
    Ok(rows.into_iter().map(Method::from).collect())
}

/// The grams of these variants, in the order of their IDs. Those without a weight are left out.
pub(crate) async fn weights(
    db: impl PgExecutor<'_>,
    variants: &[i64],
) -> Result<Vec<(i64, u32)>, CommandError> {
    let sql = "SELECT variant_id, grams FROM shipping.weight WHERE variant_id = ANY($1) ORDER BY variant_id";
    let rows: Vec<(i64, i64)> = sqlx::query_as(sql).bind(variants).fetch_all(db).await?;
    let grams = |grams| u32::try_from(grams).unwrap_or(u32::MAX);
    Ok(rows.into_iter().map(|(id, own)| (id, grams(own))).collect())
}

/// Saves the weights, and takes away those with `None`. Gives the variants that have changed, in the order of their IDs.
pub(crate) async fn set_weights(
    db: &mut PgConnection,
    weights: &[(i64, Option<u32>)],
) -> Result<Vec<i64>, CommandError> {
    // One after the other, because two callers with the same variants could otherwise wait for each other.
    sqlx::raw_sql("LOCK TABLE shipping.weight IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *db)
        .await?;
    let set = weights
        .iter()
        .filter_map(|(id, grams)| Some((*id, i64::from((*grams)?))));
    let (ids, grams): (Vec<_>, Vec<_>) = set.unzip();
    let sql = "INSERT INTO shipping.weight AS old SELECT * FROM unnest($1::bigint[], $2::bigint[])
         ON CONFLICT (variant_id) DO UPDATE SET grams = excluded.grams WHERE old.grams <> excluded.grams
         RETURNING variant_id";
    let set = sqlx::query_scalar(sql).bind(ids).bind(grams);
    let mut changed: Vec<i64> = set.fetch_all(&mut *db).await?;
    let gone = weights.iter().filter(|(_, grams)| grams.is_none());
    let gone: Vec<_> = gone.map(|(id, _)| *id).collect();
    let sql = "DELETE FROM shipping.weight WHERE variant_id = ANY($1) RETURNING variant_id";
    changed.extend(
        sqlx::query_scalar::<_, i64>(sql)
            .bind(gone)
            .fetch_all(db)
            .await?,
    );
    changed.sort_unstable();
    Ok(changed)
}
