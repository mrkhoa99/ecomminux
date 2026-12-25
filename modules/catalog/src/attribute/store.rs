use ecomminux_kernel::command::{CommandError, Version};
use sqlx::AssertSqlSafe;
use sqlx::postgres::{PgConnection, PgExecutor};

use super::{Attribute, AttributeKind, AttributeOwner, Attributes, Stricter};

/// An attribute as JSON, for a query on `catalog.attribute a`.
macro_rules! attribute {
    () => {
        "json_build_object(
             'id', a.id, 'version', a.version, 'code', a.code, 'name', a.name, 'owner', a.owner,
             'kind', a.kind, 'unit', a.unit, 'max_length', a.max_length,
             'min', trim_scale(a.min)::text, 'max', trim_scale(a.max)::text,
             'decimals', a.decimals, 'choices', a.choices, 'required', a.required,
             'public', a.public, 'archived', a.archived)::text"
    };
}

/// No attribute can change until the transaction ends. Many callers can hold this lock together.
/// Load attributes only after it.
///
/// It is the whole table and not a row, because PostgreSQL gives a table lock in a fair order. With
/// row locks, a busy shop could keep staff from changing an attribute for ever.
pub(crate) async fn keep(db: &mut PgConnection) -> Result<(), CommandError> {
    sqlx::raw_sql("LOCK TABLE catalog.attribute IN SHARE MODE")
        .execute(db)
        .await?;
    Ok(())
}

/// Waits until nobody else changes an attribute or saves a value, and keeps them out.
pub(crate) async fn lock(db: &mut PgConnection) -> Result<(), CommandError> {
    sqlx::raw_sql("LOCK TABLE catalog.attribute IN SHARE ROW EXCLUSIVE MODE")
        .execute(db)
        .await?;
    Ok(())
}

fn read(json: &str) -> Result<Attribute, CommandError> {
    serde_json::from_str(json).map_err(|_| CommandError::internal("cannot read an attribute"))
}

pub(crate) async fn load(db: impl PgExecutor<'_>, id: i64) -> Result<Attribute, CommandError> {
    let sql = concat!(
        "SELECT ",
        attribute!(),
        " FROM catalog.attribute a WHERE a.id = $1"
    );
    let json: Option<String> = sqlx::query_scalar(sql).bind(id).fetch_optional(db).await?;
    read(&json.ok_or(CommandError::NotFound("attribute"))?)
}

/// Those with these codes, also archived ones.
pub(crate) async fn named(
    db: &mut PgConnection,
    codes: &[&str],
) -> Result<Attributes, CommandError> {
    let sql = concat!(
        "SELECT ",
        attribute!(),
        " FROM catalog.attribute a WHERE a.code = ANY($1)"
    );
    let list: Vec<String> = sqlx::query_scalar(sql).bind(codes).fetch_all(db).await?;
    let read = |json: &String| read(json).map(|attribute| (attribute.code.clone(), attribute));
    list.iter().map(read).collect()
}

/// The attributes that a product on sale needs.
pub(crate) async fn required(
    db: &mut PgConnection,
) -> Result<Vec<(AttributeOwner, String)>, CommandError> {
    let list: Vec<(bool, String)> = sqlx::query_as(
        "SELECT owner = 'variant', code FROM catalog.attribute WHERE required AND NOT archived
         ORDER BY id",
    )
    .fetch_all(db)
    .await?;
    let owner = |of_variant| match of_variant {
        true => AttributeOwner::Variant,
        false => AttributeOwner::Product,
    };
    Ok(list
        .into_iter()
        .map(|(of_variant, code)| (owner(of_variant), code))
        .collect())
}

/// Some attributes in the order of their IDs.
pub(crate) async fn list(
    db: impl PgExecutor<'_>,
    owner: Option<AttributeOwner>,
    code: Option<&str>,
    archived: Option<bool>,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<Attribute>, CommandError> {
    let sql = concat!(
        "SELECT ",
        attribute!(),
        " FROM catalog.attribute a
          WHERE ($1::text IS NULL OR a.owner = $1) AND ($2::text IS NULL OR a.code = $2)
              AND ($3::bool IS NULL OR a.archived = $3) AND a.id > coalesce($4::bigint, 0)
          ORDER BY a.id LIMIT $5"
    );
    let list: Vec<String> = sqlx::query_scalar(sql)
        .bind(owner.map(AttributeOwner::as_str))
        .bind(code)
        .bind(archived)
        .bind(after)
        .bind(limit)
        .fetch_all(db)
        .await?;
    list.iter().map(|json| read(json)).collect()
}

/// The codes of all attributes of this kind for products.
pub(crate) async fn codes_of_kind(
    db: impl PgExecutor<'_>,
    kind: AttributeKind,
) -> Result<Vec<String>, CommandError> {
    let sql = "SELECT code FROM catalog.attribute WHERE owner = 'product' AND kind = $1";
    let codes = sqlx::query_scalar(sql).bind(kind.as_str());
    Ok(codes.fetch_all(db).await?)
}

/// How many attributes are not archived.
pub(crate) async fn count(db: &mut PgConnection) -> Result<i64, CommandError> {
    let sql = "SELECT count(*) FROM catalog.attribute WHERE NOT archived";
    Ok(sqlx::query_scalar(sql).fetch_one(db).await?)
}

pub(crate) async fn insert(
    db: &mut PgConnection,
    attribute: &Attribute,
) -> Result<i64, CommandError> {
    let id = sqlx::query_scalar(
        "INSERT INTO catalog.attribute
             (code, owner, kind, name, unit, max_length, min, max, decimals, choices, required, public)
         VALUES ($1, $2, $3, $4, $5, $6::bigint, $7::text::numeric, $8::text::numeric, $9::bigint,
             $10::text::jsonb, $11, $12)
         RETURNING id",
    )
    .bind(&attribute.code)
    .bind(attribute.owner.as_str())
    .bind(attribute.kind.as_str())
    .bind(&attribute.name)
    .bind(&attribute.unit)
    .bind(attribute.max_length.map(i64::from))
    .bind(&attribute.min)
    .bind(&attribute.max)
    .bind(attribute.decimals.map(i64::from))
    .bind(choices(attribute)?)
    .bind(attribute.required)
    .bind(attribute.public)
    .fetch_one(db)
    .await?;
    Ok(id)
}

pub(crate) async fn update(
    db: &mut PgConnection,
    attribute: &Attribute,
    version: Version,
) -> Result<(), CommandError> {
    sqlx::query(
        "UPDATE catalog.attribute SET name = $2, unit = $3, max_length = $4::bigint,
             min = $5::text::numeric, max = $6::text::numeric, decimals = $7::bigint,
             choices = $8::text::jsonb, required = $9, public = $10, archived = $11, version = $12
         WHERE id = $1",
    )
    .bind(attribute.id)
    .bind(&attribute.name)
    .bind(&attribute.unit)
    .bind(attribute.max_length.map(i64::from))
    .bind(&attribute.min)
    .bind(&attribute.max)
    .bind(attribute.decimals.map(i64::from))
    .bind(choices(attribute)?)
    .bind(attribute.required)
    .bind(attribute.public)
    .bind(attribute.archived)
    .bind(version)
    .execute(db)
    .await?;
    Ok(())
}

fn choices(attribute: &Attribute) -> Result<String, CommandError> {
    serde_json::to_string(&attribute.choices)
        .map_err(|_| CommandError::internal("cannot turn the choices into JSON"))
}

/// How many products have a value that breaks this rule of the attribute, also archived products and
/// special values.
pub(crate) async fn count_broken(
    db: &mut PgConnection,
    attribute: &Attribute,
    rule: Stricter,
) -> Result<i64, CommandError> {
    let table = match attribute.owner {
        AttributeOwner::Product => {
            "SELECT id AS product, attributes FROM catalog.product
             UNION ALL SELECT product_id, attributes FROM catalog.special_value"
        }
        AttributeOwner::Variant => "SELECT product_id AS product, attributes FROM catalog.variant",
    };
    // `limits` is a list, so that every rule can use the same statement.
    let (is_broken, limits) = match rule {
        Stricter::MaxLength => (
            "length(attributes->>$1) > $2[1]::bigint",
            attribute.max_length.iter().map(u32::to_string).collect(),
        ),
        Stricter::Decimals => (
            "scale(trim_scale((attributes->>$1)::numeric)) > $2[1]::bigint",
            attribute.decimals.iter().map(u32::to_string).collect(),
        ),
        Stricter::Min => (
            "(attributes->>$1)::numeric < $2[1]::numeric",
            attribute.min.iter().cloned().collect(),
        ),
        Stricter::Max => (
            "(attributes->>$1)::numeric > $2[1]::numeric",
            attribute.max.iter().cloned().collect(),
        ),
        // One choice is a text and several are a list. This works for both.
        Stricter::Choices => (
            "NOT attributes->$1 <@ to_jsonb($2)",
            attribute.choices.iter().map(|c| c.code.clone()).collect(),
        ),
    };
    let limits: Vec<String> = limits;
    let sql = format!(
        "SELECT count(DISTINCT product) FROM ({table}) AS saved WHERE attributes ? $1 AND {is_broken}"
    );
    let count = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(&attribute.code)
        .bind(limits)
        .fetch_one(db)
        .await?;
    Ok(count)
}
