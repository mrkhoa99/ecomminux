//! The only place with SQL.

use std::collections::HashMap;
use std::time::{Duration, SystemTime};

use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::CommandError;
use inventory::api::StockLine;
use sales::api::FindingOrders;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::AssertSqlSafe;
use sqlx::postgres::{PgConnection, PgExecutor, PgPool};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[schemars(rename = "ParcelState")]
pub enum State {
    /// It has left. Nobody knows whether it has arrived.
    Sent,
    /// It has come back.
    Returned,
}

pub(crate) struct Parcel {
    pub(crate) id: i64,
    pub(crate) order: i64,
    pub(crate) location: i64,
    pub(crate) state: State,
    pub(crate) carrier: Option<String>,
    pub(crate) tracking: Option<String>,
    pub(crate) sent_at: Time,
    pub(crate) returned_at: Option<Time>,
    pub(crate) lines: Vec<StockLine>,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    order_id: i64,
    location_id: i64,
    state: State,
    carrier: Option<String>,
    tracking: Option<String>,
    sent: i64,
    returned: Option<i64>,
}

const COLUMNS: &str = "id, order_id, location_id, state, carrier, tracking,
    (extract(epoch FROM sent_at) * 1000000)::bigint AS sent,
    (extract(epoch FROM returned_at) * 1000000)::bigint AS returned";

fn parcel(row: Row, lines: Vec<StockLine>) -> Parcel {
    let time =
        |micros: i64| Time(SystemTime::UNIX_EPOCH + Duration::from_micros(micros.unsigned_abs()));
    Parcel {
        id: row.id,
        order: row.order_id,
        location: row.location_id,
        state: row.state,
        carrier: row.carrier,
        tracking: row.tracking,
        sent_at: time(row.sent),
        returned_at: row.returned.map(time),
        lines,
    }
}

/// `place` is the order and the location.
pub(crate) async fn add(
    db: &mut PgConnection,
    place: (i64, i64),
    carrier: Option<&str>,
    tracking: Option<&str>,
    lines: &[StockLine],
) -> Result<i64, CommandError> {
    let variants: Vec<_> = lines.iter().map(|line| line.variant).collect();
    let quantities: Vec<_> = lines.iter().map(|line| i64::from(line.quantity)).collect();
    let sql = "WITH new AS (
             INSERT INTO fulfilment.parcel (order_id, location_id, carrier, tracking) VALUES ($1, $2, $3, $4) RETURNING id
         ), lines AS (
             INSERT INTO fulfilment.parcel_line (parcel_id, variant_id, quantity)
             SELECT new.id, line.* FROM new, unnest($5::bigint[], $6::bigint[]) AS line
         )
         SELECT id FROM new";
    let row = sqlx::query_scalar(sql).bind(place.0).bind(place.1);
    let row = row.bind(carrier).bind(tracking);
    Ok(row.bind(variants).bind(quantities).fetch_one(db).await?)
}

/// `false` if there is no such parcel.
pub(crate) async fn edit(
    db: &mut PgConnection,
    id: i64,
    carrier: Option<&str>,
    tracking: Option<&str>,
) -> Result<bool, CommandError> {
    let sql = "UPDATE fulfilment.parcel SET carrier = $2, tracking = $3 WHERE id = $1";
    let row = sqlx::query(sql).bind(id).bind(carrier).bind(tracking);
    Ok(row.execute(db).await?.rows_affected() == 1)
}

/// Nobody else can change it until the end of the command.
pub(crate) async fn lock(db: &mut PgConnection, id: i64) -> Result<Option<Parcel>, CommandError> {
    let sql = format!("SELECT {COLUMNS} FROM fulfilment.parcel WHERE id = $1 FOR UPDATE");
    let row: Option<Row> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&mut *db)
        .await?;
    let Some(row) = row else { return Ok(None) };
    let lines = lines(db, &[id]).await?.remove(&id).unwrap_or_default();
    Ok(Some(parcel(row, lines)))
}

pub(crate) async fn set_returned(db: &mut PgConnection, id: i64) -> Result<(), CommandError> {
    let sql = "UPDATE fulfilment.parcel SET state = 'returned', returned_at = clock_timestamp() WHERE id = $1";
    sqlx::query(sql).bind(id).execute(db).await?;
    Ok(())
}

/// The lines of these parcels, by parcel.
async fn lines(
    db: impl PgExecutor<'_>,
    parcels: &[i64],
) -> Result<HashMap<i64, Vec<StockLine>>, CommandError> {
    let sql = "SELECT parcel_id, variant_id, quantity FROM fulfilment.parcel_line
         WHERE parcel_id = ANY ($1) ORDER BY parcel_id, variant_id";
    let rows: Vec<(i64, i64, i64)> = sqlx::query_as(sql).bind(parcels).fetch_all(db).await?;
    let mut found: HashMap<_, Vec<_>> = HashMap::new();
    for (parcel, variant, quantity) in rows {
        let quantity =
            i32::try_from(quantity).map_err(|_| CommandError::internal("too many pieces"))?;
        let line = StockLine { variant, quantity };
        found.entry(parcel).or_default().push(line);
    }
    Ok(found)
}

/// The oldest first.
pub(crate) async fn of_orders(db: &PgPool, orders: &[i64]) -> Result<Vec<Parcel>, CommandError> {
    let sql =
        format!("SELECT {COLUMNS} FROM fulfilment.parcel WHERE order_id = ANY ($1) ORDER BY id");
    let rows: Vec<Row> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(orders)
        .fetch_all(db)
        .await?;
    let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
    let mut lines = lines(db, &ids).await?;
    let parcels = rows.into_iter().map(|row| {
        let own = lines.remove(&row.id).unwrap_or_default();
        parcel(row, own)
    });
    Ok(parcels.collect())
}

/// Has a parcel left that is not back?
pub(crate) async fn is_away(db: &mut PgConnection, order: i64) -> Result<bool, CommandError> {
    let sql =
        "SELECT EXISTS (SELECT FROM fulfilment.parcel WHERE order_id = $1 AND state = 'sent')";
    Ok(sqlx::query_scalar(sql).bind(order).fetch_one(db).await?)
}

pub(crate) async fn set_open(
    db: &mut PgConnection,
    order: i64,
    is_open: bool,
) -> Result<(), CommandError> {
    let sql = match is_open {
        true => "INSERT INTO fulfilment.open_order VALUES ($1) ON CONFLICT DO NOTHING",
        false => "DELETE FROM fulfilment.open_order WHERE order_id = $1",
    };
    sqlx::query(sql).bind(order).execute(db).await?;
    Ok(())
}

/// The address is still needed for a parcel.
pub(crate) fn still_open<'a>(db: &'a mut PgConnection, orders: &'a [i64]) -> FindingOrders<'a> {
    let sql = "SELECT order_id FROM fulfilment.open_order WHERE order_id = ANY ($1)";
    Box::pin(async move { Ok(sqlx::query_scalar(sql).bind(orders).fetch_all(db).await?) })
}

/// The oldest first, above the ID `after`.
pub(crate) async fn open(
    db: &PgPool,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<i64>, CommandError> {
    let sql = "SELECT order_id FROM fulfilment.open_order WHERE $1::bigint IS NULL OR order_id > $1
         ORDER BY order_id LIMIT $2";
    let rows = sqlx::query_scalar(sql).bind(after).bind(limit);
    Ok(rows.fetch_all(db).await?)
}
