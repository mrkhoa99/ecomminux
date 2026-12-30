use std::collections::BTreeMap;

use catalog::api::{AttributeValues, ChannelCode, channel_codes};
use ecomminux_kernel::api::Read;
use ecomminux_kernel::command::CommandError;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::index::Products;

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneProduct {
    id: i64,
}

/// What the index has about a product.
#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct IndexedProduct<L = Look<ChannelCode>> {
    id: i64,
    looks: Vec<L>,
    variants: Vec<Variant>,
    categories: Vec<Category>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct Look<C> {
    channel: C,
    language: Option<String>,
    name: String,
    attributes: AttributeValues,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct Variant {
    id: i64,
    sku: String,
    options: BTreeMap<String, String>,
    attributes: AttributeValues,
}

#[derive(Serialize, Deserialize, JsonSchema)]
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
    let unreadable = |_| CommandError::internal("cannot read a product of the index");
    // The index has the IDs of the channels.
    let own: IndexedProduct<Look<i64>> = serde_json::from_str(&json).map_err(unreadable)?;
    let channels: Vec<_> = own.looks.iter().map(|look| look.channel).collect();
    let codes = channel_codes(read.database.read(), &channels).await?;
    let look = |look: Look<i64>| {
        Some(Look {
            channel: codes.get(&look.channel)?.clone(),
            language: look.language,
            name: look.name,
            attributes: look.attributes,
        })
    };
    Ok(IndexedProduct {
        id: own.id,
        looks: own.looks.into_iter().filter_map(look).collect(),
        variants: own.variants,
        categories: own.categories,
    })
}
