//! Finds products by the keys and SKUs of other programs.

use std::collections::{BTreeMap, HashMap};

use ecomminux_kernel::command::{CommandError, Temporary, Version};
use sqlx::postgres::{PgConnection, PgExecutor};

use super::places::Known;
use crate::commands::LoadProduct;
use crate::product::key;

/// A fingerprint of everything that a line can say about the places of the product `p`. Names and
/// parents of categories are in it, because a path can mean another category after a change.
macro_rules! stamp {
    () => {
        "md5(concat(
             (SELECT string_agg(category_id::text, ',' ORDER BY category_id)
              FROM catalog.category_product WHERE product_id = p.id), '|',
             (SELECT string_agg(concat(market_id, offered), ',' ORDER BY market_id)
              FROM catalog.market_product WHERE product_id = p.id), '|',
             (SELECT string_agg(concat(channel_id, offered), ',' ORDER BY channel_id)
              FROM catalog.channel_product WHERE product_id = p.id), '|',
             (SELECT string_agg(concat(id, ':', version), ',' ORDER BY id)
              FROM catalog.special_value WHERE product_id = p.id), '|',
             (SELECT concat(count(*), ':', sum(version), ':',
                  sum(id::numeric * coalesce(parent_id, 0))) FROM catalog.category)))"
    };
}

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
    let saved = sqlx::query(concat!(
        "INSERT INTO catalog.product_key AS k (source, key, product_id, line, version, places)
         SELECT $1, $2, p.id, $4, $5, concat(CASE WHEN $6 THEN ",
        stamp!(),
        " END, ' ', CASE WHEN $7 THEN p.images_version END) FROM catalog.product p WHERE p.id = $3
         ON CONFLICT (source, key) DO UPDATE
             SET line = excluded.line, version = excluded.version, places = excluded.places
             WHERE k.product_id = excluded.product_id"
    ))
    .bind(&line.source)
    .bind(&line.key)
    .bind(product)
    .bind(line.fingerprint.as_slice())
    .bind(version)
    .bind(line.has_places())
    .bind(line.images.is_some())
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
    let have_places: Vec<_> = lines.iter().map(LoadProduct::has_places).collect();
    let have_images: Vec<_> = lines.iter().map(|line| line.images.is_some()).collect();
    let ids = sqlx::query_scalar(concat!(
        "SELECT p.id FROM unnest($2::text[], $3::bytea[], $4::bool[], $5::bool[]) WITH ORDINALITY
             AS n (key, line, has_places, has_images, place)
         LEFT JOIN catalog.product_key k ON k.source = $1 AND k.key = n.key AND k.line = n.line
         LEFT JOIN catalog.product p ON p.id = k.product_id AND p.version = k.version
             AND CASE WHEN n.has_places OR n.has_images
                 THEN k.places = concat(CASE WHEN n.has_places THEN ",
        stamp!(),
        " END, ' ', CASE WHEN n.has_images THEN p.images_version END) ELSE true END
             -- An image that has failed gets another chance.
             AND NOT (n.has_images AND EXISTS (
                 SELECT FROM catalog.loaded_image i
                 WHERE i.product_id = p.id AND i.source = $1 AND i.place IS NOT NULL
                     AND i.image_id IS NULL
                     AND (i.asked_at IS NULL OR i.asked_at < now() - interval '1 day')))
         ORDER BY n.place"
    ))
    .bind(&first.source)
    .bind(keys)
    .bind(fingerprints)
    .bind(have_places)
    .bind(have_images)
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

/// The categories of these paths by the place of the path, and whether the product is in them.
pub(crate) async fn categories(
    db: &mut PgConnection,
    paths: &[Vec<String>],
    product: Option<i64>,
) -> Result<HashMap<usize, (i64, bool)>, CommandError> {
    let keys = |path: &Vec<String>| path.iter().map(|name| key(name)).collect::<Vec<_>>();
    let paths: Vec<_> = paths.iter().map(keys).collect();
    let paths = serde_json::to_string(&paths)
        .map_err(|_| CommandError::internal("cannot write the paths as JSON"))?;
    let rows: Vec<(i64, i64, bool)> = sqlx::query_as(
        "WITH RECURSIVE wanted AS (
             SELECT place, names FROM jsonb_array_elements($1::text::jsonb) WITH ORDINALITY
                 AS n (names, place)
         ), step AS (
             SELECT w.place, w.names, 1 AS depth, c.id FROM wanted w
             JOIN catalog.category c ON c.parent_id IS NULL
                 AND lower(c.name COLLATE pg_unicode_fast) COLLATE \"C\" = w.names ->> 0
             UNION ALL
             SELECT s.place, s.names, s.depth + 1, c.id FROM step s
             JOIN catalog.category c ON c.parent_id = s.id
                 AND lower(c.name COLLATE pg_unicode_fast) COLLATE \"C\" = s.names ->> s.depth
         )
         SELECT place - 1, id, EXISTS (
             SELECT FROM catalog.category_product WHERE category_id = id AND product_id = $2)
         FROM step WHERE depth = jsonb_array_length(names)",
    )
    .bind(paths)
    .bind(product)
    .fetch_all(db)
    .await?;
    let row = |(place, id, is_inside)| Some((usize::try_from(place).ok()?, (id, is_inside)));
    Ok(rows.into_iter().filter_map(row).collect())
}

pub(crate) async fn places(
    db: &mut PgConnection,
    product: Option<i64>,
    markets: &[String],
    channels: &[String],
) -> Result<Known, CommandError> {
    type Row = (bool, String, i64, Option<bool>);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT true, m.code, m.id, p.offered FROM catalog.market m
         LEFT JOIN catalog.market_product p ON p.market_id = m.id AND p.product_id = $1
         WHERE m.code = ANY ($2)
         UNION ALL
         SELECT false, c.code, c.id, p.offered FROM catalog.channel c
         LEFT JOIN catalog.channel_product p ON p.channel_id = c.id AND p.product_id = $1
         WHERE c.code = ANY ($3)",
    )
    .bind(product)
    .bind(markets)
    .bind(channels)
    .fetch_all(&mut *db)
    .await?;
    let main_language = sqlx::query_scalar("SELECT code FROM catalog.language WHERE main")
        .fetch_optional(db)
        .await?;
    let of = |wanted: bool| {
        let rows = rows
            .iter()
            .filter(move |(is_market, ..)| *is_market == wanted);
        rows.map(|(_, code, id, offered)| (code.clone(), (*id, *offered)))
            .collect()
    };
    Ok(Known {
        markets: of(true),
        channels: of(false),
        main_language,
    })
}
