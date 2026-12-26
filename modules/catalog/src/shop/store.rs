use ecomminux_kernel::command::CommandError;
use sqlx::postgres::{PgConnection, PgExecutor};

use super::{Found, Shared, ShopProduct};
use crate::delivery::DeliveryKinds;
use crate::{category, language};

/// Those of the products that shoppers can find, in the order of the IDs. If something changes
/// meanwhile, the change log has it afterwards.
pub async fn shop_products(
    db: &mut PgConnection,
    kinds: &DeliveryKinds,
    ids: &[i64],
) -> Result<Vec<ShopProduct>, CommandError> {
    let tree = category::store::load(&mut *db).await?;
    let list = tree.in_order();
    let shown = list.iter().filter(|category| category.shown);
    let shown = shown.map(|category| category.node.id).collect();
    let languages = language::store::all(&mut *db).await?;
    let sql = "SELECT code FROM catalog.attribute WHERE public AND NOT archived";
    let public: Vec<String> = sqlx::query_scalar(sql).fetch_all(&mut *db).await?;
    let shared = Shared {
        kinds,
        languages,
        tree,
        shown,
        public: public.into_iter().collect(),
    };
    // One statement, so that everything of a product belongs together.
    let found: Vec<String> = sqlx::query_scalar(
        "SELECT json_build_object('id', p.id, 'name', p.name, 'attributes', p.attributes,
             'special', (
                 SELECT coalesce(json_agg(json_build_object(
                     'product', s.product_id, 'market', s.market_id, 'channel', s.channel_id,
                     'language', (SELECT code FROM catalog.language WHERE id = s.language_id),
                     'name', s.name, 'attributes', s.attributes)), '[]')
                 FROM catalog.special_value s WHERE s.product_id = p.id),
             'options', (
                 SELECT coalesce(json_agg(json_build_object('id', o.id, 'name', o.name, 'values', (
                     SELECT coalesce(json_agg(json_build_object('id', v.id, 'value', v.value)), '[]')
                     FROM catalog.option_value v WHERE v.option_id = o.id))), '[]')
                 FROM catalog.product_option o WHERE o.product_id = p.id),
             'variants', (
                 SELECT coalesce(json_agg(json_build_object(
                     'id', v.id, 'sku', v.sku, 'barcode', NULL, 'delivery', v.delivery,
                     'archived', v.archived, 'value_ids', v.value_ids,
                     'attributes', v.attributes) ORDER BY v.id), '[]')
                 FROM catalog.variant v WHERE v.product_id = p.id AND NOT v.archived),
             'categories', (
                 SELECT coalesce(json_agg(json_build_array(c.category_id, c.place)), '[]')
                 FROM catalog.category_product c WHERE c.product_id = p.id),
             'channels', (
                 SELECT coalesce(json_agg(json_build_array(c.id, c.market_id) ORDER BY c.id), '[]')
                 FROM catalog.channel c JOIN catalog.market m ON m.id = c.market_id
                 LEFT JOIN catalog.channel_product cp
                     ON cp.product_id = p.id AND cp.channel_id = c.id
                 LEFT JOIN catalog.market_product mp
                     ON mp.product_id = p.id AND mp.market_id = m.id
                 WHERE coalesce(cp.offered, mp.offered, m.offers_all))
         )::text
         FROM catalog.product p WHERE p.id = ANY ($1) AND p.state = 'active' ORDER BY p.id",
    )
    .bind(ids)
    .fetch_all(db)
    .await?;
    let mut products = Vec::with_capacity(found.len());
    for json in found {
        let found: Found = serde_json::from_str(&json)
            .map_err(|_| CommandError::internal("cannot read a product for the shops"))?;
        products.extend(shared.product(found));
    }
    Ok(products)
}

/// The next active products after this ID, in the order of the IDs. Shoppers may not find all of them.
pub async fn next_active_products(
    db: impl PgExecutor<'_>,
    after: i64,
    limit: i64,
) -> Result<Vec<i64>, CommandError> {
    let sql =
        "SELECT id FROM catalog.product WHERE state = 'active' AND id > $1 ORDER BY id LIMIT $2";
    let ids = sqlx::query_scalar(sql).bind(after).bind(limit);
    Ok(ids.fetch_all(db).await?)
}
