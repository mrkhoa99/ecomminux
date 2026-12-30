//! The word list: names and values of options, which all products share.
//!
//! Two words are the same if PostgreSQL makes the same lower case of them, see the migration. No code
//! here compares them, because another lower case would find other words.

use ecomminux_kernel::command::{CommandError, Version};
use schemars::JsonSchema;
use serde::Serialize;
use sqlx::postgres::{PgConnection, PgExecutor, PgPool};

/// Waits until nobody else changes words, and keeps them out. It is the whole list, so that two
/// callers with the same words in another order cannot wait for each other.
pub(crate) async fn lock(db: &mut PgConnection) -> Result<(), CommandError> {
    sqlx::raw_sql("LOCK TABLE catalog.word IN SHARE ROW EXCLUSIVE MODE")
        .execute(db)
        .await?;
    Ok(())
}

/// A word that a request names, and what is saved for it.
#[derive(sqlx::FromRow)]
pub(crate) struct Named {
    /// The place in the request, from 0.
    pub(crate) place: i64,
    /// The first place with the same word.
    pub(crate) first: i64,
    pub(crate) id: Option<i64>,
    pub(crate) version: Option<Version>,
    pub(crate) text: Option<String>,
}

/// One for each word of the request, in the same order. A value of `None` is the name of the option.
pub(crate) async fn find(
    db: &mut PgConnection,
    language: Option<i64>,
    options: &[&str],
    values: &[Option<&str>],
) -> Result<Vec<Named>, CommandError> {
    let named = sqlx::query_as(
        r#"WITH named AS (
             SELECT place - 1 AS place,
                 lower(option COLLATE pg_unicode_fast) COLLATE "C" AS option_key,
                 coalesce(lower(value COLLATE pg_unicode_fast), '') COLLATE "C" AS value_key
             FROM unnest($2::text[], $3::text[]) WITH ORDINALITY AS n (option, value, place))
         SELECT n.place, min(n.place) OVER (PARTITION BY n.option_key, n.value_key) AS first,
             w.id, w.version, w.text
         FROM named n LEFT JOIN catalog.word w ON w.language_id = $1
             AND w.option_key = n.option_key AND w.value_key = n.value_key
         ORDER BY n.place"#,
    )
    .bind(language)
    .bind(options)
    .bind(values);
    Ok(named.fetch_all(db).await?)
}

/// Adds words, or changes the text of those that exist. Gives their IDs and new versions in the same
/// order. No word may be there twice.
pub(crate) async fn save(
    db: &mut PgConnection,
    language: i64,
    options: &[&str],
    values: &[Option<&str>],
    texts: &[&str],
) -> Result<Vec<(i64, Version)>, CommandError> {
    let saved = sqlx::query_as(
        r#"WITH named AS (
             SELECT * FROM unnest($2::text[], $3::text[], $4::text[])
                 WITH ORDINALITY AS n (option, value, text, place)),
         saved AS (
             INSERT INTO catalog.word (language_id, option, value, text)
             SELECT $1, option, value, text FROM named ORDER BY place
             ON CONFLICT ON CONSTRAINT word_once DO UPDATE
                 SET text = excluded.text, version = excluded.version
             RETURNING id, version, option_key, value_key)
         SELECT s.id, s.version FROM named n JOIN saved s
             ON s.option_key = lower(n.option COLLATE pg_unicode_fast) COLLATE "C"
             AND s.value_key = coalesce(lower(n.value COLLATE pg_unicode_fast), '') COLLATE "C"
         ORDER BY n.place"#,
    )
    .bind(language)
    .bind(options)
    .bind(values)
    .bind(texts);
    Ok(saved.fetch_all(db).await?)
}

pub(crate) async fn delete(db: &mut PgConnection, ids: &[i64]) -> Result<(), CommandError> {
    sqlx::query("DELETE FROM catalog.word WHERE id = ANY($1)")
        .bind(ids)
        .execute(db)
        .await?;
    Ok(())
}

#[derive(Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct Word {
    pub(crate) id: i64,
    version: Version,
    language: String,
    option: String,
    /// `None` for the name of the option itself.
    value: Option<String>,
    text: String,
}

pub(crate) async fn load(db: impl PgExecutor<'_>, id: i64) -> Result<Word, CommandError> {
    let word = sqlx::query_as(
        "SELECT w.id, w.version, l.code AS language, w.option, w.value, w.text
         FROM catalog.word w JOIN catalog.language l ON l.id = w.language_id WHERE w.id = $1",
    );
    let word = word.bind(id).fetch_optional(db).await?;
    word.ok_or(CommandError::NotFound("word"))
}

/// In the order of their IDs. With an option, only its name and values.
pub(crate) async fn list(
    db: impl PgExecutor<'_>,
    language: i64,
    option: Option<&str>,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<Word>, CommandError> {
    let list = sqlx::query_as(
        r#"SELECT w.id, w.version, l.code AS language, w.option, w.value, w.text
         FROM catalog.word w JOIN catalog.language l ON l.id = w.language_id
         WHERE w.language_id = $1 AND w.id > coalesce($3::bigint, 0)
             AND ($2::text IS NULL
                 OR w.option_key = lower(btrim($2) COLLATE pg_unicode_fast) COLLATE "C")
         ORDER BY w.id LIMIT $4"#,
    )
    .bind(language)
    .bind(option)
    .bind(after)
    .bind(limit);
    Ok(list.fetch_all(db).await?)
}

/// A word that products use, but that has no translation.
#[derive(sqlx::FromRow)]
pub(crate) struct Untranslated {
    pub(crate) option_key: String,
    /// Empty for the name of the option itself, which no value can be.
    pub(crate) value_key: String,
    pub(crate) option: String,
    pub(crate) value: Option<String>,
    pub(crate) products: i64,
}

/// Those after these keys. Each option comes before its values. Archived products do not count.
pub(crate) async fn untranslated(
    db: &PgPool,
    language: i64,
    after: (&str, &str),
    limit: i64,
) -> Result<Vec<Untranslated>, CommandError> {
    let mut db = db.begin().await?;
    // PostgreSQL expects far more words than there are. It would spend a quarter of the time on
    // compiling the query.
    sqlx::raw_sql("SET LOCAL jit = off")
        .execute(&mut *db)
        .await?;
    // `MATERIALIZED` counts all words before it looks for translations. Without it, PostgreSQL
    // expects very few words, and can take minutes in a large shop. The texts are grouped before they
    // are made lower case, because there are far fewer texts than rows.
    let list = sqlx::query_as(
        r#"WITH options AS MATERIALIZED (
             SELECT o.id, o.name
             FROM catalog.product_option o JOIN catalog.product p ON p.id = o.product_id
             WHERE p.state <> 'archived'),
         written AS MATERIALIZED (
             SELECT o.name AS option, NULL::text AS value, count(*) AS products
             FROM options o GROUP BY o.name
             UNION ALL
             SELECT o.name, v.value, count(*)
             FROM catalog.option_value v JOIN options o ON o.id = v.option_id
             GROUP BY o.name, v.value),
         used AS MATERIALIZED (
             SELECT lower(option COLLATE pg_unicode_fast) COLLATE "C" AS option_key,
                 coalesce(lower(value COLLATE pg_unicode_fast), '') COLLATE "C" AS value_key,
                 min(option COLLATE "C") AS option, min(value COLLATE "C") AS value,
                 sum(products)::bigint AS products
             FROM written GROUP BY 1, 2)
         SELECT u.* FROM used u
         WHERE (u.option_key, u.value_key) > ($2, $3) AND NOT EXISTS (
             SELECT FROM catalog.word w WHERE w.language_id = $1
                 AND w.option_key = u.option_key AND w.value_key = u.value_key)
         ORDER BY u.option_key, u.value_key LIMIT $4"#,
    )
    .bind(language)
    .bind(after.0)
    .bind(after.1)
    .bind(limit)
    .fetch_all(&mut *db)
    .await?;
    db.commit().await?;
    Ok(list)
}
