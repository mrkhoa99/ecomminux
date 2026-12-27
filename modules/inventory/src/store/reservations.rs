//! Reservations, and the locations of markets.

use std::collections::HashMap;

use ecomminux_kernel::command::{CommandError, Version};
use sqlx::postgres::{PgConnection, PgExecutor};

use super::{Place, apart};

/// What an order holds at a location.
#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::FromRow)]
#[non_exhaustive]
pub struct ReservedStock {
    pub variant: i64,
    pub location: i64,
    /// What is not shipped yet.
    pub quantity: i64,
}

/// A locked level.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Shelf {
    pub(crate) quantity: i64,
    pub(crate) reserved: i64,
}

impl Shelf {
    /// What nobody has reserved. A count can be below the reserved pieces.
    pub(crate) fn free(self) -> i64 {
        (self.quantity - self.reserved).max(0)
    }
}

#[derive(Clone, Debug, sqlx::FromRow)]
pub(crate) struct MarketLocations {
    pub(crate) version: Version,
    pub(crate) locations: Vec<i64>,
}

pub(crate) async fn market(
    db: impl PgExecutor<'_>,
    id: i64,
) -> Result<Option<MarketLocations>, CommandError> {
    let sql = "SELECT version, locations FROM inventory.market WHERE market_id = $1";
    Ok(sqlx::query_as(sql).bind(id).fetch_optional(db).await?)
}

/// Nobody else can change it until the end of the command.
pub(crate) async fn lock_market(
    db: &mut PgConnection,
    id: i64,
) -> Result<Option<MarketLocations>, CommandError> {
    let sql = "SELECT version, locations FROM inventory.market WHERE market_id = $1 FOR UPDATE";
    Ok(sqlx::query_as(sql).bind(id).fetch_optional(db).await?)
}

/// Is `false` if another command has added it just now.
pub(crate) async fn add_market(
    db: &mut PgConnection,
    id: i64,
    locations: &[i64],
) -> Result<bool, CommandError> {
    let sql = "INSERT INTO inventory.market (market_id, locations) VALUES ($1, $2)
         ON CONFLICT DO NOTHING";
    let add = sqlx::query(sql).bind(id).bind(locations);
    Ok(add.execute(db).await?.rows_affected() == 1)
}

pub(crate) async fn save_market(
    db: &mut PgConnection,
    id: i64,
    version: Version,
    locations: &[i64],
) -> Result<(), CommandError> {
    let sql = "UPDATE inventory.market SET version = $2, locations = $3 WHERE market_id = $1";
    let save = sqlx::query(sql).bind(id).bind(version).bind(locations);
    save.execute(db).await?;
    Ok(())
}

fn shelves(rows: Vec<(i64, i64, i64, i64)>) -> HashMap<Place, Shelf> {
    let rows = rows.into_iter();
    let shelves = rows.map(|(variant, location, quantity, reserved)| {
        ((variant, location), Shelf { quantity, reserved })
    });
    shelves.collect()
}

/// Locks the levels of these variants at these locations until the end of the command, in the same order as [`super::lock`]. A
/// level that does not exist is left out.
pub(crate) async fn lock_shelves(
    db: &mut PgConnection,
    variants: &[i64],
    locations: &[i64],
) -> Result<HashMap<Place, Shelf>, CommandError> {
    let sql = "SELECT variant_id, location_id, quantity, reserved FROM inventory.level
         WHERE variant_id = ANY($1) AND location_id = ANY($2)
         ORDER BY variant_id, location_id FOR UPDATE";
    let rows = sqlx::query_as(sql).bind(variants).bind(locations);
    Ok(shelves(rows.fetch_all(db).await?))
}

/// Locks all levels at which the order holds something.
pub(crate) async fn lock_of_order(db: &mut PgConnection, order: i64) -> Result<(), CommandError> {
    let sql = "SELECT FROM inventory.level WHERE (variant_id, location_id) IN
             (SELECT variant_id, location_id FROM inventory.reservation WHERE order_id = $1)
         ORDER BY variant_id, location_id FOR UPDATE";
    sqlx::query(sql).bind(order).execute(db).await?;
    Ok(())
}

/// What an order holds, in the order of the variants and locations.
pub async fn of_order(
    db: impl PgExecutor<'_>,
    order: i64,
) -> Result<Vec<ReservedStock>, CommandError> {
    let sql = "SELECT variant_id AS variant, location_id AS location, quantity
         FROM inventory.reservation WHERE order_id = $1 ORDER BY variant_id, location_id";
    Ok(sqlx::query_as(sql).bind(order).fetch_all(db).await?)
}

/// Holds these pieces of locked levels.
pub(crate) async fn hold(
    db: &mut PgConnection,
    order: i64,
    pieces: &[(Place, i64)],
) -> Result<(), CommandError> {
    let (variants, locations) = apart(pieces.iter().map(|(place, _)| *place));
    let quantities: Vec<_> = pieces.iter().map(|(_, quantity)| *quantity).collect();
    let sql = "WITH new AS (
             INSERT INTO inventory.reservation (order_id, variant_id, location_id, quantity)
             SELECT $1, * FROM unnest($2::bigint[], $3::bigint[], $4::bigint[])
             RETURNING variant_id, location_id, quantity
         )
         UPDATE inventory.level l SET reserved = l.reserved + new.quantity
         FROM new WHERE l.variant_id = new.variant_id AND l.location_id = new.location_id";
    let save = sqlx::query(sql).bind(order).bind(variants);
    save.bind(locations).bind(quantities).execute(db).await?;
    Ok(())
}

/// Lets go of everything that the order holds. Gives the variants. The levels must be locked.
pub(crate) async fn let_go(db: &mut PgConnection, order: i64) -> Result<Vec<i64>, CommandError> {
    let sql = "WITH gone AS (
             DELETE FROM inventory.reservation WHERE order_id = $1
             RETURNING variant_id, location_id, quantity
         ), saved AS (
             UPDATE inventory.level l SET reserved = l.reserved - gone.quantity
             FROM gone WHERE l.variant_id = gone.variant_id AND l.location_id = gone.location_id
             RETURNING l.variant_id
         )
         SELECT DISTINCT variant_id FROM saved ORDER BY variant_id";
    Ok(sqlx::query_scalar(sql).bind(order).fetch_all(db).await?)
}

/// Lets go of pieces that leave with a parcel. The levels must be locked, and the order must hold as many.
pub(crate) async fn let_go_of(
    db: &mut PgConnection,
    order: i64,
    pieces: &[(Place, i64)],
) -> Result<(), CommandError> {
    let (variants, locations) = apart(pieces.iter().map(|(place, _)| *place));
    let quantities: Vec<_> = pieces.iter().map(|(_, quantity)| *quantity).collect();
    // A row can be deleted or changed, but not both, and it can never be zero.
    let sql = "WITH parcel AS (
             SELECT * FROM unnest($2::bigint[], $3::bigint[], $4::bigint[])
                 AS n (variant_id, location_id, quantity)
         ), gone AS (
             DELETE FROM inventory.reservation r USING parcel p
             WHERE r.order_id = $1 AND r.variant_id = p.variant_id
                 AND r.location_id = p.location_id AND r.quantity = p.quantity
         ), less AS (
             UPDATE inventory.reservation r SET quantity = r.quantity - p.quantity FROM parcel p
             WHERE r.order_id = $1 AND r.variant_id = p.variant_id
                 AND r.location_id = p.location_id AND r.quantity > p.quantity
         )
         UPDATE inventory.level l SET reserved = l.reserved - p.quantity
         FROM parcel p WHERE l.variant_id = p.variant_id AND l.location_id = p.location_id";
    let save = sqlx::query(sql).bind(order).bind(variants);
    save.bind(locations).bind(quantities).execute(db).await?;
    Ok(())
}

/// The free pieces of these variants at all of these locations together. A variant without any level is left out.
pub(crate) async fn free(
    db: impl PgExecutor<'_>,
    variants: &[i64],
    locations: &[i64],
) -> Result<HashMap<i64, i64>, CommandError> {
    let sql = "SELECT variant_id, sum(greatest(quantity - reserved, 0))::bigint
         FROM inventory.level WHERE variant_id = ANY($1) AND location_id = ANY($2)
         GROUP BY variant_id";
    let rows = sqlx::query_as(sql).bind(variants).bind(locations);
    let rows: Vec<(i64, i64)> = rows.fetch_all(db).await?;
    Ok(rows.into_iter().collect())
}

/// The orders that hold a variant at a location, with the pieces.
pub(crate) async fn holders(
    db: impl PgExecutor<'_>,
    (variant, location): Place,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<(i64, i64)>, CommandError> {
    let sql = "SELECT order_id, quantity FROM inventory.reservation
         WHERE variant_id = $1 AND location_id = $2 AND ($3::bigint IS NULL OR order_id > $3)
         ORDER BY order_id LIMIT $4";
    let rows = sqlx::query_as(sql).bind(variant).bind(location);
    Ok(rows.bind(after).bind(limit).fetch_all(db).await?)
}
