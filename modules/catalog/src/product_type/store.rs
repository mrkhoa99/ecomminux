use ecomminux_kernel::command::CommandError;
use sqlx::postgres::{PgConnection, PgExecutor};

use super::ProductType;

/// A type as JSON, for a query on `catalog.product_type t`.
macro_rules! product_type {
    () => {
        "json_build_object('id', t.id, 'version', t.version, 'name', t.name,
             'attributes', t.attributes, 'options', t.options, 'delivery', t.delivery,
             'archived', t.archived)::text"
    };
}

fn read(json: &str) -> Result<ProductType, CommandError> {
    serde_json::from_str(json).map_err(|_| CommandError::internal("cannot read a product type"))
}

fn options(product_type: &ProductType) -> Result<String, CommandError> {
    serde_json::to_string(&product_type.options)
        .map_err(|_| CommandError::internal("cannot turn the options into JSON"))
}

/// Before a change that depends on the type, take the lock in `attribute::store`.
pub(crate) async fn load(db: impl PgExecutor<'_>, id: i64) -> Result<ProductType, CommandError> {
    let sql = concat!(
        "SELECT ",
        product_type!(),
        " FROM catalog.product_type t WHERE t.id = $1"
    );
    let json: Option<String> = sqlx::query_scalar(sql).bind(id).fetch_optional(db).await?;
    read(&json.ok_or(CommandError::NotFound("product type"))?)
}

pub(crate) async fn list(
    db: impl PgExecutor<'_>,
    archived: bool,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<ProductType>, CommandError> {
    let sql = concat!(
        "SELECT ",
        product_type!(),
        " FROM catalog.product_type t WHERE t.archived = $1 AND t.id > coalesce($2::bigint, 0)
          ORDER BY t.id LIMIT $3"
    );
    let list: Vec<String> = sqlx::query_scalar(sql)
        .bind(archived)
        .bind(after)
        .bind(limit)
        .fetch_all(db)
        .await?;
    list.iter().map(|json| read(json)).collect()
}

/// The names of all types, also of archived ones.
pub(crate) async fn names(db: &mut PgConnection) -> Result<Vec<(i64, String)>, CommandError> {
    let names = sqlx::query_as("SELECT id, name FROM catalog.product_type");
    Ok(names.fetch_all(db).await?)
}

/// Ignores the ID and the version.
pub(crate) async fn insert(
    db: &mut PgConnection,
    product_type: &ProductType,
) -> Result<i64, CommandError> {
    let id = sqlx::query_scalar(
        "INSERT INTO catalog.product_type (name, attributes, options, delivery)
         VALUES ($1, $2, $3::text::jsonb, $4) RETURNING id",
    )
    .bind(&product_type.name)
    .bind(&product_type.attributes)
    .bind(options(product_type)?)
    .bind(&product_type.delivery)
    .fetch_one(db)
    .await?;
    Ok(id)
}

pub(crate) async fn update(
    db: &mut PgConnection,
    product_type: &ProductType,
) -> Result<(), CommandError> {
    sqlx::query(
        "UPDATE catalog.product_type SET name = $2, attributes = $3, options = $4::text::jsonb,
             delivery = $5, archived = $6, version = $7
         WHERE id = $1",
    )
    .bind(product_type.id)
    .bind(&product_type.name)
    .bind(&product_type.attributes)
    .bind(options(product_type)?)
    .bind(&product_type.delivery)
    .bind(product_type.archived)
    .bind(product_type.version)
    .execute(db)
    .await?;
    Ok(())
}

/// How many products of the type have a value for one of these attributes, also a hidden or special one.
pub(crate) async fn count_with(
    db: &mut PgConnection,
    id: i64,
    codes: &[&String],
) -> Result<i64, CommandError> {
    let count = sqlx::query_scalar(
        "SELECT count(*) FROM catalog.product p WHERE p.type_id = $1 AND (p.attributes ?| $2
             OR EXISTS (SELECT FROM catalog.variant v WHERE v.product_id = p.id AND v.attributes ?| $2)
             OR EXISTS (SELECT FROM catalog.special_value s
                        WHERE s.product_id = p.id AND s.attributes ?| $2))",
    )
    .bind(id)
    .bind(codes);
    Ok(count.fetch_one(db).await?)
}

/// The attributes for which this product has a value that is not in [`Product`](crate::product::Product):
/// all special ones, and those of archived attributes.
pub(crate) async fn other_values(
    db: &mut PgConnection,
    product: i64,
) -> Result<Vec<String>, CommandError> {
    let codes = sqlx::query_scalar(
        "SELECT code FROM catalog.attribute a WHERE archived AND (
             EXISTS (SELECT FROM catalog.product WHERE id = $1 AND attributes ? a.code)
             OR EXISTS (SELECT FROM catalog.variant WHERE product_id = $1 AND attributes ? a.code))
         UNION SELECT jsonb_object_keys(attributes) FROM catalog.special_value WHERE product_id = $1",
    )
    .bind(product);
    Ok(codes.fetch_all(db).await?)
}
