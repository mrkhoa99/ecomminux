//! Finds products by the keys and SKUs of other programs.

use std::collections::BTreeMap;

use ecomminux_kernel::command::{CommandError, Temporary, Version};
use sqlx::postgres::{PgConnection, PgExecutor};

use crate::commands::LoadProduct;

/// Which product a line means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    /// It has this key.
    Known(i64),
    /// It has SKUs of the line, and no key in this source.
    BySku(i64),
    New,
    /// The SKUs belong to these products, and they do not fit. In the order of the SKUs.
    Others(Vec<(String, i64)>),
}

/// `skus` are in lower case.
pub(crate) async fn owner(
    db: &mut PgConnection,
    source: &str,
    key: &str,
    skus: &[String],
) -> Result<Owner, CommandError> {
    // One query, because another load could add the product between two. Its SKUs would then seem to
    // belong to somebody else.
    type Row = (Option<i64>, Option<String>, Option<i64>, bool);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT known.id, v.sku_key, v.product_id, EXISTS (
             SELECT FROM catalog.product_key k WHERE k.product_id = v.product_id AND k.source = $1)
         FROM (SELECT (SELECT product_id FROM catalog.product_key WHERE source = $1 AND key = $2) AS id)
             AS known
         LEFT JOIN catalog.variant v ON known.id IS NULL AND v.sku_key = ANY($3)
         ORDER BY v.sku_key",
    )
    .bind(source)
    .bind(key)
    .bind(skus)
    .fetch_all(db)
    .await?;
    if let Some((Some(id), ..)) = rows.first() {
        return Ok(Owner::Known(*id));
    }
    let found = rows.into_iter();
    let found = found.filter_map(|(_, sku, id, has_key)| Some((sku?, id?, has_key)));
    let found: Vec<(String, i64, bool)> = found.collect();
    let Some((_, first, has_key)) = found.first() else {
        return Ok(Owner::New);
    };
    if !has_key && found.iter().all(|(_, id, _)| id == first) {
        return Ok(Owner::BySku(*first));
    }
    let others = found.into_iter().map(|(sku, id, _)| (sku, id));
    Ok(Owner::Others(others.collect()))
}

/// Remembers the key, and what was loaded.
pub(crate) async fn save(
    db: &mut PgConnection,
    line: &LoadProduct,
    product: i64,
    version: Version,
) -> Result<(), CommandError> {
    let saved = sqlx::query(
        "INSERT INTO catalog.product_key AS k (source, key, product_id, line, version)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (source, key) DO UPDATE SET line = excluded.line, version = excluded.version
             WHERE k.product_id = excluded.product_id",
    )
    .bind(&line.source)
    .bind(&line.key)
    .bind(product)
    .bind(line.fingerprint.as_slice())
    .bind(version)
    .execute(db)
    .await?;
    // Somebody else has just given the key to another product. The next attempt finds it.
    if saved.rows_affected() == 0 {
        return Err(CommandError::Temporary(Temporary::Busy));
    }
    Ok(())
}

/// The product of each line that was already loaded like this, if nobody has changed it since.
pub(crate) async fn unchanged(
    db: impl PgExecutor<'_>,
    lines: &[LoadProduct],
) -> Result<Vec<Option<i64>>, CommandError> {
    let Some(first) = lines.first() else {
        return Ok(Vec::new());
    };
    let keys: Vec<_> = lines.iter().map(|line| line.key.as_str()).collect();
    let fingerprints: Vec<_> = lines
        .iter()
        .map(|line| line.fingerprint.as_slice())
        .collect();
    let ids = sqlx::query_scalar(
        "SELECT p.id FROM unnest($2::text[], $3::bytea[]) WITH ORDINALITY AS n (key, line, place)
         LEFT JOIN catalog.product_key k ON k.source = $1 AND k.key = n.key AND k.line = n.line
         LEFT JOIN catalog.product p ON p.id = k.product_id AND p.version = k.version
         ORDER BY n.place",
    )
    .bind(&first.source)
    .bind(keys)
    .bind(fingerprints)
    .fetch_all(db)
    .await?;
    Ok(ids)
}

/// The key of a product in each source.
pub(crate) async fn keys(
    db: impl PgExecutor<'_>,
    product: i64,
) -> Result<BTreeMap<String, String>, CommandError> {
    let sql = "SELECT source, key FROM catalog.product_key WHERE product_id = $1";
    let keys: Vec<(String, String)> = sqlx::query_as(sql).bind(product).fetch_all(db).await?;
    Ok(keys.into_iter().collect())
}
