use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::CommandError;
use serde::{Deserialize, Serialize};

use crate::api::{Product, State, Variant};
use crate::delivery::delivery_kinds;
use crate::product::key;
use crate::store;

#[derive(Deserialize)]
pub(crate) struct OneProduct {
    id: i64,
}

#[derive(Serialize)]
pub(crate) struct ShownProduct {
    #[serde(flatten)]
    product: Product,
    variants: Vec<ShownVariant>,
}

#[derive(Serialize)]
struct ShownVariant {
    #[serde(flatten)]
    variant: Variant,
    for_sale: bool,
}

pub(crate) async fn one_product(read: Read<OneProduct>) -> Result<ShownProduct, CommandError> {
    let kinds = delivery_kinds(read.database.hooks())?;
    let mut product = store::load(read.database.read(), read.input.id).await?;
    let is_active = product.state == State::Active;
    let variants = std::mem::take(&mut product.variants).into_iter();
    let variants = variants.map(|variant| ShownVariant {
        for_sale: is_active && !variant.archived && kinds.find(&variant.delivery).is_some(),
        variant,
    });
    Ok(ShownProduct {
        product,
        variants: variants.collect(),
    })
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
