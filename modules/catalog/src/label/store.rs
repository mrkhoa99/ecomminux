//! Translations of categories and attributes.

use std::collections::HashMap;

use ecomminux_kernel::command::{CommandError, Version};
use schemars::JsonSchema;
use serde::Serialize;
use sqlx::postgres::{PgConnection, PgExecutor};

use super::{AttributeLabel, CategoryLabel, Saved};
use crate::attribute::Attribute;

/// Waits until nobody else translates or edits this attribute, so that no choice is removed until the
/// end. Load it only after this.
pub(crate) async fn lock_attribute(db: &mut PgConnection, id: i64) -> Result<(), CommandError> {
    let sql = "SELECT id FROM catalog.attribute WHERE id = $1 FOR UPDATE";
    let found: Option<i64> = sqlx::query_scalar(sql).bind(id).fetch_optional(db).await?;
    found.map(|_| ()).ok_or(CommandError::NotFound("attribute"))
}

pub(crate) async fn of_category(
    db: impl PgExecutor<'_>,
    category: i64,
    language: i64,
) -> Result<Option<Saved<CategoryLabel>>, CommandError> {
    let row: Option<(Version, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT version, name, description FROM catalog.category_label
         WHERE category_id = $1 AND language_id = $2",
    )
    .bind(category)
    .bind(language)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(version, name, description)| Saved {
        version,
        label: CategoryLabel { name, description },
    }))
}

/// The translated names of all categories, by ID.
pub(crate) async fn category_names(
    db: impl PgExecutor<'_>,
    language: i64,
) -> Result<HashMap<i64, String>, CommandError> {
    let sql = "SELECT category_id, name FROM catalog.category_label
               WHERE language_id = $1 AND name IS NOT NULL";
    let names: Vec<(i64, String)> = sqlx::query_as(sql).bind(language).fetch_all(db).await?;
    Ok(names.into_iter().collect())
}

/// Gives the new version, or `None` if nothing is left and there is no row.
pub(crate) async fn save_category(
    db: &mut PgConnection,
    category: i64,
    language: i64,
    label: &CategoryLabel,
) -> Result<Option<Version>, CommandError> {
    if *label == CategoryLabel::default() {
        let sql = "DELETE FROM catalog.category_label WHERE category_id = $1 AND language_id = $2";
        let delete = sqlx::query(sql).bind(category).bind(language);
        delete.execute(db).await?;
        return Ok(None);
    }
    let version = sqlx::query_scalar(
        "INSERT INTO catalog.category_label AS l (category_id, language_id, name, description)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (category_id, language_id) DO UPDATE
             SET name = excluded.name, description = excluded.description,
                 version = excluded.version
         RETURNING l.version",
    )
    .bind(category)
    .bind(language)
    .bind(&label.name)
    .bind(&label.description);
    Ok(Some(version.fetch_one(db).await?))
}

fn read_choices(name: Option<String>, choices: &str) -> Result<AttributeLabel, CommandError> {
    let choices = serde_json::from_str(choices)
        .map_err(|_| CommandError::internal("cannot read translated choices"))?;
    Ok(AttributeLabel { name, choices })
}

pub(crate) async fn of_attribute(
    db: impl PgExecutor<'_>,
    attribute: i64,
    language: i64,
) -> Result<Option<Saved<AttributeLabel>>, CommandError> {
    let row: Option<(Version, Option<String>, String)> = sqlx::query_as(
        "SELECT version, name, choices::text FROM catalog.attribute_label
         WHERE attribute_id = $1 AND language_id = $2",
    )
    .bind(attribute)
    .bind(language)
    .fetch_optional(db)
    .await?;
    let Some((version, name, choices)) = row else {
        return Ok(None);
    };
    let label = read_choices(name, &choices)?;
    Ok(Some(Saved { version, label }))
}

/// Puts the names of these attributes and their choices into a language. `None` is the main one.
pub(crate) async fn translate(
    db: impl PgExecutor<'_>,
    attributes: impl Iterator<Item = &mut Attribute>,
    language: Option<i64>,
) -> Result<(), CommandError> {
    let Some(language) = language else {
        return Ok(());
    };
    let attributes: Vec<_> = attributes.collect();
    let ids: Vec<_> = attributes.iter().map(|attribute| attribute.id).collect();
    let rows: Vec<(i64, Option<String>, String)> = sqlx::query_as(
        "SELECT attribute_id, name, choices::text FROM catalog.attribute_label
         WHERE attribute_id = ANY($1) AND language_id = $2",
    )
    .bind(ids)
    .bind(language)
    .fetch_all(db)
    .await?;
    let mut labels = HashMap::new();
    for (id, name, choices) in rows {
        labels.insert(id, read_choices(name, &choices)?);
    }
    for attribute in attributes {
        if let Some(label) = labels.get(&attribute.id) {
            label.apply(attribute);
        }
    }
    Ok(())
}

/// Gives the new version, or `None` if nothing is left and there is no row.
pub(crate) async fn save_attribute(
    db: &mut PgConnection,
    attribute: i64,
    language: i64,
    label: &AttributeLabel,
) -> Result<Option<Version>, CommandError> {
    if *label == AttributeLabel::default() {
        let sql =
            "DELETE FROM catalog.attribute_label WHERE attribute_id = $1 AND language_id = $2";
        let delete = sqlx::query(sql).bind(attribute).bind(language);
        delete.execute(db).await?;
        return Ok(None);
    }
    let choices = serde_json::to_string(&label.choices)
        .map_err(|_| CommandError::internal("cannot turn translated choices into JSON"))?;
    let version = sqlx::query_scalar(
        "INSERT INTO catalog.attribute_label AS l (attribute_id, language_id, name, choices)
         VALUES ($1, $2, $3, $4::text::jsonb)
         ON CONFLICT (attribute_id, language_id) DO UPDATE
             SET name = excluded.name, choices = excluded.choices, version = excluded.version
         RETURNING l.version",
    )
    .bind(attribute)
    .bind(language)
    .bind(&label.name)
    .bind(choices);
    Ok(Some(version.fetch_one(db).await?))
}

/// Takes the translations of removed choices away, or a later choice with the same code would get them.
pub(crate) async fn forget_choices(
    db: &mut PgConnection,
    attribute: i64,
    codes: &[&str],
) -> Result<(), CommandError> {
    sqlx::query(
        "UPDATE catalog.attribute_label
         SET choices = choices - $2::text[], version = nextval('catalog.label_version')
         WHERE attribute_id = $1 AND choices ?| $2::text[]",
    )
    .bind(attribute)
    .bind(codes)
    .execute(&mut *db)
    .await?;
    sqlx::query(
        "DELETE FROM catalog.attribute_label
         WHERE attribute_id = $1 AND name IS NULL AND choices = '{}'",
    )
    .bind(attribute)
    .execute(db)
    .await?;
    Ok(())
}

/// How many labels are translated into this language, or with `None` into any. Those of archived
/// attributes count too.
pub(crate) async fn count(
    db: &mut PgConnection,
    language: Option<i64>,
) -> Result<i64, CommandError> {
    let sql = "SELECT
             (SELECT count(name) + count(description) FROM catalog.category_label
                 WHERE $1::bigint IS NULL OR language_id = $1)
             + (SELECT count(name) FROM catalog.attribute_label
                 WHERE $1 IS NULL OR language_id = $1)
             + (SELECT count(*) FROM catalog.attribute_label, jsonb_object_keys(choices)
                 WHERE $1 IS NULL OR language_id = $1)
             + (SELECT count(*) FROM catalog.word WHERE $1 IS NULL OR language_id = $1)";
    Ok(sqlx::query_scalar(sql).bind(language).fetch_one(db).await?)
}

/// The translations of one category, in the order of the languages.
#[derive(Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct ListedCategoryLabel {
    #[serde(skip)]
    pub(crate) language_id: i64,
    language: String,
    version: Version,
    name: Option<String>,
    description: Option<String>,
}

pub(crate) async fn list_of_category(
    db: impl PgExecutor<'_>,
    category: i64,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<ListedCategoryLabel>, CommandError> {
    let list = sqlx::query_as(
        "SELECT l.language_id, g.code AS language, l.version, l.name, l.description
         FROM catalog.category_label l JOIN catalog.language g ON g.id = l.language_id
         WHERE l.category_id = $1 AND l.language_id > coalesce($2::bigint, 0)
         ORDER BY l.language_id LIMIT $3",
    )
    .bind(category)
    .bind(after)
    .bind(limit);
    Ok(list.fetch_all(db).await?)
}

/// The translations of one attribute, in the order of the languages.
#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedAttributeLabel {
    #[serde(skip)]
    pub(crate) language_id: i64,
    language: String,
    version: Version,
    #[serde(flatten)]
    label: AttributeLabel,
}

pub(crate) async fn list_of_attribute(
    db: impl PgExecutor<'_>,
    attribute: i64,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<ListedAttributeLabel>, CommandError> {
    let rows: Vec<(i64, String, Version, Option<String>, String)> = sqlx::query_as(
        "SELECT l.language_id, g.code, l.version, l.name, l.choices::text
         FROM catalog.attribute_label l JOIN catalog.language g ON g.id = l.language_id
         WHERE l.attribute_id = $1 AND l.language_id > coalesce($2::bigint, 0)
         ORDER BY l.language_id LIMIT $3",
    )
    .bind(attribute)
    .bind(after)
    .bind(limit)
    .fetch_all(db)
    .await?;
    let read = |(language_id, language, version, name, choices): (_, _, _, _, String)| {
        Ok(ListedAttributeLabel {
            language_id,
            language,
            version,
            label: read_choices(name, &choices)?,
        })
    };
    rows.into_iter().map(read).collect()
}

/// A label of a category (part 1) or an attribute (part 2) without a translation.
#[derive(sqlx::FromRow)]
pub(crate) struct Untranslated {
    pub(crate) part: i32,
    pub(crate) id: i64,
    /// Empty for the name. Otherwise `description`, or the code of a choice.
    pub(crate) key: String,
    pub(crate) text: String,
}

/// Those after this part, ID and key.
pub(crate) async fn untranslated(
    db: impl PgExecutor<'_>,
    language: i64,
    after: (i32, i64, &str),
    limit: i64,
) -> Result<Vec<Untranslated>, CommandError> {
    let list = sqlx::query_as(
        r#"SELECT part, id, key, text FROM (
             SELECT 1 AS part, c.id, '' AS key, c.name AS text
             FROM catalog.category c
             LEFT JOIN catalog.category_label l ON l.category_id = c.id AND l.language_id = $1
             WHERE l.name IS NULL
             UNION ALL
             SELECT 1, c.id, 'description', c.description
             FROM catalog.category c
             LEFT JOIN catalog.category_label l ON l.category_id = c.id AND l.language_id = $1
             WHERE l.description IS NULL AND c.description ~ '\S'
             UNION ALL
             SELECT 2, a.id, '', a.name
             FROM catalog.attribute a
             LEFT JOIN catalog.attribute_label l ON l.attribute_id = a.id AND l.language_id = $1
             WHERE l.name IS NULL AND NOT a.archived
             UNION ALL
             SELECT 2, a.id, choice->>'code', choice->>'name'
             FROM catalog.attribute a
             LEFT JOIN catalog.attribute_label l ON l.attribute_id = a.id AND l.language_id = $1
             CROSS JOIN jsonb_array_elements(a.choices) choice
             WHERE NOT a.archived AND NOT coalesce(l.choices ? (choice->>'code'), false)
         ) AS label
         WHERE (part, id, key COLLATE "C") > ($2, $3, $4)
         ORDER BY part, id, key COLLATE "C" LIMIT $5"#,
    )
    .bind(language)
    .bind(after.0)
    .bind(after.1)
    .bind(after.2)
    .bind(limit);
    Ok(list.fetch_all(db).await?)
}
