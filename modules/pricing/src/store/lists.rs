use std::collections::HashMap;

use ecomminux_kernel::command::{CommandError, Version};
use ecomminux_kernel::money::{Currency, UnitPrice};
use sqlx::postgres::{PgConnection, PgExecutor};

/// A variant, and from how many pieces on.
pub(crate) type Step = (i64, u32);

#[derive(Clone, Debug, sqlx::FromRow)]
pub(crate) struct PriceList {
    pub(crate) id: i64,
    pub(crate) version: Version,
    pub(crate) market: i64,
    pub(crate) group: Option<i64>,
    pub(crate) name: String,
    pub(crate) starts_at: Option<i64>,
    pub(crate) ends_at: Option<i64>,
    pub(crate) since: i64,
}

pub(crate) async fn add(
    db: &mut PgConnection,
    (market, group): (i64, Option<i64>),
    name: &str,
    starts_at: Option<i64>,
    ends_at: Option<i64>,
) -> Result<(i64, Version), CommandError> {
    let sql =
        "INSERT INTO pricing.price_list (market_id, name, starts_at, ends_at, since, group_id)
         VALUES ($1, $2, timestamptz 'epoch' + interval '1 microsecond' * $3,
             timestamptz 'epoch' + interval '1 microsecond' * $4, clock_timestamp(), $5)
         RETURNING id, version";
    let row = sqlx::query_as(sql).bind(market).bind(name);
    Ok(row
        .bind(starts_at)
        .bind(ends_at)
        .bind(group)
        .fetch_one(db)
        .await?)
}

/// Nobody else can change the list or its prices until the end of the command.
pub(crate) async fn lock(
    db: &mut PgConnection,
    id: i64,
) -> Result<Option<PriceList>, CommandError> {
    let sql = "SELECT id, version, market_id AS market, group_id AS \"group\", name,
             (extract(epoch FROM starts_at) * 1000000)::bigint AS starts_at,
             (extract(epoch FROM ends_at) * 1000000)::bigint AS ends_at,
             (extract(epoch FROM since) * 1000000)::bigint AS since
         FROM pricing.price_list WHERE id = $1 FOR UPDATE";
    Ok(sqlx::query_as(sql).bind(id).fetch_optional(db).await?)
}

pub(crate) async fn save(db: &mut PgConnection, list: &PriceList) -> Result<(), CommandError> {
    let sql = "UPDATE pricing.price_list SET version = $2, name = $3,
             starts_at = timestamptz 'epoch' + interval '1 microsecond' * $4,
             ends_at = timestamptz 'epoch' + interval '1 microsecond' * $5,
             since = timestamptz 'epoch' + interval '1 microsecond' * $6
         WHERE id = $1";
    let save = sqlx::query(sql).bind(list.id).bind(list.version);
    let save = save.bind(&list.name).bind(list.starts_at);
    save.bind(list.ends_at).bind(list.since).execute(db).await?;
    Ok(())
}

/// Keeps for how long the prices for one piece have counted until now, for former prices. Without `variants`,
/// all prices of the list. The list must be locked.
pub(crate) async fn keep_past(
    db: &mut PgConnection,
    list: i64,
    now: i64,
    variants: Option<&[i64]>,
) -> Result<(), CommandError> {
    // `least` leaves out a missing end.
    let sql = "INSERT INTO pricing.past_price
             (variant_id, market_id, micros, currency, counted_from, counted_until, group_id)
         SELECT p.variant_id, l.market_id, p.micros, p.currency, t.counted_from, t.counted_until, l.group_id
         FROM pricing.price_list l
         JOIN pricing.list_price p ON p.list_id = l.id AND p.quantity = 1
         CROSS JOIN LATERAL (SELECT greatest(p.since, l.since, l.starts_at) AS counted_from,
             least(l.ends_at, timestamptz 'epoch' + interval '1 microsecond' * $2)
                 AS counted_until) t
         WHERE l.id = $1 AND l.starts_at IS NOT NULL AND t.counted_from < t.counted_until
             AND ($3::bigint[] IS NULL OR p.variant_id = ANY($3))";
    let keep = sqlx::query(sql).bind(list).bind(now).bind(variants);
    keep.execute(db).await?;
    Ok(())
}

fn apart(steps: impl IntoIterator<Item = Step>) -> (Vec<i64>, Vec<i64>) {
    let steps = steps.into_iter();
    steps
        .map(|(variant, quantity)| (variant, i64::from(quantity)))
        .unzip()
}

/// The prices of a locked list that exist.
pub(crate) async fn find_prices(
    db: &mut PgConnection,
    list: i64,
    steps: &[Step],
) -> Result<HashMap<Step, (UnitPrice, Version)>, CommandError> {
    let (variants, quantities) = apart(steps.iter().copied());
    let sql = "SELECT variant_id, quantity::bigint, micros, currency, version
         FROM pricing.list_price WHERE list_id = $1
             AND (variant_id, quantity) IN (SELECT * FROM unnest($2::bigint[], $3::bigint[]))";
    let rows = sqlx::query_as(sql)
        .bind(list)
        .bind(variants)
        .bind(quantities);
    let rows: Vec<Row> = rows.fetch_all(db).await?;
    let rows = rows.into_iter().map(from_row);
    Ok(rows
        .map(|price| (price.step, (price.price, price.version)))
        .collect())
}

/// Sets and removes prices of a locked list. Gives the new versions.
pub(crate) async fn save_prices(
    db: &mut PgConnection,
    list: i64,
    changes: &[(Step, Option<UnitPrice>)],
    now: i64,
) -> Result<HashMap<Step, Version>, CommandError> {
    let gone = changes.iter().filter(|(_, price)| price.is_none());
    let (variants, quantities) = apart(gone.map(|(step, _)| *step));
    if !variants.is_empty() {
        let sql = "DELETE FROM pricing.list_price WHERE list_id = $1
             AND (variant_id, quantity) IN (SELECT * FROM unnest($2::bigint[], $3::bigint[]))";
        let delete = sqlx::query(sql).bind(list).bind(variants).bind(quantities);
        delete.execute(&mut *db).await?;
    }
    let set = changes.iter();
    let set: Vec<_> = set
        .filter_map(|(step, price)| Some((*step, (*price)?)))
        .collect();
    if set.is_empty() {
        return Ok(HashMap::new());
    }
    let (variants, quantities) = apart(set.iter().map(|(step, _)| *step));
    let micros: Vec<_> = set.iter().map(|(_, price)| price.micros()).collect();
    let currencies = set.iter().map(|(_, price)| price.currency().code());
    let sql = "INSERT INTO pricing.list_price AS p
             (list_id, variant_id, quantity, micros, currency, since)
         SELECT $1, n.*, timestamptz 'epoch' + interval '1 microsecond' * $6
         FROM unnest($2::bigint[], $3::bigint[], $4::bigint[], $5::text[]) n
         ON CONFLICT (list_id, variant_id, quantity) DO UPDATE SET micros = excluded.micros,
             currency = excluded.currency, version = excluded.version, since = excluded.since
         RETURNING variant_id, quantity::bigint, micros, currency, version";
    let saved: Vec<Row> = sqlx::query_as(sql)
        .bind(list)
        .bind(variants)
        .bind(quantities)
        .bind(micros)
        .bind(currencies.collect::<Vec<_>>())
        .bind(now)
        .fetch_all(db)
        .await?;
    let saved = saved.into_iter().map(from_row);
    Ok(saved.map(|price| (price.step, price.version)).collect())
}

/// The variants with a price for one piece in one of these lists, if the list is for everybody.
pub(crate) async fn variants(
    db: impl PgExecutor<'_>,
    lists: &[i64],
) -> Result<Vec<i64>, CommandError> {
    let sql = "SELECT DISTINCT p.variant_id FROM pricing.list_price p
         JOIN pricing.price_list l ON l.id = p.list_id
         WHERE p.list_id = ANY($1) AND p.quantity = 1 AND l.group_id IS NULL";
    Ok(sqlx::query_scalar(sql).bind(lists).fetch_all(db).await?)
}

pub(crate) struct ListPrice {
    pub(crate) step: Step,
    pub(crate) price: UnitPrice,
    pub(crate) version: Version,
}

type Row = (i64, i64, i64, Currency, Version);

fn from_row((variant, quantity, micros, currency, version): Row) -> ListPrice {
    // The database allows only 1 to 1,000,000.
    let quantity = u32::try_from(quantity).unwrap_or(u32::MAX);
    ListPrice {
        step: (variant, quantity),
        price: UnitPrice::from_micros(micros, currency),
        version,
    }
}

pub(crate) async fn all(
    db: impl PgExecutor<'_>,
    market: Option<i64>,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<PriceList>, CommandError> {
    let sql = "SELECT id, version, market_id AS market, group_id AS \"group\", name,
             (extract(epoch FROM starts_at) * 1000000)::bigint AS starts_at,
             (extract(epoch FROM ends_at) * 1000000)::bigint AS ends_at,
             (extract(epoch FROM since) * 1000000)::bigint AS since
         FROM pricing.price_list
         WHERE ($1::bigint IS NULL OR market_id = $1) AND id > coalesce($2, 0)
         ORDER BY id LIMIT $3";
    let lists = sqlx::query_as(sql).bind(market).bind(after).bind(limit);
    Ok(lists.fetch_all(db).await?)
}

pub(crate) async fn exists(db: impl PgExecutor<'_>, id: i64) -> Result<bool, CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM pricing.price_list WHERE id = $1)";
    Ok(sqlx::query_scalar(sql).bind(id).fetch_one(db).await?)
}

pub(crate) async fn prices(
    db: impl PgExecutor<'_>,
    list: i64,
    after: Step,
    limit: i64,
) -> Result<Vec<ListPrice>, CommandError> {
    let sql = "SELECT variant_id, quantity::bigint, micros, currency, version
         FROM pricing.list_price WHERE list_id = $1 AND (variant_id, quantity) > ($2, $3)
         ORDER BY variant_id, quantity LIMIT $4";
    let rows = sqlx::query_as(sql).bind(list).bind(after.0);
    let rows = rows.bind(i64::from(after.1)).bind(limit);
    let rows: Vec<Row> = rows.fetch_all(db).await?;
    Ok(rows.into_iter().map(from_row).collect())
}
