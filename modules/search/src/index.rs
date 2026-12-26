//! Writes the product index.

use catalog::api::{delivery_kinds, next_active_products, shop_changes, shop_products};
use ecomminux_kernel::access::Access;
use ecomminux_kernel::change::Change;
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::index::{Index, Slot};
use serde_json::{Value, json};

use crate::INDEX;

pub(crate) struct Products;

impl Index for Products {
    const NAME: &'static str = "search.products";
    const VERSION: i32 = 1;
    const KINDS: &'static [&'static str] = &[
        "catalog.product",
        "catalog.category",
        "catalog.attribute",
        "catalog.market",
        "catalog.channel",
        "catalog.language",
    ];
    type Write = WriteProducts;
    type Empty = EmptyIndex;

    async fn affected(database: &Database, changes: &[Change]) -> Result<Vec<i64>, CommandError> {
        let mut found = shop_changes(database.read(), changes).await?;
        if !found.deleted_categories.is_empty() {
            // In both slots, because only the new one may have it during a rebuild.
            let sql = "SELECT product_id FROM search.product_category WHERE category_id = ANY ($1)";
            let ids = sqlx::query_scalar(sql).bind(found.deleted_categories);
            let ids: Vec<i64> = ids.fetch_all(database.read()).await?;
            found.products.extend(ids);
        }
        Ok(found.products)
    }

    async fn records(
        database: &Database,
        after: i64,
        limit: i64,
    ) -> Result<Vec<i64>, CommandError> {
        next_active_products(database.read(), after, limit).await
    }

    fn write(slot: Slot, records: &[i64]) -> WriteProducts {
        WriteProducts {
            slot,
            ids: records.to_vec(),
        }
    }

    fn empty(slot: Slot) -> EmptyIndex {
        EmptyIndex { slot }
    }

    fn tables(slot: Slot) -> &'static [&'static str] {
        match slot.number() {
            0 => &[
                "search.product_0",
                "search.variant_0",
                "search.product_category_0",
            ],
            _ => &[
                "search.product_1",
                "search.variant_1",
                "search.product_category_1",
            ],
        }
    }
}

pub(crate) struct WriteProducts {
    slot: Slot,
    ids: Vec<i64>,
}

impl Command for WriteProducts {
    const NAME: &'static str = "search.write_products";
    const ACCESS: Access = Access::Needs(&INDEX);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let kinds = delivery_kinds(tx.hooks())?;
        let products = shop_products(tx.db(), &kinds, &self.ids).await?;
        let (mut looks, mut variants, mut categories) = (Vec::new(), Vec::new(), Vec::new());
        for product in &products {
            looks.extend(product.looks.iter().map(|look| {
                json!({
                    "product_id": product.id, "channel_id": look.channel,
                    "language": look.language.as_deref().unwrap_or_default(),
                    "name": look.name, "attributes": look.attributes,
                })
            }));
            variants.extend(product.variants.iter().map(|variant| {
                json!({
                    "product_id": product.id, "id": variant.id, "sku": variant.sku,
                    "options": variant.options, "attributes": variant.attributes,
                })
            }));
            categories.extend(product.categories.iter().map(|category| {
                json!({
                    "product_id": product.id, "category_id": category.id, "place": category.place,
                })
            }));
        }
        for sql in [
            "DELETE FROM search.product WHERE slot = $1 AND product_id = ANY ($2)",
            "DELETE FROM search.variant WHERE slot = $1 AND product_id = ANY ($2)",
            "DELETE FROM search.product_category WHERE slot = $1 AND product_id = ANY ($2)",
        ] {
            let delete = sqlx::query(sql).bind(self.slot.number()).bind(&self.ids);
            delete.execute(tx.db()).await?;
        }
        for (sql, rows) in [
            (
                "INSERT INTO search.product
                     (slot, product_id, channel_id, language, name, attributes)
                 SELECT $1, product_id, channel_id, language, name, attributes
                 FROM jsonb_to_recordset($2::text::jsonb) AS n (product_id bigint, channel_id bigint,
                     language text, name text, attributes jsonb)",
                looks,
            ),
            (
                "INSERT INTO search.variant (slot, product_id, id, sku, options, attributes)
                 SELECT $1, product_id, id, sku, options, attributes
                 FROM jsonb_to_recordset($2::text::jsonb) AS n (product_id bigint, id bigint,
                     sku text, options jsonb, attributes jsonb)",
                variants,
            ),
            (
                "INSERT INTO search.product_category (slot, product_id, category_id, place)
                 SELECT $1, product_id, category_id, place
                 FROM jsonb_to_recordset($2::text::jsonb) AS n (product_id bigint,
                     category_id bigint, place bigint)",
                categories,
            ),
        ] {
            let insert = sqlx::query(sql).bind(self.slot.number());
            insert
                .bind(Value::Array(rows).to_string())
                .execute(tx.db())
                .await?;
        }
        // A copy of data that is already in the log.
        tx.nothing_to_record();
        Ok(())
    }
}

pub(crate) struct EmptyIndex {
    slot: Slot,
}

impl Command for EmptyIndex {
    const NAME: &'static str = "search.empty_index";
    const ACCESS: Access = Access::Needs(&INDEX);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let sql = match self.slot.number() {
            0 => "TRUNCATE search.product_0, search.variant_0, search.product_category_0",
            _ => "TRUNCATE search.product_1, search.variant_1, search.product_category_1",
        };
        sqlx::query(sql).execute(tx.db()).await?;
        tx.nothing_to_record();
        Ok(())
    }
}
