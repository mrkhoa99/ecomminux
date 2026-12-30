use std::collections::HashMap;

use ecomminux_kernel::command::CommandError;
use schemars::JsonSchema;
use serde::Serialize;
use sqlx::postgres::{PgConnection, PgExecutor};
use sqlx::types::Json;

use super::images::Wanted;

/// An address that a source has given for a product.
#[derive(Debug, sqlx::FromRow)]
pub(crate) struct LoadedImage {
    pub(crate) id: i64,
    pub(crate) product_id: i64,
    pub(crate) source: String,
    pub(crate) address: String,
    /// `None` if the last load no longer had it.
    pub(crate) place: Option<i32>,
    pub(crate) wanted: Json<Wanted>,
    /// `None` until it is there.
    pub(crate) image_id: Option<i64>,
}

/// In their order. Those that are no longer wanted come last.
pub(crate) async fn load(
    db: &mut PgConnection,
    product: i64,
    source: &str,
) -> Result<Vec<LoadedImage>, CommandError> {
    let list = sqlx::query_as(
        "SELECT id, product_id, source, address, place, wanted, image_id FROM catalog.loaded_image
         WHERE product_id = $1 AND source = $2 ORDER BY place, id",
    )
    .bind(product)
    .bind(source);
    Ok(list.fetch_all(db).await?)
}

pub(crate) async fn one(
    db: &mut PgConnection,
    id: i64,
) -> Result<Option<LoadedImage>, CommandError> {
    let one = sqlx::query_as(
        "SELECT id, product_id, source, address, place, wanted, image_id FROM catalog.loaded_image
         WHERE id = $1",
    )
    .bind(id);
    Ok(one.fetch_optional(db).await?)
}

pub(crate) async fn product_of(
    db: &mut PgConnection,
    id: i64,
) -> Result<Option<i64>, CommandError> {
    let sql = "SELECT product_id FROM catalog.loaded_image WHERE id = $1";
    Ok(sqlx::query_scalar(sql).bind(id).fetch_optional(db).await?)
}

/// `None` if nobody waits for it any more.
pub(crate) async fn address(
    db: impl PgExecutor<'_>,
    id: i64,
) -> Result<Option<String>, CommandError> {
    let sql = "SELECT address FROM catalog.loaded_image
               WHERE id = $1 AND place IS NOT NULL AND image_id IS NULL";
    Ok(sqlx::query_scalar(sql).bind(id).fetch_optional(db).await?)
}

pub(crate) async fn want(
    db: &mut PgConnection,
    product: i64,
    source: &str,
    address: &str,
    place: Option<i32>,
    wanted: &Wanted,
) -> Result<(), CommandError> {
    sqlx::query(
        "INSERT INTO catalog.loaded_image (product_id, source, address, place, wanted)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT ON CONSTRAINT loaded_image_address
             DO UPDATE SET place = excluded.place, wanted = excluded.wanted",
    )
    .bind(product)
    .bind(source)
    .bind(address)
    .bind(place)
    .bind(Json(wanted))
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn no_longer_want(db: &mut PgConnection, ids: &[i64]) -> Result<(), CommandError> {
    sqlx::query("UPDATE catalog.loaded_image SET place = NULL WHERE id = ANY ($1)")
        .bind(ids)
        .execute(db)
        .await?;
    Ok(())
}

/// Marks the images that need a job, and gives them. A job that has not ended for a day is lost.
pub(crate) async fn ask(
    db: &mut PgConnection,
    product: i64,
    source: &str,
) -> Result<Vec<i64>, CommandError> {
    let ids = sqlx::query_scalar(
        "UPDATE catalog.loaded_image SET asked_at = now(), code = NULL, message = NULL
         WHERE product_id = $1 AND source = $2 AND place IS NOT NULL AND image_id IS NULL
             AND (asked_at IS NULL OR asked_at < now() - interval '1 day')
         RETURNING id",
    )
    .bind(product)
    .bind(source);
    Ok(ids.fetch_all(db).await?)
}

pub(crate) async fn arrived(
    db: &mut PgConnection,
    id: i64,
    image: i64,
) -> Result<(), CommandError> {
    sqlx::query(
        "UPDATE catalog.loaded_image
         SET image_id = $2, asked_at = NULL, code = NULL, message = NULL WHERE id = $1",
    )
    .bind(id)
    .bind(image)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn failed(
    db: &mut PgConnection,
    id: i64,
    code: &str,
    message: &str,
) -> Result<(), CommandError> {
    sqlx::query(
        "UPDATE catalog.loaded_image SET asked_at = NULL, code = $2, message = $3 WHERE id = $1",
    )
    .bind(id)
    .bind(code)
    .bind(message)
    .execute(db)
    .await?;
    Ok(())
}

/// Removes the addresses that are no longer wanted.
pub(crate) async fn forget(
    db: &mut PgConnection,
    product: i64,
    source: &str,
) -> Result<(), CommandError> {
    let sql = "DELETE FROM catalog.loaded_image
               WHERE product_id = $1 AND source = $2 AND place IS NULL";
    sqlx::query(sql)
        .bind(product)
        .bind(source)
        .execute(db)
        .await?;
    Ok(())
}

/// The IDs of the option values of a product, by the keys of the option and the value.
pub(crate) async fn values_by_name(
    db: &mut PgConnection,
    product: i64,
) -> Result<HashMap<(String, String), i64>, CommandError> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT o.name, v.value, v.id FROM catalog.product_option o
         JOIN catalog.option_value v ON v.option_id = o.id WHERE o.product_id = $1",
    )
    .bind(product)
    .fetch_all(db)
    .await?;
    let row = |(option, value, id): (String, String, i64)| {
        (
            (crate::product::key(&option), crate::product::key(&value)),
            id,
        )
    };
    Ok(rows.into_iter().map(row).collect())
}

/// An image that a source wants, but that is not there.
#[derive(Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct MissingImage {
    pub(crate) id: i64,
    product: i64,
    /// In the source.
    key: String,
    address: String,
    /// `waiting`, `failed`, or `removed` by staff.
    state: String,
    code: Option<String>,
    message: Option<String>,
}

pub(crate) async fn missing(
    db: impl PgExecutor<'_>,
    source: &str,
    state: Option<&str>,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<MissingImage>, CommandError> {
    let list = sqlx::query_as(
        "SELECT * FROM (
             SELECT i.id, i.product_id AS product, k.key, i.address, i.code, i.message,
                 CASE WHEN i.asked_at IS NOT NULL THEN 'waiting' WHEN i.code IS NOT NULL THEN 'failed'
                     ELSE 'removed' END AS state
             FROM catalog.loaded_image i
             JOIN catalog.product_key k ON k.product_id = i.product_id AND k.source = i.source
             WHERE i.source = $1 AND i.image_id IS NULL AND i.place IS NOT NULL
                 AND i.id > coalesce($3::bigint, 0)
         ) missing WHERE $2::text IS NULL OR state = $2 ORDER BY id LIMIT $4",
    )
    .bind(source)
    .bind(state)
    .bind(after)
    .bind(limit);
    Ok(list.fetch_all(db).await?)
}
