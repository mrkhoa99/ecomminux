use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::{CommandError, Version};
use serde::{Deserialize, Serialize};

use crate::api::{AttributeOwner, AttributeValues, ProductOption, State, Variant};
use crate::attribute::{self, Attribute};
use crate::delivery::delivery_kinds;
use crate::product::key;
use crate::store;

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
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct ListedProduct {
    id: i64,
    name: String,
    state: String,
    version: i64,
}

/// In the order in which they were added.
pub(crate) async fn list_products(
    read: Read<ListProducts>,
    page: PageRequest,
) -> Result<Page<ListedProduct>, CommandError> {
    let state = read.input.state.map(State::as_str);
    // Three texts, so that PostgreSQL can use the best index for each.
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

/// It has no filters.
#[derive(Deserialize)]
pub(crate) struct ListDeliveryKinds {}

#[derive(Serialize)]
pub(crate) struct ListedKind {
    name: &'static str,
    description: &'static str,
    shipped: bool,
}

pub(crate) async fn list_delivery_kinds(
    read: Read<ListDeliveryKinds>,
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
