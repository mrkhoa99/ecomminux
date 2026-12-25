mod market;
mod special;

use std::collections::HashSet;

use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::{CommandError, Database, Problems, Version};
use serde::{Deserialize, Serialize};

use crate::api::{AttributeOwner, AttributeValues, ProductOption, State, Variant};
use crate::attribute::{self, Attribute};
use crate::category::{self, Shown};
use crate::delivery::delivery_kinds;
use crate::language;
use crate::product::{Found, key};
use crate::product_type::{self, ProductType};
use crate::store;

pub(crate) use market::{list_channel_products, list_channels, list_markets, offers_of_product};
pub(crate) use special::{list_languages, list_special_values, values_of_product};

#[derive(Deserialize)]
pub(crate) struct OneRecord {
    id: i64,
}

/// The same fields as in [`Product`](crate::api::Product), but each variant says whether it is for sale.
#[derive(Serialize)]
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
}

#[derive(Serialize)]
struct ShownVariant {
    #[serde(flatten)]
    variant: Variant,
    for_sale: bool,
}

pub(crate) async fn one_product(read: Read<OneRecord>) -> Result<ShownProduct, CommandError> {
    let kinds = delivery_kinds(read.database.hooks())?;
    let product = store::load(read.database.read(), read.input.id).await?;
    let is_active = product.state == State::Active;
    let variants = product.variants.into_iter();
    let variants = variants.map(|variant| ShownVariant {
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
    })
}

pub(crate) async fn one_attribute(read: Read<OneRecord>) -> Result<Attribute, CommandError> {
    attribute::store::load(read.database.read(), read.input.id).await
}

pub(crate) async fn one_product_type(read: Read<OneRecord>) -> Result<ProductType, CommandError> {
    product_type::store::load(read.database.read(), read.input.id).await
}

#[derive(Deserialize)]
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

#[derive(Deserialize)]
pub(crate) struct ListAttributes {
    owner: Option<AttributeOwner>,
    /// Finds one attribute, also an archived one.
    code: Option<String>,
    /// Without it, archived attributes are left out.
    archived: Option<bool>,
}

pub(crate) async fn list_attributes(
    read: Read<ListAttributes>,
    page: PageRequest,
) -> Result<Page<Attribute>, CommandError> {
    let input = read.input;
    let everything = input.code.is_some();
    let list = attribute::store::list(
        read.database.read(),
        input.owner,
        input.code.as_deref(),
        input.archived.or((!everything).then_some(false)),
        page.after()?,
        page.one_more(),
    );
    Ok(Page::new(list.await?, &page, |attribute| attribute.id))
}

#[derive(Deserialize)]
pub(crate) struct ListProducts {
    /// Without it, archived products are left out.
    state: Option<State>,
    /// Finds one product, also an archived one.
    sku: Option<String>,
    /// Only those of this type.
    #[serde(rename = "type")]
    product_type: Option<i64>,
    /// Only those without a name in this language that counts everywhere.
    without_name_in: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct ListedProduct {
    id: i64,
    name: String,
    state: String,
    version: i64,
    /// Only for the products of one category.
    #[serde(skip)]
    #[sqlx(default)]
    place: i64,
}

/// The ID of a language that is not the main one.
async fn other_language(db: &Database, code: &str) -> Result<i64, CommandError> {
    let languages = language::store::all(db.read()).await?;
    let mut found = Found::default();
    let field = "without_name_in";
    let language = languages.other_than_main(Some(code), field, &mut found);
    if languages.is_main(Some(code)) {
        let message = "Every product has a name in the main language";
        found.add(field, "invalid", message);
    }
    found.into_problems().into_result()?;
    let language = language.ok_or_else(|| CommandError::internal("a language is missing"))?;
    Ok(language.id)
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
        input.product_type.is_some(),
        input.without_name_in.is_some(),
    ];
    if filters.iter().filter(|is_used| **is_used).count() > 1 {
        let field = if filters[2] {
            "without_name_in"
        } else {
            "type"
        };
        let mut problems = Problems::default();
        let message = "Send only one of sku, type and without_name_in";
        problems.add(field, "invalid", message);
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
        let language = other_language(&read.database, code).await?;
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
    let products: Vec<ListedProduct> = products.fetch_all(read.database.read()).await?;
    Ok(Page::new(products, &page, |product| product.id))
}

#[derive(Serialize)]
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
    fn of(category: &Shown<'_>) -> Self {
        let node = category.node;
        Self {
            id: node.id,
            version: node.version,
            parent: node.parent,
            level: category.level,
            name: node.name.clone(),
            visible: node.visible,
            shown: category.shown,
        }
    }
}

/// Not in pages, because a client needs all of it to show a tree.
#[derive(Serialize)]
pub(crate) struct ListedCategories {
    items: Vec<ListedCategory>,
}

pub(crate) async fn category_tree(read: Read<NoFilters>) -> Result<ListedCategories, CommandError> {
    let tree = category::store::load(read.database.read()).await?;
    let items = tree.in_order().iter().map(ListedCategory::of).collect();
    Ok(ListedCategories { items })
}

#[derive(Serialize)]
pub(crate) struct ShownCategory {
    #[serde(flatten)]
    category: ListedCategory,
    description: String,
}

pub(crate) async fn one_category(read: Read<OneRecord>) -> Result<ShownCategory, CommandError> {
    let id = read.input.id;
    let (tree, description) = category::store::load_with(read.database.read(), id).await?;
    let list = tree.only(&HashSet::from([id]));
    match (list.first(), description) {
        (Some(category), Some(description)) => Ok(ShownCategory {
            category: ListedCategory::of(category),
            description,
        }),
        _ => Err(CommandError::NotFound("category")),
    }
}

/// In the order of the tree.
pub(crate) async fn categories_of_product(
    read: Read<OneRecord>,
) -> Result<ListedCategories, CommandError> {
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
    let items = tree.only(&ids).iter().map(ListedCategory::of).collect();
    Ok(ListedCategories { items })
}

#[derive(Deserialize)]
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
    let products: Vec<ListedProduct> = sqlx::query_as(sql)
        .bind(page.after::<i64>()?)
        .bind(page.one_more())
        .bind(input.id)
        .bind(input.archived.unwrap_or(false))
        .fetch_all(read.database.read())
        .await?;
    if products.is_empty() {
        let sql = "SELECT EXISTS (SELECT FROM catalog.category WHERE id = $1)";
        let exists = sqlx::query_scalar(sql).bind(input.id);
        if !exists.fetch_one(read.database.read()).await? {
            return Err(CommandError::NotFound("category"));
        }
    }
    let place = |product: &ListedProduct| if inside { product.id } else { product.place };
    Ok(Page::new(products, &page, place))
}

#[derive(Deserialize)]
pub(crate) struct NoFilters {}

#[derive(Serialize)]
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
