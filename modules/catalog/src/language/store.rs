use ecomminux_kernel::command::{CommandError, Version};
use sqlx::postgres::{PgConnection, PgExecutor};

use super::{Language, Languages};

/// No language can change until the transaction ends. Many callers can hold this lock together. Load
/// languages only after it.
pub(crate) async fn keep(db: &mut PgConnection) -> Result<(), CommandError> {
    sqlx::raw_sql("LOCK TABLE catalog.language IN SHARE MODE")
        .execute(db)
        .await?;
    Ok(())
}

/// Waits until nobody else changes a language, or saves values or translations in one, and keeps them out.
pub(crate) async fn lock(db: &mut PgConnection) -> Result<(), CommandError> {
    sqlx::raw_sql("LOCK TABLE catalog.language IN SHARE ROW EXCLUSIVE MODE")
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn all(db: impl PgExecutor<'_>) -> Result<Languages, CommandError> {
    let sql = "SELECT id, version, code, name, main FROM catalog.language ORDER BY id";
    Ok(Languages(sqlx::query_as(sql).fetch_all(db).await?))
}

/// Gives the ID.
pub(crate) async fn insert(
    db: &mut PgConnection,
    code: &str,
    name: &str,
    main: bool,
) -> Result<i64, CommandError> {
    let sql = "INSERT INTO catalog.language (code, name, main) VALUES ($1, $2, $3) RETURNING id";
    let id = sqlx::query_scalar(sql).bind(code).bind(name).bind(main);
    Ok(id.fetch_one(db).await?)
}

pub(crate) async fn update(
    db: &mut PgConnection,
    language: &Language,
    version: Version,
) -> Result<(), CommandError> {
    sqlx::query("UPDATE catalog.language SET name = $2, main = $3, version = $4 WHERE id = $1")
        .bind(language.id)
        .bind(&language.name)
        .bind(language.main)
        .bind(version)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn delete(db: &mut PgConnection, id: i64) -> Result<(), CommandError> {
    sqlx::query("DELETE FROM catalog.language WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// How many products have a value in this language, or with `None` in any but the main one. Values of
/// archived attributes count too.
pub(crate) async fn count_products(
    db: &mut PgConnection,
    language: Option<i64>,
) -> Result<i64, CommandError> {
    let sql = "SELECT count(DISTINCT product_id) FROM catalog.special_value
               WHERE language_id IS NOT NULL AND ($1::bigint IS NULL OR language_id = $1)";
    Ok(sqlx::query_scalar(sql).bind(language).fetch_one(db).await?)
}
