mod image;
mod label;
mod market;
mod special;

use std::collections::{BTreeMap, HashMap, HashSet};

use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::{CommandError, Database, Problems, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{AttributeOwner, AttributeValues, ProductOption, State, Variant};
use crate::attribute::{self, Attribute};
use crate::category::{self, Shown};
use crate::delivery::delivery_kinds;
use crate::image::ImagesByValue;
use crate::label::CategoryLabel;
use crate::label::store as labels;
use crate::language;
use crate::load::store as keys;
use crate::product::{Found, key};
use crate::product_type::{self, ProductType};
use crate::shop::MainImage;
use crate::store;

pub(crate) use image::{images_of_product, list_missing_images};
pub(crate) use label::{
    list_untranslated_labels, list_words, one_word, translations_of_attribute,
    translations_of_category,
};
pub(crate) use market::{
    list_channel_products, list_channels, list_markets, offers_of_product, one_open_channel,
};
pub(crate) use special::{list_languages, list_special_values, values_of_product};

use image::{ShownImages, Texts, add_main_images, images_of};

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneRecord {
    id: i64,
}

/// A record whose names can be read in a language.
#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneInLanguage {
    id: i64,
    /// Without it, the main one.
    language: Option<String>,
}

/// The ID of the language that a request names, or `None` for the main one.
async fn language_of_reader(
    db: &Database,
    code: Option<&str>,
) -> Result<Option<i64>, CommandError> {
    if code.is_none() {
        return Ok(None);
    }
    let languages = language::store::all(db.read()).await?;
    let mut found = Found::default();
    let language = languages.other_than_main(code, "language", &mut found);
    found.into_problems().into_result()?;
    Ok(language.map(|language| language.id))
}

/// The same fields as in [`Product`](crate::api::Product), but each variant says whether it is for sale.
#[derive(Serialize, JsonSchema)]
pub(crate) struct ShownProduct {
    id: i64,
    version: Version,
    state: State,
    #[serde(rename = "type")]
    product_type: Option<i64>,
    name: String,
    description: String,
    attributes: AttributeValues,
    options: Vec<ProductOption>,
    variants: Vec<ShownVariant>,
    images: ShownImages,
    /// Its name in other programs, by source.
    keys: BTreeMap<String, String>,
}

#[derive(Serialize, JsonSchema)]
struct ShownVariant {
    #[serde(flatten)]
    variant: Variant,
    for_sale: bool,
    /// The IDs of its images, in the order in which to show them.
    images: Vec<i64>,
}

pub(crate) async fn one_product(read: Read<OneRecord>) -> Result<ShownProduct, CommandError> {
    let kinds = delivery_kinds(read.database.hooks())?;
    let product = store::load(read.database.read(), read.input.id).await?;
    let images = images_of(&read.database, read.input.id, Texts::For(None)).await?;
    let linked = images.items.iter();
    let linked = linked.map(|image| (image.id, image.linked_to.as_slice()));
    let by_value = ImagesByValue::new(linked, &product.options);
    let is_active = product.state == State::Active;
    let variants = product.variants.into_iter();
    let variants = variants.map(|variant| ShownVariant {
        images: by_value.of_variant(&variant.value_ids),
        for_sale: is_active && !variant.archived && kinds.find(&variant.delivery).is_some(),
        variant,
    });
    Ok(ShownProduct {
        id: product.id,
        version: product.version,
        state: product.state,
        product_type: product.product_type,
        name: product.name,
        description: product.description,
        attributes: product.attributes,
        options: product.options,
        variants: variants.collect(),
        images,
        keys: keys::keys(read.database.read(), product.id).await?,
    })
}

pub(crate) async fn one_attribute(read: Read<OneInLanguage>) -> Result<Attribute, CommandError> {
    let (input, db) = (read.input, read.database);
    let language = language_of_reader(&db, input.language.as_deref()).await?;
    let mut attribute = attribute::store::load(db.read(), input.id).await?;
    let one = std::iter::once(&mut attribute);
    labels::translate(db.read(), one, language).await?;
    Ok(attribute)
}

pub(crate) async fn one_product_type(read: Read<OneRecord>) -> Result<ProductType, CommandError> {
    product_type::store::load(read.database.read(), read.input.id).await
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ListProductTypes {
    /// Without it, archived types are left out.
    archived: Option<bool>,
}

pub(crate) async fn list_product_types(
    read: Read<ListProductTypes>,
    page: PageRequest,
) -> Result<Page<ProductType>, CommandError> {
    let archived = read.input.archived.unwrap_or(false);
    let (after, limit) = (page.after()?, page.one_more());
    let list = product_type::store::list(read.database.read(), archived, after, limit).await?;
    Ok(Page::new(list, &page, |product_type| product_type.id))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ListAttributes {
    /// Only those of products, or only those of variants.
    owner: Option<AttributeOwner>,
    /// Finds one attribute, also an archived one.
    code: Option<String>,
    /// Without it, archived attributes are left out.
    archived: Option<bool>,
    /// Without it, the main one.
    language: Option<String>,
}

pub(crate) async fn list_attributes(
    read: Read<ListAttributes>,
    page: PageRequest,
) -> Result<Page<Attribute>, CommandError> {
    let input = read.input;
    let everything = input.code.is_some();
    let language = language_of_reader(&read.database, input.language.as_deref()).await?;
    let list = attribute::store::list(
        read.database.read(),
        input.owner,
        input.code.as_deref(),
        input.archived.or((!everything).then_some(false)),
        page.after()?,
        page.one_more(),
    );
    let mut list = list.await?;
    labels::translate(read.database.read(), list.iter_mut(), language).await?;
    Ok(Page::new(list, &page, |attribute| attribute.id))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ListProducts {
    /// Without it, archived products are left out.
    state: Option<State>,
    /// Finds one product, also an archived one.
    sku: Option<String>,
    /// Words of the name, or how they begin. Capital letters and accents do not matter.
    find: Option<String>,
    /// Only those of this type. Can be sent with `find`.
    #[serde(rename = "type")]
    product_type: Option<i64>,
    /// Only those without a name in this language that counts everywhere.
    without_name_in: Option<String>,
    /// Only those with an image that has no text in this language.
    without_image_text_in: Option<String>,
    /// Finds one product by its key in this source, also an archived one.
    source: Option<String>,
    /// The key of a product in `source`.
    key: Option<String>,
}

#[derive(Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct ListedProduct {
    id: i64,
    name: String,
    state: String,
    version: i64,
    /// The first one, if there is any.
    #[sqlx(skip)]
    image: Option<MainImage>,
    /// Only for the products of one category.
    #[serde(skip)]
    #[sqlx(default)]
    place: i64,
}

/// The ID of a language that is not the main one.
async fn other_language(db: &Database, code: &str, field: &str) -> Result<i64, CommandError> {
    let languages = language::store::all(db.read()).await?;
    let mut found = Found::default();
    let language = languages.to_translate(code, field, &mut found);
    found.into_problems().into_result()?;
    let language = language.ok_or_else(|| CommandError::internal("a language is missing"))?;
    Ok(language.id)
}

/// What PostgreSQL looks for: each word must begin a word of the name. Nothing without any letter or digit.
async fn beginnings(db: &Database, find: &str) -> Result<Option<String>, CommandError> {
    let sql = "SELECT string_agg(quote_literal(word) || ':*', ' & ')
               FROM unnest((catalog.words_of($1))[1:10]) AS word";
    let words = sqlx::query_scalar(sql).bind(find).fetch_one(db.read());
    Ok(words.await?)
}

/// In the order in which they were added.
pub(crate) async fn list_products(
    read: Read<ListProducts>,
    page: PageRequest,
) -> Result<Page<ListedProduct>, CommandError> {
    let state = read.input.state.map(State::as_str);
    let input = &read.input;
    let filters = [
        input.sku.is_some(),
        input.find.is_some() || input.product_type.is_some(),
        input.without_name_in.is_some(),
        input.without_image_text_in.is_some(),
        input.source.is_some() || input.key.is_some(),
    ];
    if filters.iter().filter(|is_used| **is_used).count() > 1 {
        let field = if filters[2] {
            "without_name_in"
        } else if filters[3] {
            "without_image_text_in"
        } else if filters[4] {
            "source"
        } else if input.find.is_some() {
            "find"
        } else {
            "type"
        };
        let mut problems = Problems::default();
        let message = "Send only one of sku, source with key, without_name_in and without_image_text_in, or find, type or both";
        problems.add(field, "invalid", message);
        return Err(CommandError::Invalid(problems));
    }
    if input.source.is_some() != input.key.is_some() {
        let mut problems = Problems::default();
        let missing = if input.key.is_some() { "source" } else { "key" };
        problems.add(missing, "required", "Send source and key together");
        return Err(CommandError::Invalid(problems));
    }
    // One text for each case, so that PostgreSQL can use the best index.
    let products = if let Some(sku) = &read.input.sku {
        let sql = "SELECT p.id, p.name, p.state, p.version
                   FROM catalog.variant v JOIN catalog.product p ON p.id = v.product_id
                   WHERE v.sku_key = $3 AND ($4::text IS NULL OR p.state = $4)
                       AND p.id > coalesce($1::bigint, 0)
                   ORDER BY p.id LIMIT $2";
        sqlx::query_as(sql)
            .bind(page.after::<i64>()?)
            .bind(page.one_more())
            .bind(key(sku))
            .bind(state)
    } else if let (Some(source), Some(own)) = (&read.input.source, &read.input.key) {
        let sql = "SELECT p.id, p.name, p.state, p.version
                   FROM catalog.product_key k JOIN catalog.product p ON p.id = k.product_id
                   WHERE k.source = $3 AND k.key = $5 AND ($4::text IS NULL OR p.state = $4)
                       AND p.id > coalesce($1::bigint, 0)
                   LIMIT $2";
        sqlx::query_as(sql)
            .bind(page.after::<i64>()?)
            .bind(page.one_more())
            .bind(source)
            .bind(state)
            .bind(own)
    } else if let Some(find) = &read.input.find {
        let sql = "SELECT id, name, state, version FROM catalog.product
                   WHERE array_to_tsvector(catalog.words_of(name)) @@ $3::text::tsquery
                       AND id > coalesce($1::bigint, 0) AND ($5::bigint IS NULL OR type_id = $5)
                       AND CASE WHEN $4::text IS NULL THEN state <> 'archived' ELSE state = $4 END
                   ORDER BY id LIMIT $2";
        sqlx::query_as(sql)
            .bind(page.after::<i64>()?)
            .bind(page.one_more())
            .bind(beginnings(&read.database, find).await?)
            .bind(state)
            .bind(read.input.product_type)
    } else if let Some(product_type) = read.input.product_type {
        let sql = "SELECT id, name, state, version FROM catalog.product
                   WHERE type_id = $3 AND id > coalesce($1::bigint, 0)
                       AND CASE WHEN $4::text IS NULL THEN state <> 'archived' ELSE state = $4 END
                   ORDER BY id LIMIT $2";
        sqlx::query_as(sql)
            .bind(page.after::<i64>()?)
            .bind(page.one_more())
            .bind(product_type)
            .bind(state)
    } else if let Some(code) = &read.input.without_name_in {
        let language = other_language(&read.database, code, "without_name_in").await?;
        let sql = "SELECT id, name, state, version FROM catalog.product p
                   WHERE id > coalesce($1::bigint, 0)
                       AND CASE WHEN $4::text IS NULL THEN state <> 'archived' ELSE state = $4 END
                       AND NOT EXISTS (
                           SELECT FROM catalog.special_value s
                           WHERE s.product_id = p.id AND s.market_id IS NULL AND s.channel_id IS NULL
                               AND s.language_id = $3 AND s.name IS NOT NULL)
                   ORDER BY id LIMIT $2";
        sqlx::query_as(sql)
            .bind(page.after::<i64>()?)
            .bind(page.one_more())
            .bind(language)
            .bind(state)
    } else if let Some(code) = &read.input.without_image_text_in {
        let languages = language::store::all(read.database.read()).await?;
        let mut found = Found::default();
        let language = languages.other_than_main(Some(code), "without_image_text_in", &mut found);
        found.into_problems().into_result()?;
        let sql = if language.is_some() {
            "SELECT id, name, state, version FROM catalog.product p
             WHERE id > coalesce($1::bigint, 0)
                 AND CASE WHEN $4::text IS NULL THEN state <> 'archived' ELSE state = $4 END
                 AND EXISTS (
                     SELECT FROM catalog.product_image i WHERE i.product_id = p.id
                         AND NOT EXISTS (
                             SELECT FROM catalog.image_text t
                             WHERE t.image_id = i.id AND t.language_id = $3))
             ORDER BY id LIMIT $2"
        } else {
            "SELECT id, name, state, version FROM catalog.product p
             WHERE id > coalesce($1::bigint, 0) AND $3::bigint IS NULL
                 AND CASE WHEN $4::text IS NULL THEN state <> 'archived' ELSE state = $4 END
                 AND EXISTS (
                     SELECT FROM catalog.product_image i
                     WHERE i.product_id = p.id AND i.text IS NULL)
             ORDER BY id LIMIT $2"
        };
        sqlx::query_as(sql)
            .bind(page.after::<i64>()?)
            .bind(page.one_more())
            .bind(language.map(|language| language.id))
            .bind(state)
    } else if let Some(state) = state {
        let sql = "SELECT id, name, state, version FROM catalog.product
                   WHERE state = $3 AND id > coalesce($1::bigint, 0) ORDER BY id LIMIT $2";
        sqlx::query_as(sql)
            .bind(page.after::<i64>()?)
            .bind(page.one_more())
            .bind(state)
    } else {
        let sql = "SELECT id, name, state, version FROM catalog.product
                   WHERE state <> 'archived' AND id > coalesce($1::bigint, 0)
                   ORDER BY id LIMIT $2";
        sqlx::query_as(sql)
            .bind(page.after::<i64>()?)
            .bind(page.one_more())
    };
    let mut products: Vec<ListedProduct> = products.fetch_all(read.database.read()).await?;
    add_main_images(&read.database, &mut products, None).await?;
    Ok(Page::new(products, &page, |product| product.id))
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedCategory {
    id: i64,
    version: Version,
    parent: Option<i64>,
    level: u32,
    name: String,
    visible: bool,
    /// Can shoppers see it? All categories above it must be visible too.
    shown: bool,
}

impl ListedCategory {
    /// `names` has the translated ones.
    fn of(category: &Shown<'_>, names: &HashMap<i64, String>) -> Self {
        let node = category.node;
        Self {
            id: node.id,
            version: node.version,
            parent: node.parent,
            level: category.level,
            name: names.get(&node.id).unwrap_or(&node.name).clone(),
            visible: node.visible,
            shown: category.shown,
        }
    }
}

/// Not in pages, because a client needs all of it to show a tree.
#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedCategories {
    items: Vec<ListedCategory>,
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ReadTree {
    /// Without it, the main one.
    language: Option<String>,
}

/// The names of categories in the language that a request names. Empty for the main one.
async fn names_in(db: &Database, code: Option<&str>) -> Result<HashMap<i64, String>, CommandError> {
    match language_of_reader(db, code).await? {
        Some(language) => labels::category_names(db.read(), language).await,
        None => Ok(HashMap::new()),
    }
}

pub(crate) async fn category_tree(read: Read<ReadTree>) -> Result<ListedCategories, CommandError> {
    let names = names_in(&read.database, read.input.language.as_deref()).await?;
    let tree = category::store::load(read.database.read()).await?;
    let list = tree.in_order();
    let items = list
        .iter()
        .map(|category| ListedCategory::of(category, &names));
    let items = items.collect();
    Ok(ListedCategories { items })
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ShownCategory {
    #[serde(flatten)]
    category: ListedCategory,
    description: String,
}

pub(crate) async fn one_category(read: Read<OneInLanguage>) -> Result<ShownCategory, CommandError> {
    let (input, db) = (read.input, read.database);
    let id = input.id;
    let language = language_of_reader(&db, input.language.as_deref()).await?;
    let mut label = CategoryLabel::default();
    if let Some(language) = language {
        let saved = labels::of_category(db.read(), id, language).await?;
        label = saved.map(|saved| saved.label).unwrap_or_default();
    }
    let names = label.name.map(|name| (id, name)).into_iter().collect();
    let (tree, description) = category::store::load_with(db.read(), id).await?;
    let list = tree.only(&HashSet::from([id]));
    match (list.first(), description) {
        (Some(category), Some(description)) => Ok(ShownCategory {
            category: ListedCategory::of(category, &names),
            description: label.description.unwrap_or(description),
        }),
        _ => Err(CommandError::NotFound("category")),
    }
}

/// In the order of the tree.
pub(crate) async fn categories_of_product(
    read: Read<OneInLanguage>,
) -> Result<ListedCategories, CommandError> {
    let names = names_in(&read.database, read.input.language.as_deref()).await?;
    let ids: Option<Vec<i64>> = sqlx::query_scalar(
        "SELECT ARRAY(SELECT category_id FROM catalog.category_product WHERE product_id = p.id)
         FROM catalog.product p WHERE p.id = $1",
    )
    .bind(read.input.id)
    .fetch_optional(read.database.read())
    .await?;
    let ids = ids.ok_or(CommandError::NotFound("product"))?;
    let tree = category::store::load(read.database.read()).await?;
    let ids = ids.into_iter().collect();
    let list = tree.only(&ids);
    let items = list
        .iter()
        .map(|category| ListedCategory::of(category, &names));
    let items = items.collect();
    Ok(ListedCategories { items })
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ListCategoryProducts {
    id: i64,
    /// Also the products of all categories inside it.
    inside: Option<bool>,
    /// Also archived products.
    archived: Option<bool>,
}

/// In the order that staff chose. With `inside`, in the order of the IDs, because a product can have
/// another place in each category.
pub(crate) async fn list_category_products(
    read: Read<ListCategoryProducts>,
    page: PageRequest,
) -> Result<Page<ListedProduct>, CommandError> {
    let input = read.input;
    let inside = input.inside.unwrap_or(false);
    let sql = if inside {
        "WITH RECURSIVE branch AS (
             SELECT id FROM catalog.category WHERE id = $3
             UNION SELECT c.id FROM catalog.category c JOIN branch b ON c.parent_id = b.id)
         SELECT id, name, state, version FROM catalog.product
         WHERE ($4 OR state <> 'archived') AND id > coalesce($1::bigint, 0) AND id IN (
             SELECT product_id FROM catalog.category_product
             WHERE category_id = ANY(ARRAY(SELECT id FROM branch)))
         ORDER BY id LIMIT $2"
    } else {
        "SELECT p.id, p.name, p.state, p.version, c.place
         FROM catalog.category_product c JOIN catalog.product p ON p.id = c.product_id
         WHERE c.category_id = $3 AND ($4 OR p.state <> 'archived')
             AND ($1::bigint IS NULL OR c.place > $1)
         ORDER BY c.place LIMIT $2"
    };
    let mut products: Vec<ListedProduct> = sqlx::query_as(sql)
        .bind(page.after::<i64>()?)
        .bind(page.one_more())
        .bind(input.id)
        .bind(input.archived.unwrap_or(false))
        .fetch_all(read.database.read())
        .await?;
    if products.is_empty() {
        category::store::check_exists(read.database.read(), input.id).await?;
    }
    add_main_images(&read.database, &mut products, None).await?;
    let place = |product: &ListedProduct| if inside { product.id } else { product.place };
    Ok(Page::new(products, &page, place))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct NoFilters {}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedKind {
    name: &'static str,
    description: &'static str,
    shipped: bool,
}

pub(crate) async fn list_delivery_kinds(
    read: Read<NoFilters>,
    page: PageRequest,
) -> Result<Page<ListedKind>, CommandError> {
    let kinds = delivery_kinds(read.database.hooks())?;
    let after = page.after::<String>()?;
    // The page before ended with this name.
    let start = after.and_then(|name| kinds.iter().position(|kind| kind.name() == name));
    let rest = kinds.iter().skip(start.map_or(0, |place| place + 1));
    let rest = rest.take(page.limit() as usize + 1).map(|kind| ListedKind {
        name: kind.name(),
        description: kind.description(),
        shipped: kind.is_shipped(),
    });
    Ok(Page::new(rest.collect(), &page, |kind| kind.name))
}
