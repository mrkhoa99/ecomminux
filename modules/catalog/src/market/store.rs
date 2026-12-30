use std::collections::{HashMap, HashSet};

use ecomminux_kernel::api::TimeZone;
use ecomminux_kernel::command::CommandError;
use sqlx::postgres::{PgConnection, PgExecutor};

use super::country::all_countries;
use super::{Channel, ChannelCode, ChannelPlace, Market, MarketInfo};

/// Waits until nobody else changes a market or channel, and keeps them out. Without it, two markets
/// could get the same country at the same moment.
pub(crate) async fn lock(db: &mut PgConnection) -> Result<(), CommandError> {
    sqlx::raw_sql("LOCK TABLE catalog.market IN SHARE ROW EXCLUSIVE MODE")
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn market(db: impl PgExecutor<'_>, id: i64) -> Result<Market, CommandError> {
    let market = sqlx::query_as(
        "SELECT id, version, code, name, currency, countries, rest, offers_all, open, time_zone
         FROM catalog.market WHERE id = $1",
    )
    .bind(id);
    let market = market.fetch_optional(db).await?;
    market.ok_or(CommandError::NotFound("market"))
}

/// Also one that is closed.
pub(crate) async fn channel(
    db: impl PgExecutor<'_>,
    code: &ChannelCode,
) -> Result<Channel, CommandError> {
    let channel = sqlx::query_as(
        "SELECT id, version, code, name, market_id AS market, open, time_zone
         FROM catalog.channel WHERE code = $1",
    )
    .bind(code);
    let channel = channel.fetch_optional(db).await?;
    channel.ok_or(CommandError::NotFound("channel"))
}

pub(crate) async fn markets(
    db: impl PgExecutor<'_>,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<Market>, CommandError> {
    let list = sqlx::query_as(
        "SELECT id, version, code, name, currency, countries, rest, offers_all, open, time_zone
         FROM catalog.market WHERE id > coalesce($1::bigint, 0) ORDER BY id LIMIT $2",
    )
    .bind(after)
    .bind(limit);
    Ok(list.fetch_all(db).await?)
}

/// All markets, open or not, in the order of their IDs. A shop has at most 250.
pub async fn all_markets(db: impl PgExecutor<'_>) -> Result<Vec<MarketInfo>, CommandError> {
    let sql = "SELECT id, code, currency, countries, rest FROM catalog.market ORDER BY id";
    let rows: Vec<(i64, String, _, Vec<String>, bool)> = sqlx::query_as(sql).fetch_all(db).await?;
    let taken: HashSet<_> = rows.iter().flat_map(|row| &row.3).cloned().collect();
    let info = |(id, code, currency, countries, is_rest)| MarketInfo {
        id,
        code,
        currency,
        countries: match is_rest {
            false => countries,
            true => all_countries()
                .filter(|code| !taken.contains(*code))
                .map(str::to_owned)
                .collect(),
        },
    };
    Ok(rows.into_iter().map(info).collect())
}

/// The codes of some channels, for a module that has saved their IDs.
pub async fn channel_codes(
    db: impl PgExecutor<'_>,
    channels: &[i64],
) -> Result<HashMap<i64, ChannelCode>, CommandError> {
    let sql = "SELECT id, code FROM catalog.channel WHERE id = ANY($1)";
    let rows: Vec<_> = sqlx::query_as(sql).bind(channels).fetch_all(db).await?;
    Ok(rows.into_iter().collect())
}

/// The code and the time zone of some channels, open or not, for a module that has saved their IDs.
pub async fn channel_places(
    db: impl PgExecutor<'_>,
    channels: &[i64],
) -> Result<HashMap<i64, ChannelPlace>, CommandError> {
    let sql = "SELECT c.id, c.code, coalesce(c.time_zone, m.time_zone) FROM catalog.channel c
         JOIN catalog.market m ON m.id = c.market_id WHERE c.id = ANY($1)";
    let rows: Vec<_> = sqlx::query_as(sql).bind(channels).fetch_all(db).await?;
    let rows = rows.into_iter();
    let places = rows.map(|(id, code, time_zone)| (id, ChannelPlace { code, time_zone }));
    Ok(places.collect())
}

/// All channels, open or not, in the order of their IDs. For a job that needs the local day of each, see `schedule::api::new_days`.
pub async fn channel_time_zones(
    db: impl PgExecutor<'_>,
) -> Result<Vec<(i64, TimeZone)>, CommandError> {
    let sql = "SELECT c.id, coalesce(c.time_zone, m.time_zone) FROM catalog.channel c
         JOIN catalog.market m ON m.id = c.market_id ORDER BY c.id";
    Ok(sqlx::query_as(sql).fetch_all(db).await?)
}

/// For what belongs to a market and not to a channel, such as an invoice.
pub async fn market_time_zone(
    db: impl PgExecutor<'_>,
    market: i64,
) -> Result<TimeZone, CommandError> {
    let sql = "SELECT time_zone FROM catalog.market WHERE id = $1";
    let found = sqlx::query_scalar(sql).bind(market);
    let found = found.fetch_optional(db).await?;
    found.ok_or(CommandError::NotFound("market"))
}

/// Does the database know this time zone too? It calculates the times of daily jobs.
pub(crate) async fn knows_time_zone(
    db: &mut PgConnection,
    zone: &TimeZone,
) -> Result<bool, CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM pg_timezone_names WHERE name = $1)";
    Ok(sqlx::query_scalar(sql).bind(zone).fetch_one(db).await?)
}

/// Is there another market for all other countries?
pub(crate) async fn other_has_rest(
    db: &mut PgConnection,
    market: i64,
) -> Result<bool, CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM catalog.market WHERE rest AND id <> $1)";
    Ok(sqlx::query_scalar(sql).bind(market).fetch_one(db).await?)
}

/// Waits for every transaction that has read a market, and lets nobody read one until this transaction ends. A command that saves an
/// amount reads the currency first, so afterwards its amount is there, or it will see the new currency.
pub(crate) async fn lock_out_readers(db: &mut PgConnection) -> Result<(), CommandError> {
    // Meanwhile the whole shop waits, so not for long.
    sqlx::raw_sql(
        "SET LOCAL lock_timeout = '3s'; LOCK TABLE catalog.market IN ACCESS EXCLUSIVE MODE",
    )
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn channels(
    db: impl PgExecutor<'_>,
    market: Option<i64>,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<Channel>, CommandError> {
    let list = sqlx::query_as(
        "SELECT id, version, code, name, market_id AS market, open, time_zone FROM catalog.channel
         WHERE ($1::bigint IS NULL OR market_id = $1) AND id > coalesce($2::bigint, 0)
         ORDER BY id LIMIT $3",
    )
    .bind(market)
    .bind(after)
    .bind(limit);
    Ok(list.fetch_all(db).await?)
}

/// How many markets and channels there are, and whether a market and a channel have this code.
pub(crate) async fn channels_of(
    db: impl PgExecutor<'_>,
    market: i64,
) -> Result<Vec<i64>, CommandError> {
    let list = sqlx::query_scalar("SELECT id FROM catalog.channel WHERE market_id = $1");
    Ok(list.bind(market).fetch_all(db).await?)
}

pub(crate) async fn count(
    db: &mut PgConnection,
    code: &str,
) -> Result<[(i64, bool); 2], CommandError> {
    let (markets, in_market, channels, in_channel) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM catalog.market),
             EXISTS (SELECT FROM catalog.market WHERE code = $1),
             (SELECT count(*) FROM catalog.channel),
             EXISTS (SELECT FROM catalog.channel WHERE code = $1)",
    )
    .bind(code)
    .fetch_one(db)
    .await?;
    Ok([(markets, in_market), (channels, in_channel)])
}

/// The countries of all other markets.
pub(crate) async fn countries_except(
    db: &mut PgConnection,
    market: i64,
) -> Result<Vec<String>, CommandError> {
    let sql = "SELECT unnest(countries) FROM catalog.market WHERE id <> $1";
    Ok(sqlx::query_scalar(sql).bind(market).fetch_all(db).await?)
}

/// Ignores the ID and the version.
pub(crate) async fn insert_market(
    db: &mut PgConnection,
    market: &Market,
) -> Result<i64, CommandError> {
    let id = sqlx::query_scalar(
        "INSERT INTO catalog.market (code, name, currency, countries, offers_all, open, rest, time_zone)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(&market.code)
    .bind(&market.name)
    .bind(market.currency)
    .bind(&market.countries)
    .bind(market.offers_all)
    .bind(market.open)
    .bind(market.rest)
    .bind(&market.time_zone)
    .fetch_one(db)
    .await?;
    Ok(id)
}

pub(crate) async fn update_market(
    db: &mut PgConnection,
    market: &Market,
) -> Result<(), CommandError> {
    sqlx::query(
        "UPDATE catalog.market SET name = $2, countries = $3, offers_all = $4, open = $5, version = $6,
             currency = $7, rest = $8, time_zone = $9
         WHERE id = $1",
    )
    .bind(market.id)
    .bind(&market.name)
    .bind(&market.countries)
    .bind(market.offers_all)
    .bind(market.open)
    .bind(market.version)
    .bind(market.currency)
    .bind(market.rest)
    .bind(&market.time_zone)
    .execute(db)
    .await?;
    Ok(())
}

/// Ignores the ID and the version.
pub(crate) async fn insert_channel(
    db: &mut PgConnection,
    channel: &Channel,
) -> Result<i64, CommandError> {
    let id = sqlx::query_scalar(
        "INSERT INTO catalog.channel (market_id, code, name, open, time_zone) VALUES ($1, $2, $3, $4, $5)
         RETURNING id",
    )
    .bind(channel.market)
    .bind(&channel.code)
    .bind(&channel.name)
    .bind(channel.open)
    .bind(&channel.time_zone)
    .fetch_one(db)
    .await?;
    Ok(id)
}

pub(crate) async fn update_channel(
    db: &mut PgConnection,
    channel: &Channel,
) -> Result<(), CommandError> {
    sqlx::query("UPDATE catalog.channel SET name = $2, open = $3, version = $4, time_zone = $5 WHERE id = $1")
        .bind(channel.id)
        .bind(&channel.name)
        .bind(channel.open)
        .bind(channel.version)
        .bind(&channel.time_zone)
        .execute(db)
        .await?;
    Ok(())
}

/// Waits until nobody else changes these products, and gives those that exist. The order of the locks
/// is always the same, so callers cannot wait for each other in a circle.
pub(crate) async fn lock_products(
    db: &mut PgConnection,
    products: &[i64],
) -> Result<Vec<i64>, CommandError> {
    let sql = "SELECT id FROM catalog.product WHERE id = ANY($1) ORDER BY id FOR UPDATE";
    Ok(sqlx::query_scalar(sql).bind(products).fetch_all(db).await?)
}

/// Where a setting of a product belongs.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Scope {
    Market(i64),
    Channel(i64),
}

/// Saves the setting, or removes it with `None`. Gives the products whose setting is now different.
pub(crate) async fn set_offers(
    db: &mut PgConnection,
    scope: Scope,
    products: &[i64],
    offered: Option<bool>,
) -> Result<Vec<i64>, CommandError> {
    let (id, sql) = match (scope, offered.is_some()) {
        (Scope::Market(id), true) => (
            id,
            "INSERT INTO catalog.market_product AS old (market_id, product_id, offered)
             SELECT $1, product, $3 FROM unnest($2::bigint[]) AS product
             ON CONFLICT (product_id, market_id) DO UPDATE SET offered = $3 WHERE old.offered <> $3
             RETURNING product_id",
        ),
        (Scope::Channel(id), true) => (
            id,
            "INSERT INTO catalog.channel_product AS old (channel_id, product_id, offered)
             SELECT $1, product, $3 FROM unnest($2::bigint[]) AS product
             ON CONFLICT (product_id, channel_id) DO UPDATE SET offered = $3 WHERE old.offered <> $3
             RETURNING product_id",
        ),
        (Scope::Market(id), false) => (
            id,
            "DELETE FROM catalog.market_product
             WHERE market_id = $1 AND product_id = ANY($2) AND $3::bool IS NULL RETURNING product_id",
        ),
        (Scope::Channel(id), false) => (
            id,
            "DELETE FROM catalog.channel_product
             WHERE channel_id = $1 AND product_id = ANY($2) AND $3::bool IS NULL RETURNING product_id",
        ),
    };
    let changed = sqlx::query_scalar(sql)
        .bind(id)
        .bind(products)
        .bind(offered);
    Ok(changed.fetch_all(db).await?)
}
