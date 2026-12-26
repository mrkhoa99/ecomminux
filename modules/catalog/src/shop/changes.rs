//! Which products look different in shops after a change.

use ecomminux_kernel::change::Change;
use ecomminux_kernel::command::CommandError;
use sqlx::postgres::PgPool;

/// What to look at again after some changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ShopChanges {
    /// The changed ones first. It can have a product more than once, also one that does not exist or is
    /// not active any more.
    pub products: Vec<i64>,
    /// Their products are not known here any more, so look for them in your copy.
    pub deleted_categories: Vec<i64>,
}

/// Without changes that no shopper can see, such as another name for a category, or that are only about
/// images.
///
/// It names products of the moment. A product that was taken out of a category since then has an entry
/// of its own.
pub async fn shop_changes(db: &PgPool, changes: &[Change]) -> Result<ShopChanges, CommandError> {
    let mut found = ShopChanges::default();
    let (mut categories, mut attributes, mut is_everything) = (Vec::new(), Vec::new(), false);
    for change in changes {
        let id = change.record_id;
        match (change.kind.as_str(), change.action.as_str()) {
            ("catalog.product", "images_changed" | "image_copies_made") => {}
            ("catalog.product", _) => found.products.push(id),
            ("catalog.category", "deleted") => found.deleted_categories.push(id),
            ("catalog.category", "visibility_changed" | "parent_changed" | "places_changed") => {
                categories.push(id)
            }
            ("catalog.attribute", "visibility_changed" | "archived" | "restored") => {
                attributes.push(id);
            }
            ("catalog.market", "offers_all_changed")
            | ("catalog.channel", "created")
            | ("catalog.language", "created" | "removed") => is_everything = true,
            _ => {}
        }
    }
    if is_everything {
        let sql = "SELECT id FROM catalog.product WHERE state = 'active'";
        found
            .products
            .extend(sqlx::query_scalar::<_, i64>(sql).fetch_all(db).await?);
        return Ok(found);
    }
    if !categories.is_empty() {
        let inside: Vec<i64> = sqlx::query_scalar(
            "WITH RECURSIVE branch AS (
                 SELECT id FROM catalog.category WHERE id = ANY ($1)
                 UNION SELECT c.id FROM catalog.category c JOIN branch b ON c.parent_id = b.id)
             SELECT DISTINCT product_id FROM catalog.category_product
             WHERE category_id IN (SELECT id FROM branch)",
        )
        .bind(categories)
        .fetch_all(db)
        .await?;
        found.products.extend(inside);
    }
    if !attributes.is_empty() {
        let with_value: Vec<i64> = sqlx::query_scalar(
            "WITH code AS (
                 SELECT array_agg(code) AS all FROM catalog.attribute WHERE id = ANY ($1))
             SELECT p.id FROM catalog.product p, code WHERE p.attributes ?| code.all
             UNION SELECT v.product_id FROM catalog.variant v, code WHERE v.attributes ?| code.all
             UNION SELECT s.product_id FROM catalog.special_value s, code
                 WHERE s.attributes ?| code.all",
        )
        .bind(attributes)
        .fetch_all(db)
        .await?;
        found.products.extend(with_value);
    }
    Ok(found)
}
