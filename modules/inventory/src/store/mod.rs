//! The only place with SQL. Moments are microseconds since 1970.

pub(crate) mod reservations;

use std::collections::HashMap;

use ecomminux_kernel::command::{CommandError, Version};
use sqlx::postgres::{PgConnection, PgExecutor};

use crate::levels::Why;

/// A variant and a location.
pub(crate) type Place = (i64, i64);

/// A place with goods.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
#[non_exhaustive]
pub struct LocationInfo {
    pub id: i64,
    pub code: String,
    pub name: String,
}

#[derive(Clone, Debug, sqlx::FromRow)]
pub(crate) struct Location {
    pub(crate) id: i64,
    pub(crate) version: Version,
    pub(crate) code: String,
    pub(crate) name: String,
}

/// How many pieces of a variant are at a location.
#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::FromRow)]
#[non_exhaustive]
pub struct StockLevel {
    pub variant: i64,
    pub location: i64,
    /// What is on the shelf. Never below zero.
    pub quantity: i64,
    /// What orders hold of it. It can be more than there is, if staff have counted less.
    pub reserved: i64,
    pub(crate) version: Version,
}

/// A locked level.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Old {
    pub(crate) quantity: i64,
    /// 0 if there was no level before this command.
    pub(crate) version: i64,
}

impl Old {
    pub(crate) const fn is_new(self) -> bool {
        self.version == 0
    }

    /// What a caller can have read.
    pub(crate) fn known_version(self) -> Option<Version> {
        (!self.is_new()).then(|| Version::new(self.version))
    }

    pub(crate) const fn to(self, place: Place, quantity: i64) -> NewLevel {
        NewLevel {
            place,
            change: quantity - self.quantity,
            quantity,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct NewLevel {
    pub(crate) place: Place,
    pub(crate) change: i64,
    pub(crate) quantity: i64,
}

/// `None` if the code is taken.
pub(crate) async fn add_location(
    db: &mut PgConnection,
    code: &str,
    name: &str,
) -> Result<Option<(i64, Version)>, CommandError> {
    let sql = "INSERT INTO inventory.location (code, name) VALUES ($1, $2)
         ON CONFLICT ON CONSTRAINT location_code DO NOTHING RETURNING id, version";
    let row = sqlx::query_as(sql).bind(code).bind(name);
    Ok(row.fetch_optional(db).await?)
}

/// Nobody else can change the location until the end of the command.
pub(crate) async fn lock_location(
    db: &mut PgConnection,
    id: i64,
) -> Result<Option<Location>, CommandError> {
    let sql = "SELECT id, version, code, name FROM inventory.location WHERE id = $1
         FOR NO KEY UPDATE";
    Ok(sqlx::query_as(sql).bind(id).fetch_optional(db).await?)
}

pub(crate) async fn rename_location(
    db: &mut PgConnection,
    id: i64,
    version: Version,
    name: &str,
) -> Result<(), CommandError> {
    let sql = "UPDATE inventory.location SET version = $2, name = $3 WHERE id = $1";
    let save = sqlx::query(sql).bind(id).bind(version).bind(name);
    save.execute(db).await?;
    Ok(())
}

pub(crate) async fn location_exists(
    db: impl PgExecutor<'_>,
    id: i64,
) -> Result<bool, CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM inventory.location WHERE id = $1)";
    Ok(sqlx::query_scalar(sql).bind(id).fetch_one(db).await?)
}

/// All locations, in the order of their IDs.
pub async fn all_locations(db: impl PgExecutor<'_>) -> Result<Vec<LocationInfo>, CommandError> {
    let sql = "SELECT id, code, name FROM inventory.location ORDER BY id";
    Ok(sqlx::query_as(sql).fetch_all(db).await?)
}

pub(crate) async fn list_locations(
    db: impl PgExecutor<'_>,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<Location>, CommandError> {
    let sql = "SELECT id, version, code, name FROM inventory.location
         WHERE id > coalesce($1, 0) ORDER BY id LIMIT $2";
    let rows = sqlx::query_as(sql).bind(after).bind(limit);
    Ok(rows.fetch_all(db).await?)
}

fn apart(places: impl IntoIterator<Item = Place>) -> (Vec<i64>, Vec<i64>) {
    places.into_iter().unzip()
}

/// Locks all of these levels until the end of the command. A missing one is added with the version 0, so that two commands cannot
/// both enter the first level. The caller must save it or fail.
pub(crate) async fn lock(
    db: &mut PgConnection,
    places: &[Place],
) -> Result<HashMap<Place, Old>, CommandError> {
    let (variants, locations) = apart(places.iter().copied());
    // Always in the same order, so that two commands never wait for each other.
    let sql = "INSERT INTO inventory.level (variant_id, location_id, quantity, version)
         SELECT v, l, 0, 0 FROM unnest($1::bigint[], $2::bigint[]) AS n (v, l) ORDER BY v, l
         ON CONFLICT DO NOTHING";
    let add = sqlx::query(sql).bind(&variants).bind(&locations);
    add.execute(&mut *db).await?;
    // Another statement, so that it sees what the command before this one has saved.
    let sql = "SELECT variant_id, location_id, quantity, version FROM inventory.level
         WHERE (variant_id, location_id) IN (SELECT * FROM unnest($1::bigint[], $2::bigint[]))
         ORDER BY variant_id, location_id FOR UPDATE";
    let rows = sqlx::query_as(sql).bind(&variants).bind(&locations);
    let rows: Vec<(i64, i64, i64, i64)> = rows.fetch_all(db).await?;
    let old = rows
        .into_iter()
        .map(|(variant, location, quantity, version)| {
            ((variant, location), Old { quantity, version })
        });
    Ok(old.collect())
}

/// Saves locked levels together with their history.
pub(crate) async fn save(
    db: &mut PgConnection,
    changes: &[NewLevel],
    why: Why<'_>,
) -> Result<(), CommandError> {
    let (variants, locations) = apart(changes.iter().map(|new| new.place));
    let change: Vec<_> = changes.iter().map(|new| new.change).collect();
    let quantity: Vec<_> = changes.iter().map(|new| new.quantity).collect();
    let sql = "WITH new AS (
             SELECT * FROM unnest($1::bigint[], $2::bigint[], $3::bigint[], $4::bigint[])
                 AS n (variant_id, location_id, change, quantity)
         ), history AS (
             INSERT INTO inventory.stock_change
                 (variant_id, location_id, change, quantity, reason, note, order_id)
             SELECT variant_id, location_id, change, quantity, $5, $6, $7 FROM new
         )
         UPDATE inventory.level l SET quantity = new.quantity, version = l.version + 1
         FROM new WHERE l.variant_id = new.variant_id AND l.location_id = new.location_id";
    let save = sqlx::query(sql).bind(variants).bind(locations);
    let save = save.bind(change).bind(quantity);
    let save = save.bind(why.reason).bind(why.note).bind(why.order);
    save.execute(db).await?;
    Ok(())
}

/// The levels of these variants at all locations, in the order of the variants and locations. If nobody has entered a level, it is
/// left out. That is not zero.
pub async fn of_variants(
    db: impl PgExecutor<'_>,
    variants: &[i64],
) -> Result<Vec<StockLevel>, CommandError> {
    let sql = "SELECT variant_id AS variant, location_id AS location, quantity, reserved, version
         FROM inventory.level WHERE variant_id = ANY($1) ORDER BY variant_id, location_id";
    Ok(sqlx::query_as(sql).bind(variants).fetch_all(db).await?)
}

pub(crate) async fn at_location(
    db: impl PgExecutor<'_>,
    location: i64,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<StockLevel>, CommandError> {
    let sql = "SELECT variant_id AS variant, location_id AS location, quantity, reserved, version
         FROM inventory.level WHERE location_id = $1 AND variant_id > coalesce($2, 0)
         ORDER BY variant_id LIMIT $3";
    let rows = sqlx::query_as(sql).bind(location).bind(after).bind(limit);
    Ok(rows.fetch_all(db).await?)
}

#[derive(Clone, Debug, sqlx::FromRow)]
pub(crate) struct Change {
    pub(crate) id: i64,
    pub(crate) location: i64,
    pub(crate) change: i64,
    pub(crate) quantity: i64,
    pub(crate) reason: String,
    pub(crate) note: Option<String>,
    pub(crate) order: Option<i64>,
    pub(crate) at: i64,
}

/// The newest first.
pub(crate) async fn history(
    db: impl PgExecutor<'_>,
    variant: i64,
    location: Option<i64>,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<Change>, CommandError> {
    let sql = r#"SELECT id, location_id AS location, change, quantity, reason, note,
             order_id AS "order", (extract(epoch FROM changed_at) * 1000000)::bigint AS at
         FROM inventory.stock_change
         WHERE variant_id = $1 AND ($2::bigint IS NULL OR location_id = $2)
             AND ($3::bigint IS NULL OR id < $3)
         ORDER BY id DESC LIMIT $4"#;
    let rows = sqlx::query_as(sql).bind(variant).bind(location);
    Ok(rows.bind(before).bind(limit).fetch_all(db).await?)
}
