use std::collections::BTreeMap;

use catalog::api::AttributeValues;
use ecomminux_kernel::api::Read;
use ecomminux_kernel::command::CommandError;
use serde::{Deserialize, Serialize};

use crate::index::Products;

#[derive(Deserialize)]
pub(crate) struct OneProduct {
    id: i64,
}

/// What the index has about a product.
#[derive(Serialize, Deserialize)]
pub(crate) struct IndexedProduct {
    id: i64,
    looks: Vec<Look>,
    variants: Vec<Variant>,
    categories: Vec<Category>,
}

#[derive(Serialize, Deserialize)]
struct Look {
    channel: i64,
    language: Option<String>,
    name: String,
    attributes: AttributeValues,
}

#[derive(Serialize, Deserialize)]
struct Variant {
    id: i64,
    sku: String,
    options: BTreeMap<String, String>,
    attributes: AttributeValues,
}

#[derive(Serialize, Deserialize)]
struct Category {
    id: i64,
    place: Option<i64>,
}

pub(crate) async fn one_product(read: Read<OneProduct>) -> Result<IndexedProduct, CommandError> {
    let slot = read.database.index_slot::<Products>().await?;
    // One statement, so that everything comes from the same write.
    let json: Option<String> = sqlx::query_scalar(
        "SELECT json_build_object('id', $2,
             'looks', json_agg(json_build_object(
                 'channel', channel_id, 'language', nullif(language, ''), 'name', name,
                 'attributes', attributes) ORDER BY channel_id, language),
             'variants', (
                 SELECT json_agg(json_build_object('id', id, 'sku', sku, 'options', options,
                     'attributes', attributes) ORDER BY id)
                 FROM search.variant WHERE slot = $1 AND product_id = $2),
             'categories', (
                 SELECT coalesce(json_agg(json_build_object('id', category_id, 'place', place)
                     ORDER BY category_id), '[]')
                 FROM search.product_category WHERE slot = $1 AND product_id = $2)
         )::text
         FROM search.product WHERE slot = $1 AND product_id = $2 HAVING count(*) > 0",
    )
    .bind(slot.number())
    .bind(read.input.id)
    .fetch_optional(read.database.read())
    .await?;
    let json = json.ok_or(CommandError::NotFound("product in the index"))?;
    serde_json::from_str(&json)
        .map_err(|_| CommandError::internal("cannot read a product of the index"))
}
