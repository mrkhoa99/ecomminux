//! What other modules can ask about variants.

use ecomminux_kernel::command::CommandError;
use sqlx::postgres::PgExecutor;

use crate::delivery::{DeliveryKind, DeliveryKinds};
use crate::product::key;

/// What another module needs to know about a variant.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct VariantInfo {
    pub id: i64,
    pub product_id: i64,
    pub sku: String,
    /// The product is active, the variant is not archived, and its delivery kind is known.
    pub for_sale: bool,
    /// `None` if no module in the project offers its delivery kind.
    pub delivery: Option<DeliveryKind>,
}

/// The variants with these IDs, in the order of the IDs. One that does not exist is left out.
///
/// The answer is true at this moment. It does not stop staff from archiving a product afterwards.
pub async fn variants(
    db: impl PgExecutor<'_>,
    kinds: &DeliveryKinds,
    ids: &[i64],
) -> Result<Vec<VariantInfo>, CommandError> {
    let sql = "SELECT v.id, v.product_id, v.sku, v.delivery, p.state = 'active' AND NOT v.archived
         FROM catalog.variant v JOIN catalog.product p ON p.id = v.product_id
         WHERE v.id = ANY($1) ORDER BY v.id";
    let rows = sqlx::query_as(sql).bind(ids).fetch_all(db).await?;
    Ok(infos(rows, kinds))
}

/// All variants of a product, also archived ones, in the order of their IDs. A product has at least one,
/// so an empty list means that it does not exist.
pub async fn variants_of_product(
    db: impl PgExecutor<'_>,
    kinds: &DeliveryKinds,
    product: i64,
) -> Result<Vec<VariantInfo>, CommandError> {
    let sql = "SELECT v.id, v.product_id, v.sku, v.delivery, p.state = 'active' AND NOT v.archived
         FROM catalog.variant v JOIN catalog.product p ON p.id = v.product_id
         WHERE p.id = $1 ORDER BY v.id";
    let rows = sqlx::query_as(sql).bind(product).fetch_all(db).await?;
    Ok(infos(rows, kinds))
}

/// The ID of the variant with each SKU, in the order of the SKUs. Large and small letters are the same.
pub async fn variants_by_sku(
    db: impl PgExecutor<'_>,
    skus: &[&str],
) -> Result<Vec<Option<i64>>, CommandError> {
    let keys: Vec<_> = skus.iter().map(|sku| key(sku)).collect();
    let sql = "SELECT v.id FROM unnest($1::text[]) WITH ORDINALITY AS n (key, place)
         LEFT JOIN catalog.variant v ON v.sku_key = n.key ORDER BY n.place";
    Ok(sqlx::query_scalar(sql).bind(keys).fetch_all(db).await?)
}

/// The next variants after this ID that could be sold in a market, in the order of the IDs. They are for sale,
/// and a channel of the market offers them, open or not. If the market has no channel yet, its own setting counts.
pub async fn variants_of_market(
    db: impl PgExecutor<'_>,
    kinds: &DeliveryKinds,
    market: i64,
    after: i64,
    limit: i64,
) -> Result<Vec<VariantInfo>, CommandError> {
    let names: Vec<_> = kinds.iter().map(DeliveryKind::name).collect();
    let sql = "SELECT v.id, v.product_id, v.sku, v.delivery, true
         FROM catalog.market m JOIN catalog.variant v ON NOT v.archived AND v.delivery = ANY($4)
         JOIN catalog.product p ON p.id = v.product_id AND p.state = 'active'
         LEFT JOIN catalog.market_product mp ON mp.product_id = p.id AND mp.market_id = m.id
         WHERE m.id = $1 AND v.id > $2 AND CASE
             WHEN EXISTS (SELECT FROM catalog.channel WHERE market_id = m.id) THEN EXISTS (
                 SELECT FROM catalog.channel c LEFT JOIN catalog.channel_product cp
                     ON cp.product_id = p.id AND cp.channel_id = c.id
                 WHERE c.market_id = m.id AND coalesce(cp.offered, mp.offered, m.offers_all))
             ELSE coalesce(mp.offered, m.offers_all) END
         ORDER BY v.id LIMIT $3";
    let rows = sqlx::query_as(sql).bind(market).bind(after).bind(limit);
    let rows = rows.bind(names).fetch_all(db).await?;
    Ok(infos(rows, kinds))
}

/// Those of these variants that a buyer can get in a channel, open or not, in the order of the IDs. They are for sale, and the
/// channel offers them.
pub async fn variants_of_channel(
    db: impl PgExecutor<'_>,
    kinds: &DeliveryKinds,
    channel: i64,
    ids: &[i64],
) -> Result<Vec<VariantInfo>, CommandError> {
    let sql = "SELECT v.id, v.product_id, v.sku, v.delivery, true
         FROM catalog.channel c JOIN catalog.market m ON m.id = c.market_id
         JOIN catalog.variant v ON v.id = ANY($2) AND NOT v.archived
         JOIN catalog.product p ON p.id = v.product_id AND p.state = 'active'
         LEFT JOIN catalog.market_product mp ON mp.product_id = p.id AND mp.market_id = m.id
         LEFT JOIN catalog.channel_product cp ON cp.product_id = p.id AND cp.channel_id = c.id
         WHERE c.id = $1 AND coalesce(cp.offered, mp.offered, m.offers_all) ORDER BY v.id";
    let rows = sqlx::query_as(sql).bind(channel).bind(ids);
    let mut found = infos(rows.fetch_all(db).await?, kinds);
    // Nobody can deliver the others.
    found.retain(|variant| variant.for_sale);
    Ok(found)
}

type Row = (i64, i64, String, String, bool);

fn infos(rows: Vec<Row>, kinds: &DeliveryKinds) -> Vec<VariantInfo> {
    let info = |(id, product_id, sku, delivery, on_sale): Row| {
        let delivery = kinds.find(&delivery).copied();
        VariantInfo {
            id,
            product_id,
            sku,
            for_sale: on_sale && delivery.is_some(),
            delivery,
        }
    };
    rows.into_iter().map(info).collect()
}
