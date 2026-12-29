use ecomminux_kernel::command::{CommandError, Version};
use sqlx::postgres::{PgConnection, PgExecutor};

use super::{ForReader, Saved, SpecialValues};
use crate::attribute::{AttributeValues, difference};
use crate::market::ChannelCode;

/// One row as JSON, for a query on `catalog.special_value s`. Values of archived attributes are left
/// out.
macro_rules! special_value {
    () => {
        "json_build_object(
             'id', s.id, 'version', s.version, 'product', s.product_id, 'market', s.market_id,
             'channel', s.channel_id,
             'language', (SELECT code FROM catalog.language WHERE id = s.language_id),
             'name', s.name, 'description', s.description,
             'attributes', s.attributes - ARRAY(SELECT code FROM catalog.attribute WHERE archived))"
    };
}

fn unreadable(_: serde_json::Error) -> CommandError {
    CommandError::internal("cannot read special values")
}

/// Where special values count. Without a language, it is the main one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    pub(crate) market: Option<i64>,
    pub(crate) channel: Option<i64>,
    pub(crate) language: Option<i64>,
}

/// Before a change, take the lock of the product.
pub(crate) async fn load(
    db: impl PgExecutor<'_>,
    product: i64,
    place: Place,
) -> Result<Option<Saved>, CommandError> {
    let sql = concat!(
        "SELECT ",
        special_value!(),
        "::text FROM catalog.special_value s
          WHERE s.product_id = $1 AND s.market_id IS NOT DISTINCT FROM $2
              AND s.channel_id IS NOT DISTINCT FROM $3 AND s.language_id IS NOT DISTINCT FROM $4"
    );
    let json: Option<String> = sqlx::query_scalar(sql)
        .bind(product)
        .bind(place.market)
        .bind(place.channel)
        .bind(place.language)
        .fetch_optional(db)
        .await?;
    let read = |json: String| serde_json::from_str(&json).map_err(unreadable);
    json.map(read).transpose()
}

/// The version for a place and the code of a language. `None` if there are no values. An unknown one
/// counts as the main one, and the command that saves the values refuses it.
pub(crate) async fn version(
    db: impl PgExecutor<'_>,
    product: i64,
    market: Option<i64>,
    channel: Option<&ChannelCode>,
    language: Option<&str>,
) -> Result<Option<Version>, CommandError> {
    let version = sqlx::query_scalar(
        "SELECT version FROM catalog.special_value
         WHERE product_id = $1 AND market_id IS NOT DISTINCT FROM $2
             AND channel_id IS NOT DISTINCT FROM (SELECT id FROM catalog.channel WHERE code = $3)
             AND language_id IS NOT DISTINCT FROM (
                 SELECT id FROM catalog.language WHERE code = $4 AND NOT main)",
    )
    .bind(product)
    .bind(market)
    .bind(channel)
    .bind(language);
    Ok(version.fetch_optional(db).await?)
}

/// Which of the special values of a product to list. A language of `Some(None)` is the main one.
pub(crate) struct Filter {
    pub(crate) market: Option<i64>,
    pub(crate) channel: Option<i64>,
    pub(crate) language: Option<Option<i64>>,
}

/// In the order of their IDs.
pub(crate) async fn list(
    db: impl PgExecutor<'_>,
    product: i64,
    filter: &Filter,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<Saved>, CommandError> {
    let sql = concat!(
        "SELECT ",
        special_value!(),
        "::text FROM catalog.special_value s
          WHERE s.product_id = $1 AND ($2::bigint IS NULL OR s.market_id = $2)
              AND ($3::bigint IS NULL OR s.channel_id = $3)
              AND (NOT $4 OR s.language_id IS NOT DISTINCT FROM $5)
              AND s.id > coalesce($6::bigint, 0)
          ORDER BY s.id LIMIT $7"
    );
    let list: Vec<String> = sqlx::query_scalar(sql)
        .bind(product)
        .bind(filter.market)
        .bind(filter.channel)
        .bind(filter.language.is_some())
        .bind(filter.language.flatten())
        .bind(after)
        .bind(limit)
        .fetch_all(db)
        .await?;
    let read = |json: &String| serde_json::from_str(json).map_err(unreadable);
    list.iter().map(read).collect()
}

/// The normal values and all special ones that can count for a reader, with the options in the
/// language. One statement, so that they belong together.
pub(crate) async fn for_reader(
    db: impl PgExecutor<'_>,
    product: i64,
    channel: Option<i64>,
    language: Option<i64>,
) -> Result<ForReader, CommandError> {
    let sql = concat!(
        "SELECT json_build_object('name', p.name, 'description', p.description,
             'attributes', p.attributes
                 - ARRAY(SELECT code FROM catalog.attribute WHERE archived),
             'special', (
                 SELECT coalesce(json_agg(",
        special_value!(),
        "), '[]') FROM catalog.special_value s
                 WHERE s.product_id = p.id AND (s.language_id IS NULL OR s.language_id = $3)
                     AND (s.channel_id = $2
                         OR s.market_id = (SELECT market_id FROM catalog.channel WHERE id = $2)
                         OR (s.market_id IS NULL AND s.channel_id IS NULL))),
             'options', (
                 SELECT coalesce(json_agg(json_build_object('id', o.id, 'name', coalesce((
                     SELECT w.text FROM catalog.word w WHERE w.language_id = $3
                         AND w.option_key = lower(o.name COLLATE pg_unicode_fast) COLLATE \"C\"
                         AND w.value_key = ''
                 ), o.name), 'values', (
                     SELECT coalesce(json_agg(json_build_object('id', v.id, 'value', coalesce((
                         SELECT w.text FROM catalog.word w WHERE w.language_id = $3
                             AND w.option_key = lower(o.name COLLATE pg_unicode_fast) COLLATE \"C\"
                             AND w.value_key = lower(v.value COLLATE pg_unicode_fast) COLLATE \"C\"
                     ), v.value)) ORDER BY v.place), '[]')
                     FROM catalog.option_value v WHERE v.option_id = o.id
                 )) ORDER BY o.place), '[]')
                 FROM catalog.product_option o WHERE o.product_id = p.id),
             'variants', (
                 SELECT coalesce(json_agg(DISTINCT v.attributes
                     - ARRAY(SELECT code FROM catalog.attribute WHERE archived)), '[]')
                 FROM catalog.variant v WHERE v.product_id = p.id)
         )::text FROM catalog.product p WHERE p.id = $1"
    );
    let json: Option<String> = sqlx::query_scalar(sql)
        .bind(product)
        .bind(channel)
        .bind(language)
        .fetch_optional(db)
        .await?;
    let json = json.ok_or(CommandError::NotFound("product"))?;
    serde_json::from_str(&json).map_err(unreadable)
}

fn json(values: &AttributeValues) -> Result<String, CommandError> {
    serde_json::to_string(values)
        .map_err(|_| CommandError::internal("cannot turn the attributes into JSON"))
}

pub(crate) async fn insert(
    db: &mut PgConnection,
    values: &SpecialValues,
    place: Place,
) -> Result<Version, CommandError> {
    let version = sqlx::query_scalar(
        "INSERT INTO catalog.special_value
             (product_id, market_id, channel_id, language_id, name, description, attributes)
         VALUES ($1, $2, $3, $4, $5, $6, $7::text::jsonb) RETURNING version",
    )
    .bind(values.product)
    .bind(place.market)
    .bind(place.channel)
    .bind(place.language)
    .bind(&values.name)
    .bind(&values.description)
    .bind(json(&values.attributes)?);
    Ok(version.fetch_one(db).await?)
}

/// Gives the new version, or `None` if nothing was left and the row is gone. Values of archived
/// attributes keep the row.
pub(crate) async fn update(
    db: &mut PgConnection,
    before: &Saved,
    after: &SpecialValues,
) -> Result<Option<Version>, CommandError> {
    let (gone, new) = difference(&before.values.attributes, &after.attributes);
    let (version, is_empty): (Version, bool) = sqlx::query_as(
        "UPDATE catalog.special_value SET name = $2, description = $3,
             attributes = (attributes - $4::text[]) || $5::text::jsonb,
             version = nextval('catalog.special_version')
         WHERE id = $1
         RETURNING version, name IS NULL AND description IS NULL AND attributes = '{}'",
    )
    .bind(before.id)
    .bind(&after.name)
    .bind(&after.description)
    .bind(gone)
    .bind(json(&new)?)
    .fetch_one(&mut *db)
    .await?;
    if !is_empty {
        return Ok(Some(version));
    }
    sqlx::query("DELETE FROM catalog.special_value WHERE id = $1")
        .bind(before.id)
        .execute(db)
        .await?;
    Ok(None)
}
