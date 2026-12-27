//! The only place with SQL.

use std::time::{Duration, SystemTime};

use ecomminux_kernel::command::{CommandError, Version};
use ecomminux_kernel::money::Rate;
use sqlx::AssertSqlSafe;
use sqlx::postgres::{PgConnection, PgExecutor};

use crate::calculate::{ClassRate, STANDARD};

#[derive(Clone, Debug)]
pub(crate) struct Country {
    pub(crate) id: i64,
    pub(crate) version: Version,
    pub(crate) country: String,
    /// Sorted by class and start.
    pub(crate) rates: Vec<ClassRate>,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    version: Version,
    country: String,
    classes: Vec<String>,
    percents: Vec<i64>,
    starts: Vec<Option<i64>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    pub(crate) prices_include_tax: bool,
    pub(crate) shipping_class: Option<String>,
}

const COLUMNS: &str = "id, version, country, classes, percents, starts";

impl From<Row> for Country {
    fn from(row: Row) -> Self {
        let time = |micros: i64| {
            SystemTime::UNIX_EPOCH + Duration::from_micros(micros.try_into().unwrap_or_default())
        };
        let rates = row.classes.into_iter().zip(row.percents).zip(row.starts);
        let rates = rates.map(|((class, percent), start)| ClassRate {
            class,
            starts_at: start.map(time),
            rate: Rate::from_millionths(percent),
        });
        Self {
            id: row.id,
            version: row.version,
            country: row.country,
            rates: rates.collect(),
        }
    }
}

/// The three lists of a row.
fn lists(rates: &[ClassRate]) -> (Vec<&str>, Vec<i64>, Vec<Option<i64>>) {
    let micros = |time: SystemTime| {
        let since = time.duration_since(SystemTime::UNIX_EPOCH);
        // The checks allow only 1970 to 2200, so it fits.
        i64::try_from(since.unwrap_or_default().as_micros()).unwrap_or(i64::MAX)
    };
    let classes = rates.iter().map(|one| one.class.as_str()).collect();
    let percents = rates.iter().map(|one| one.rate.millionths()).collect();
    let starts = rates.iter().map(|one| one.starts_at.map(micros)).collect();
    (classes, percents, starts)
}

/// `None` if the country has rates already.
pub(crate) async fn add_country(
    db: &mut PgConnection,
    country: &str,
    rates: &[ClassRate],
) -> Result<Option<(i64, Version)>, CommandError> {
    let (classes, percents, starts) = lists(rates);
    let sql = "INSERT INTO tax.country (country, classes, percents, starts) VALUES ($1, $2, $3, $4)
         ON CONFLICT ON CONSTRAINT country_once DO NOTHING RETURNING id, version";
    let row = sqlx::query_as(sql).bind(country).bind(classes);
    let row = row.bind(percents).bind(starts);
    Ok(row.fetch_optional(db).await?)
}

pub(crate) async fn save_country(
    db: &mut PgConnection,
    id: i64,
    version: Version,
    rates: &[ClassRate],
) -> Result<(), CommandError> {
    let (classes, percents, starts) = lists(rates);
    let sql = "UPDATE tax.country SET version = $2, classes = $3, percents = $4, starts = $5 WHERE id = $1";
    let row = sqlx::query(sql).bind(id).bind(version).bind(classes);
    row.bind(percents).bind(starts).execute(db).await?;
    Ok(())
}

pub(crate) async fn country(
    db: impl PgExecutor<'_>,
    country: &str,
) -> Result<Option<Country>, CommandError> {
    one_country(db, country, "").await
}

/// Nobody else can change it until the end of the command.
pub(crate) async fn lock_country(
    db: &mut PgConnection,
    country: &str,
) -> Result<Option<Country>, CommandError> {
    one_country(db, country, "FOR UPDATE").await
}

async fn one_country(
    db: impl PgExecutor<'_>,
    country: &str,
    lock: &'static str,
) -> Result<Option<Country>, CommandError> {
    let sql = format!("SELECT {COLUMNS} FROM tax.country WHERE country = $1 {lock}");
    let row = sqlx::query_as(AssertSqlSafe(sql)).bind(country);
    let row: Option<Row> = row.fetch_optional(db).await?;
    Ok(row.map(Country::from))
}

pub(crate) async fn countries(
    db: impl PgExecutor<'_>,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<Country>, CommandError> {
    let sql = format!(
        "SELECT {COLUMNS} FROM tax.country WHERE id > coalesce($1::bigint, 0) ORDER BY id LIMIT $2"
    );
    let rows = sqlx::query_as(AssertSqlSafe(sql)).bind(after).bind(limit);
    let rows: Vec<Row> = rows.fetch_all(db).await?;
    Ok(rows.into_iter().map(Country::from).collect())
}

/// Is there a country with this class?
pub(crate) async fn has_class(db: &mut PgConnection, class: &str) -> Result<bool, CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM tax.country WHERE $1 = ANY(classes))";
    Ok(sqlx::query_scalar(sql).bind(class).fetch_one(db).await?)
}

/// `None` if the market has settings already.
pub(crate) async fn add_market(
    db: &mut PgConnection,
    market: i64,
    settings: &Settings,
) -> Result<Option<Version>, CommandError> {
    let sql =
        "INSERT INTO tax.market (market_id, prices_include_tax, shipping_class) VALUES ($1, $2, $3)
         ON CONFLICT (market_id) DO NOTHING RETURNING version";
    let row = sqlx::query_scalar(sql).bind(market);
    let row = row.bind(settings.prices_include_tax);
    Ok(row
        .bind(&settings.shipping_class)
        .fetch_optional(db)
        .await?)
}

pub(crate) async fn save_market(
    db: &mut PgConnection,
    market: i64,
    version: Version,
    settings: &Settings,
) -> Result<(), CommandError> {
    let sql = "UPDATE tax.market SET version = $2, prices_include_tax = $3, shipping_class = $4
         WHERE market_id = $1";
    let row = sqlx::query(sql).bind(market).bind(version);
    let row = row.bind(settings.prices_include_tax);
    row.bind(&settings.shipping_class).execute(db).await?;
    Ok(())
}

pub(crate) async fn market(
    db: impl PgExecutor<'_>,
    market: i64,
) -> Result<Option<(Version, Settings)>, CommandError> {
    one_market(db, market, "").await
}

/// Nobody else can change it until the end of the command.
pub(crate) async fn lock_market(
    db: &mut PgConnection,
    market: i64,
) -> Result<Option<(Version, Settings)>, CommandError> {
    one_market(db, market, "FOR UPDATE").await
}

async fn one_market(
    db: impl PgExecutor<'_>,
    market: i64,
    lock: &'static str,
) -> Result<Option<(Version, Settings)>, CommandError> {
    let sql = format!(
        "SELECT version, prices_include_tax, shipping_class FROM tax.market WHERE market_id = $1 {lock}"
    );
    let row = sqlx::query_as(AssertSqlSafe(sql)).bind(market);
    let row: Option<(Version, bool, Option<String>)> = row.fetch_optional(db).await?;
    Ok(row.map(|(version, prices_include_tax, shipping_class)| {
        let settings = Settings {
            prices_include_tax,
            shipping_class,
        };
        (version, settings)
    }))
}

/// The classes of these products, in the order of their IDs. Those that are standard are left out.
pub(crate) async fn classes(
    db: impl PgExecutor<'_>,
    products: &[i64],
) -> Result<Vec<(i64, String)>, CommandError> {
    let sql =
        "SELECT product_id, class FROM tax.product WHERE product_id = ANY($1) ORDER BY product_id";
    Ok(sqlx::query_as(sql).bind(products).fetch_all(db).await?)
}

/// Gives the products that have changed, in the order of their IDs.
pub(crate) async fn set_class(
    db: &mut PgConnection,
    class: &str,
    products: &[i64],
) -> Result<Vec<i64>, CommandError> {
    // One after the other, because two callers with the same products could otherwise wait for each other.
    sqlx::raw_sql("LOCK TABLE tax.product IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *db)
        .await?;
    let mut changed: Vec<i64> = if class == STANDARD {
        let sql = "DELETE FROM tax.product WHERE product_id = ANY($1) RETURNING product_id";
        sqlx::query_scalar(sql).bind(products).fetch_all(db).await?
    } else {
        let sql = "INSERT INTO tax.product AS old SELECT id, $2 FROM unnest($1::bigint[]) AS id
             ON CONFLICT (product_id) DO UPDATE SET class = excluded.class WHERE old.class <> excluded.class
             RETURNING product_id";
        let set = sqlx::query_scalar(sql).bind(products).bind(class);
        set.fetch_all(db).await?
    };
    changed.sort_unstable();
    Ok(changed)
}
