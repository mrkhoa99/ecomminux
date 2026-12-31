//! One product for shoppers, as the index has it.

use std::collections::BTreeMap;

use catalog::api::{
    AttributeValues, ChannelCode, MainImage, main_images, open_channel, public_attributes,
};
use ecomminux_kernel::api::Read;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::money::UnitPrice;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::types::Json;

use crate::index::Products;
use crate::wanted::VERSION;

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OpenProduct {
    id: i64,
    /// Without it, the channel `default`.
    channel: Option<ChannelCode>,
    /// Without it, the main one.
    language: Option<String>,
}

/// A product with everything that a shopper can choose. The cart says what is available.
#[derive(Serialize, JsonSchema)]
pub(crate) struct ShownProduct {
    id: i64,
    name: String,
    image: Option<MainImage>,
    /// Only public ones.
    attributes: AttributeValues,
    variants: Vec<ShownVariant>,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ShownVariant {
    /// For the cart.
    id: i64,
    sku: String,
    /// Such as `{"Size": "L"}`.
    options: BTreeMap<String, String>,
    /// Only public ones.
    attributes: AttributeValues,
    /// For one piece. `None` if nobody can buy it.
    price: Option<UnitPrice>,
}

type VariantRow = (
    i64,
    String,
    Json<BTreeMap<String, String>>,
    Json<AttributeValues>,
    Option<i64>,
);

pub(crate) async fn open_product(read: Read<OpenProduct>) -> Result<ShownProduct, CommandError> {
    let (database, input) = (&read.database, read.input);
    let code = input.channel.unwrap_or_default();
    let channel = open_channel(database, &code, input.language.as_deref()).await?;
    // Not from the index, because a private one must be gone at once.
    let known = public_attributes(database.read()).await?;
    let public: Vec<_> = known.into_keys().collect();
    let slot = database.index_slot_since::<Products>(VERSION).await?;
    // One moment for both statements.
    let mut db = database.read().begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *db)
        .await?;
    let sql = "SELECT name, (SELECT coalesce(jsonb_object_agg(key, value), '{}')
             FROM jsonb_each(attributes) WHERE key = ANY ($5))
         FROM search.product
         WHERE slot = $1 AND product_id = $2 AND channel_id = $3 AND language = $4";
    let found: Option<(String, Json<AttributeValues>)> = sqlx::query_as(sql)
        .bind(slot.number())
        .bind(input.id)
        .bind(channel.id)
        .bind(channel.language.clone().unwrap_or_default())
        .bind(&public)
        .fetch_optional(&mut *db)
        .await?;
    let (name, Json(attributes)) = found.ok_or(CommandError::NotFound("product"))?;
    let sql = "SELECT v.id, v.sku, v.options, (SELECT coalesce(jsonb_object_agg(key, value), '{}')
             FROM jsonb_each(v.attributes) WHERE key = ANY ($4)), r.micros
         FROM search.variant v LEFT JOIN search.variant_price r
             ON r.slot = $1 AND r.product_id = v.product_id AND r.variant_id = v.id
             AND r.market_id = $3 AND r.starts_at <= now() AND r.ends_at > now()
         WHERE v.slot = $1 AND v.product_id = $2 ORDER BY v.id";
    let rows: Vec<VariantRow> = sqlx::query_as(sql)
        .bind(slot.number())
        .bind(input.id)
        .bind(channel.market)
        .bind(&public)
        .fetch_all(&mut *db)
        .await?;
    db.commit().await?;
    let mut images = main_images(database, &[input.id], &channel).await?;
    let variant = |(id, sku, options, attributes, micros): VariantRow| ShownVariant {
        id,
        sku,
        options: options.0,
        attributes: attributes.0,
        price: micros.map(|micros| UnitPrice::from_micros(micros, channel.currency)),
    };
    Ok(ShownProduct {
        id: input.id,
        name,
        image: images.remove(&input.id),
        attributes,
        variants: rows.into_iter().map(variant).collect(),
    })
}
