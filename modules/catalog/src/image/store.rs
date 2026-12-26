use std::collections::{HashMap, HashSet};

use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::file::File;
use sqlx::postgres::{PgConnection, PgExecutor};

use super::{Image, Images};
use crate::language::Languages;

/// One statement, so that everything belongs to the same version, also without a lock.
pub(crate) async fn load(db: impl PgExecutor<'_>, product: i64) -> Result<Images, CommandError> {
    let json: Option<String> = sqlx::query_scalar(
        "SELECT json_build_object('version', p.images_version, 'items', (
             SELECT coalesce(json_agg(json_build_object(
                 'id', i.id, 'file', i.file_id, 'text', i.text,
                 'linked_to', ARRAY(
                     SELECT value_id FROM catalog.image_link WHERE image_id = i.id ORDER BY value_id),
                 'translations', (
                     SELECT coalesce(json_object_agg(l.code, t.text), '{}')
                     FROM catalog.image_text t JOIN catalog.language l ON l.id = t.language_id
                     WHERE t.image_id = i.id)
             ) ORDER BY i.place), '[]')
             FROM catalog.product_image i WHERE i.product_id = p.id)
         )::text FROM catalog.product p WHERE p.id = $1",
    )
    .bind(product)
    .fetch_optional(db)
    .await?;
    let json = json.ok_or(CommandError::NotFound("product"))?;
    serde_json::from_str(&json).map_err(|_| CommandError::internal("cannot read the images"))
}

/// The IDs of all option values of a product.
pub(crate) async fn option_values(
    db: &mut PgConnection,
    product: i64,
) -> Result<HashSet<i64>, CommandError> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT v.id FROM catalog.option_value v JOIN catalog.product_option o ON o.id = v.option_id
         WHERE o.product_id = $1",
    )
    .bind(product)
    .fetch_all(db)
    .await?;
    Ok(ids.into_iter().collect())
}

/// The images that are linked to one of these option values.
pub(crate) async fn linked_to(
    db: &mut PgConnection,
    values: &[i64],
) -> Result<Vec<i64>, CommandError> {
    let sql = "SELECT DISTINCT image_id FROM catalog.image_link WHERE value_id = ANY($1)
               ORDER BY image_id";
    Ok(sqlx::query_scalar(sql).bind(values).fetch_all(db).await?)
}

/// Saves what is different, and gives new images their IDs. The product must be locked.
pub(crate) async fn save(
    db: &mut PgConnection,
    product: i64,
    before: &Images,
    after: &mut Images,
    languages: &Languages,
) -> Result<(), CommandError> {
    sqlx::query("UPDATE catalog.product SET images_version = $2 WHERE id = $1")
        .bind(product)
        .bind(after.version)
        .execute(&mut *db)
        .await?;
    let kept: Vec<_> = after.items.iter().map(|image| image.id).collect();
    sqlx::query("DELETE FROM catalog.product_image WHERE product_id = $1 AND id <> ALL($2)")
        .bind(product)
        .bind(&kept)
        .execute(&mut *db)
        .await?;
    // Old and new images in one statement, so that no place is taken twice in between.
    let files: Vec<_> = after.items.iter().map(|image| image.file).collect();
    let texts: Vec<_> = after
        .items
        .iter()
        .map(|image| image.text.as_deref())
        .collect();
    let saved: Vec<(i64, i64)> = sqlx::query_as(
        "INSERT INTO catalog.product_image AS i (product_id, file_id, text, place)
         SELECT $1, file_id, text, place - 1
         FROM unnest($2::bigint[], $3::text[]) WITH ORDINALITY AS n (file_id, text, place)
         ORDER BY place
         ON CONFLICT ON CONSTRAINT product_image_file
             DO UPDATE SET text = excluded.text, place = excluded.place
         RETURNING file_id, id",
    )
    .bind(product)
    .bind(files)
    .bind(texts)
    .fetch_all(&mut *db)
    .await?;
    let ids: HashMap<_, _> = saved.into_iter().collect();
    for image in &mut after.items {
        let id = ids.get(&image.file);
        image.id = *id.ok_or_else(|| CommandError::internal("an image was not saved"))?;
    }
    save_links(db, before, after).await?;
    save_translations(db, before, after, languages).await
}

/// The images for which `part` is not the same as before.
fn different<'a, T: PartialEq>(
    before: &Images,
    after: &'a Images,
    part: impl Fn(&Image) -> &T,
) -> Vec<&'a Image> {
    let old: HashMap<_, _> = before.items.iter().map(|image| (image.id, image)).collect();
    let is_same = |image: &Image| {
        let old = old.get(&image.id);
        old.is_some_and(|old| part(old) == part(image))
    };
    after.items.iter().filter(|image| !is_same(image)).collect()
}

async fn save_links(
    db: &mut PgConnection,
    before: &Images,
    after: &Images,
) -> Result<(), CommandError> {
    let changed = different(before, after, |image| &image.linked_to);
    if changed.is_empty() {
        return Ok(());
    }
    let ids: Vec<_> = changed.iter().map(|image| image.id).collect();
    sqlx::query("DELETE FROM catalog.image_link WHERE image_id = ANY($1)")
        .bind(ids)
        .execute(&mut *db)
        .await?;
    let links = changed
        .iter()
        .flat_map(|image| image.linked_to.iter().map(|value| (image.id, *value)));
    let (images, values): (Vec<_>, Vec<_>) = links.unzip();
    sqlx::query(
        "INSERT INTO catalog.image_link (image_id, value_id)
         SELECT * FROM unnest($1::bigint[], $2::bigint[])",
    )
    .bind(images)
    .bind(values)
    .execute(db)
    .await?;
    Ok(())
}

async fn save_translations(
    db: &mut PgConnection,
    before: &Images,
    after: &Images,
    languages: &Languages,
) -> Result<(), CommandError> {
    let changed = different(before, after, |image| &image.translations);
    if changed.is_empty() {
        return Ok(());
    }
    let ids: Vec<_> = changed.iter().map(|image| image.id).collect();
    sqlx::query("DELETE FROM catalog.image_text WHERE image_id = ANY($1)")
        .bind(ids)
        .execute(&mut *db)
        .await?;
    let language_ids: HashMap<_, _> = languages.0.iter().map(|l| (&l.code, l.id)).collect();
    let mut rows: (Vec<i64>, Vec<i64>, Vec<&str>) = Default::default();
    for image in changed {
        for (code, text) in &image.translations {
            let language = language_ids.get(code);
            let language = language.ok_or_else(|| CommandError::internal("a language is gone"))?;
            rows.0.push(image.id);
            rows.1.push(*language);
            rows.2.push(text);
        }
    }
    sqlx::query(
        "INSERT INTO catalog.image_text (image_id, language_id, text)
         SELECT * FROM unnest($1::bigint[], $2::bigint[], $3::text[])",
    )
    .bind(rows.0)
    .bind(rows.1)
    .bind(rows.2)
    .execute(db)
    .await?;
    Ok(())
}

/// How many images have a text in this language, or with `None` in any but the main one.
pub(crate) async fn count_texts(
    db: &mut PgConnection,
    language: Option<i64>,
) -> Result<i64, CommandError> {
    let sql = "SELECT count(DISTINCT image_id) FROM catalog.image_text
               WHERE $1::bigint IS NULL OR language_id = $1";
    Ok(sqlx::query_scalar(sql).bind(language).fetch_one(db).await?)
}

/// An image with its text in the language of the reader.
#[derive(sqlx::FromRow)]
pub(crate) struct ReadImage {
    pub(crate) product_id: i64,
    pub(crate) file_id: i64,
    pub(crate) text: Option<String>,
}

/// The main images of these products. Those without images are left out.
pub(crate) async fn main_images(
    db: impl PgExecutor<'_>,
    products: &[i64],
    language: Option<i64>,
) -> Result<Vec<ReadImage>, CommandError> {
    let sql = "SELECT i.product_id, i.file_id, coalesce(t.text, i.text) AS text
               FROM catalog.product_image i
               LEFT JOIN catalog.image_text t ON t.image_id = i.id AND t.language_id = $2
               WHERE i.product_id = ANY($1) AND i.place = 0";
    let images = sqlx::query_as(sql).bind(products).bind(language);
    Ok(images.fetch_all(db).await?)
}

/// By their ID.
pub(crate) fn by_id(files: Vec<File>) -> HashMap<i64, File> {
    files.into_iter().map(|file| (file.id, file)).collect()
}

/// Some products with images, after this one.
pub(crate) async fn with_images(
    db: impl PgExecutor<'_>,
    after: i64,
    limit: i64,
) -> Result<Vec<i64>, CommandError> {
    let sql = "SELECT DISTINCT product_id FROM catalog.product_image WHERE product_id > $1
               ORDER BY product_id LIMIT $2";
    let products = sqlx::query_scalar(sql).bind(after).bind(limit);
    Ok(products.fetch_all(db).await?)
}

/// The ID of the image that was added last, or 0.
pub(crate) async fn newest_image(db: impl PgExecutor<'_>) -> Result<i64, CommandError> {
    let sql = "SELECT coalesce(max(id), 0) FROM catalog.product_image";
    Ok(sqlx::query_scalar(sql).fetch_one(db).await?)
}

/// The files of the images for which nobody has asked for these copies yet. Marks them, so the next one
/// who asks does not get them again.
pub(crate) async fn without_copies(
    db: &mut PgConnection,
    products: &[i64],
    until: Option<i64>,
    recipe: i32,
) -> Result<Vec<i64>, CommandError> {
    // Whoever changes images locks the product first.
    sqlx::query("SELECT FROM catalog.product WHERE id = ANY ($1) ORDER BY id FOR UPDATE")
        .bind(products)
        .execute(&mut *db)
        .await?;
    let mut files: Vec<i64> = sqlx::query_scalar(
        "UPDATE catalog.product_image SET copies_asked = $2
         WHERE product_id = ANY ($1) AND copies_asked <> $2 AND ($3::bigint IS NULL OR id <= $3)
         RETURNING file_id",
    )
    .bind(products)
    .bind(recipe)
    .bind(until)
    .fetch_all(db)
    .await?;
    files.sort_unstable();
    files.dedup();
    Ok(files)
}

pub(crate) async fn products_with(
    db: &mut PgConnection,
    file: i64,
) -> Result<Vec<i64>, CommandError> {
    let sql = "SELECT product_id FROM catalog.product_image WHERE file_id = $1 ORDER BY product_id";
    Ok(sqlx::query_scalar(sql).bind(file).fetch_all(db).await?)
}
