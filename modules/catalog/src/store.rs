//! Loads and saves a whole product.

use std::collections::HashMap;

use ecomminux_kernel::command::{CommandError, Temporary};
use sqlx::postgres::{PgConnection, PgExecutor};

use crate::attribute::{AttributeValues, difference};
use crate::product::{Product, Variant, key};

/// Waits until nobody else changes the product. Load it only after this. One statement that locks and
/// loads can find the new version of a product with its old variants.
pub(crate) async fn lock(db: &mut PgConnection, id: i64) -> Result<(), CommandError> {
    let found = sqlx::query("SELECT FROM catalog.product WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(db)
        .await?;
    found.map(|_| ()).ok_or(CommandError::NotFound("product"))
}

/// One statement, so that everything belongs to the same version, also without a lock. The values of
/// archived attributes are left out.
pub(crate) async fn load(db: impl PgExecutor<'_>, id: i64) -> Result<Product, CommandError> {
    let json: Option<String> = sqlx::query_scalar(
        "SELECT json_build_object(
             'id', p.id, 'version', p.version, 'state', p.state,
             'type', p.type_id, 'name', p.name, 'description', p.description,
             'attributes', p.attributes
                 - ARRAY(SELECT code FROM catalog.attribute WHERE archived),
             'options', (
                 SELECT coalesce(json_agg(json_build_object('id', o.id, 'name', o.name, 'values', (
                     SELECT coalesce(json_agg(json_build_object('id', v.id, 'value', v.value)
                                              ORDER BY v.place), '[]')
                     FROM catalog.option_value v WHERE v.option_id = o.id
                 )) ORDER BY o.place), '[]')
                 FROM catalog.product_option o WHERE o.product_id = p.id),
             'variants', (
                 SELECT coalesce(json_agg(json_build_object(
                     'id', v.id, 'sku', v.sku, 'barcode', v.barcode, 'delivery', v.delivery,
                     'archived', v.archived, 'value_ids', v.value_ids, 'attributes', v.attributes
                         - ARRAY(SELECT code FROM catalog.attribute WHERE archived)) ORDER BY v.id), '[]')
                 FROM catalog.variant v WHERE v.product_id = p.id)
         )::text FROM catalog.product p WHERE p.id = $1",
    )
    .bind(id)
    .fetch_optional(db)
    .await?;
    let json = json.ok_or(CommandError::NotFound("product"))?;
    let mut product: Product =
        serde_json::from_str(&json).map_err(|_| CommandError::internal("cannot read a product"))?;
    product.name_values();
    Ok(product)
}

/// The state and the type, for a change that does not need the rest.
pub(crate) async fn state_and_type(
    db: impl PgExecutor<'_>,
    id: i64,
) -> Result<(String, Option<i64>), CommandError> {
    let sql = "SELECT state, type_id FROM catalog.product WHERE id = $1";
    let found = sqlx::query_as(sql).bind(id).fetch_optional(db).await?;
    found.ok_or(CommandError::NotFound("product"))
}

/// Waits until nobody else saves one of these new SKUs, and keeps them until the transaction ends.
///
/// The database checks SKUs only at the end of a statement. Without this, two callers with the same SKU
/// could wait for each other, and PostgreSQL needs a second to notice that. All callers take the locks
/// in the same order. SKUs share 128 locks, because PostgreSQL has room for only a few thousand.
pub(crate) async fn keep_skus(db: &mut PgConnection, keys: &[String]) -> Result<(), CommandError> {
    if keys.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtext('catalog.sku'), part) FROM (
             SELECT DISTINCT hashtext(key) & 127 AS part FROM unnest($1::text[]) key ORDER BY part
         ) AS parts",
    )
    .bind(keys)
    .execute(db)
    .await?;
    Ok(())
}

/// Which of these SKUs belong to other products, and to which. They must be in lower case.
pub(crate) async fn taken(
    db: &mut PgConnection,
    product: i64,
    keys: &[String],
) -> Result<Vec<(String, i64)>, CommandError> {
    let sql = "SELECT sku_key, product_id FROM catalog.variant
               WHERE sku_key = ANY($1) AND product_id <> $2";
    let taken = sqlx::query_as(sql).bind(keys).bind(product);
    Ok(taken.fetch_all(db).await?)
}

/// Saves a product without its options and variants, and gives its ID.
pub(crate) async fn insert(db: &mut PgConnection, product: &Product) -> Result<i64, CommandError> {
    let id = sqlx::query_scalar(
        "INSERT INTO catalog.product (name, description, state, attributes, type_id)
         VALUES ($1, $2, $3, $4::text::jsonb, $5) RETURNING id",
    )
    .bind(&product.name)
    .bind(&product.description)
    .bind(product.state.as_str())
    .bind(json(&product.attributes)?)
    .bind(product.product_type)
    .fetch_one(db)
    .await?;
    Ok(id)
}

/// Saves the product's own row.
pub(crate) async fn update(
    db: &mut PgConnection,
    before: &Product,
    product: &Product,
) -> Result<(), CommandError> {
    let (gone, new) = difference(&before.attributes, &product.attributes);
    sqlx::query(
        "UPDATE catalog.product SET name = $2, description = $3, state = $4, version = $5,
             attributes = (attributes - $6::text[]) || $7::text::jsonb, type_id = $8
         WHERE id = $1",
    )
    .bind(product.id)
    .bind(&product.name)
    .bind(&product.description)
    .bind(product.state.as_str())
    .bind(product.version)
    .bind(gone)
    .bind(json(&new)?)
    .bind(product.product_type)
    .execute(db)
    .await?;
    Ok(())
}

fn json(values: &AttributeValues) -> Result<String, CommandError> {
    serde_json::to_string(values)
        .map_err(|_| CommandError::internal("cannot turn the attributes into JSON"))
}

/// Saves what is different in the options and variants, and gives new ones their real IDs.
pub(crate) async fn save_parts(
    db: &mut PgConnection,
    before: &Product,
    after: &mut Product,
) -> Result<(), CommandError> {
    give_ids(db, after).await?;
    if before.options != after.options {
        save_options(db, after).await?;
    }
    let old: HashMap<i64, &Variant> = before.variants.iter().map(|v| (v.id, v)).collect();
    let is_new = |variant: &&Variant| !old.contains_key(&variant.id);
    let is_changed = |variant: &&Variant| old.get(&variant.id).is_some_and(|old| *old != *variant);
    // Edits first, because a new variant can take the SKU that an old one gives up.
    let changed = after.variants.iter().filter(is_changed);
    save_variants(
        db,
        after.id,
        &old,
        changed,
        "UPDATE catalog.variant v
         SET sku = n.sku, sku_key = n.sku_key, barcode = n.barcode, delivery = n.delivery,
             archived = n.archived, value_ids = n.value_ids::bigint[],
             attributes = (v.attributes - n.gone::text[]) || n.new::jsonb
         FROM unnest($2::bigint[], $3::text[], $4::text[], $5::text[], $6::text[], $7::bool[], $8::text[],
                 $9::text[], $10::text[])
             AS n (id, sku, sku_key, barcode, delivery, archived, value_ids, gone, new)
         WHERE v.id = n.id AND v.product_id = $1",
    )
    .await?;
    // Always in the same order, so that two products with the same SKUs do not block each other.
    let new = after.variants.iter().filter(is_new);
    save_variants(
        db,
        after.id,
        &old,
        new,
        "INSERT INTO catalog.variant
             (product_id, id, sku, sku_key, barcode, delivery, archived, value_ids, attributes)
         SELECT $1, id, sku, sku_key, barcode, delivery, archived, value_ids::bigint[], new::jsonb
         FROM unnest($2::bigint[], $3::text[], $4::text[], $5::text[], $6::text[], $7::bool[], $8::text[],
                 $9::text[], $10::text[])
             AS n (id, sku, sku_key, barcode, delivery, archived, value_ids, gone, new)
         ORDER BY sku_key COLLATE \"C\"",
    )
    .await
}

/// Replaces the IDs -1, -2 and so on.
async fn give_ids(db: &mut PgConnection, product: &mut Product) -> Result<(), CommandError> {
    let mut parts: Vec<&mut i64> = Vec::new();
    for option in &mut product.options {
        parts.push(&mut option.id);
        parts.extend(option.values.iter_mut().map(|value| &mut value.id));
    }
    for variant in &mut product.variants {
        parts.push(&mut variant.id);
        parts.extend(&mut variant.value_ids);
    }
    parts.retain(|id| **id < 0);
    let count = parts.iter().map(|id| -**id).max().unwrap_or(0);
    if count > 0 {
        let sql = "SELECT nextval('catalog.part_id') FROM generate_series(1, $1)";
        let mut ids: Vec<i64> = sqlx::query_scalar(sql).bind(count).fetch_all(db).await?;
        ids.sort_unstable();
        for id in parts {
            let place = usize::try_from(-*id - 1).unwrap_or_default();
            *id = *ids
                .get(place)
                .ok_or_else(|| CommandError::internal("too few new IDs"))?;
        }
    }
    for variant in &mut product.variants {
        variant.value_ids.sort_unstable();
    }
    Ok(())
}

async fn save_options(db: &mut PgConnection, product: &Product) -> Result<(), CommandError> {
    let mut options: (Vec<i64>, Vec<&str>) = Default::default();
    let mut values: (Vec<i64>, Vec<i64>, Vec<&str>) = Default::default();
    for option in &product.options {
        options.0.push(option.id);
        options.1.push(&option.name);
        for value in &option.values {
            values.0.push(value.id);
            values.1.push(option.id);
            values.2.push(&value.value);
        }
    }
    sqlx::query(
        "DELETE FROM catalog.option_value v USING catalog.product_option o
         WHERE v.option_id = o.id AND o.product_id = $1 AND v.id <> ALL($2)",
    )
    .bind(product.id)
    .bind(&values.0)
    .execute(&mut *db)
    .await?;
    sqlx::query("DELETE FROM catalog.product_option WHERE product_id = $1 AND id <> ALL($2)")
        .bind(product.id)
        .bind(&options.0)
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "INSERT INTO catalog.product_option (product_id, id, name, place)
         SELECT $1, id, name, place
         FROM unnest($2::bigint[], $3::text[]) WITH ORDINALITY AS n (id, name, place)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, place = excluded.place",
    )
    .bind(product.id)
    .bind(&options.0)
    .bind(&options.1)
    .execute(&mut *db)
    .await?;
    sqlx::query(
        "INSERT INTO catalog.option_value (id, option_id, value, place)
         SELECT id, option_id, value, place
         FROM unnest($1::bigint[], $2::bigint[], $3::text[]) WITH ORDINALITY
             AS n (id, option_id, value, place)
         ON CONFLICT (id) DO UPDATE SET value = excluded.value, place = excluded.place",
    )
    .bind(&values.0)
    .bind(&values.1)
    .bind(&values.2)
    .execute(&mut *db)
    .await?;
    Ok(())
}

async fn save_variants(
    db: &mut PgConnection,
    product: i64,
    old: &HashMap<i64, &Variant>,
    variants: impl Iterator<Item = &Variant>,
    sql: &'static str,
) -> Result<(), CommandError> {
    let variants: Vec<_> = variants.collect();
    if variants.is_empty() {
        return Ok(());
    }
    let ids: Vec<_> = variants.iter().map(|v| v.id).collect();
    let skus: Vec<_> = variants.iter().map(|v| v.sku.as_str()).collect();
    let keys: Vec<_> = variants.iter().map(|v| key(&v.sku)).collect();
    let barcodes: Vec<_> = variants.iter().map(|v| v.barcode.as_deref()).collect();
    let deliveries: Vec<_> = variants.iter().map(|v| v.delivery.as_str()).collect();
    let archived: Vec<_> = variants.iter().map(|v| v.archived).collect();
    // PostgreSQL has no list of lists with different lengths, so each list is a text.
    let list = |ids: &[i64]| {
        let ids: Vec<_> = ids.iter().map(i64::to_string).collect();
        format!("{{{}}}", ids.join(","))
    };
    let values: Vec<_> = variants.iter().map(|v| list(&v.value_ids)).collect();
    let none = AttributeValues::new();
    let (mut gone, mut new) = (Vec::new(), Vec::new());
    for variant in &variants {
        let before = old.get(&variant.id).map_or(&none, |old| &old.attributes);
        let (codes, values) = difference(before, &variant.attributes);
        // Codes have only letters, digits and underscores.
        gone.push(format!("{{{}}}", codes.join(",")));
        new.push(json(&values)?);
    }
    sqlx::query(sql)
        .bind(product)
        .bind(ids)
        .bind(skus)
        .bind(keys)
        .bind(barcodes)
        .bind(deliveries)
        .bind(archived)
        .bind(values)
        .bind(gone)
        .bind(new)
        .execute(db)
        .await
        .map_err(|error| match &error {
            // Somebody else has just taken a SKU. The next attempt finds out which one.
            sqlx::Error::Database(cause) if cause.constraint() == Some("variant_sku") => {
                CommandError::Temporary(Temporary::Busy)
            }
            _ => error.into(),
        })?;
    Ok(())
}
