//! Writes the product index.

use std::collections::{BTreeSet, HashMap};

use catalog::api::{
    AttributeValues, PublicAttribute, delivery_kinds, next_active_products, public_attributes,
    shop_changes, shop_products, variants,
};
use ecomminux_kernel::access::Access;
use ecomminux_kernel::change::Change;
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::index::{Index, Slot};
use pricing::api::{price_changes, price_offers};
use serde_json::{Value, json};

use crate::INDEX;
use crate::filter::{has_short_texts, of_attribute, of_option};
use crate::{price, tags};

pub(crate) struct Products;

impl Index for Products {
    const NAME: &'static str = "search.products";
    const VERSION: i32 = 3;
    const KINDS: &'static [&'static str] = &[
        "catalog.product",
        "catalog.category",
        "catalog.attribute",
        "catalog.market",
        "catalog.channel",
        "catalog.language",
        "pricing.variant",
        "pricing.price_list",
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
        let priced = price_changes(database.read(), changes).await?;
        if !priced.is_empty() {
            let kinds = delivery_kinds(database.hooks())?;
            let known = variants(database.read(), &kinds, &priced).await?;
            let known: HashMap<_, _> = known.iter().map(|own| (own.id, own.product_id)).collect();
            // In the order of the changes.
            let products = priced.iter().filter_map(|variant| known.get(variant));
            found.products.extend(products);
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
                "search.price_0",
                "search.variant_price_0",
            ],
            _ => &[
                "search.product_1",
                "search.variant_1",
                "search.product_category_1",
                "search.price_1",
                "search.variant_price_1",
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
        let public = public_attributes(&mut *tx.db()).await?;
        let ids = products.iter().flat_map(|product| &product.variants);
        let ids: Vec<_> = ids.map(|variant| variant.id).collect();
        let offers = price_offers(&mut *tx.db(), &ids).await?;
        let periods = offers.periods(tx.hooks())?;
        let (mut looks, mut variants, mut categories) = (Vec::new(), Vec::new(), Vec::new());
        let (mut prices, mut variant_prices) = (Vec::new(), Vec::new());
        // Most looks of a product have the same name. Its words are found only once.
        let mut names = Vec::new();
        for product in &products {
            let skus: Vec<_> = product
                .variants
                .iter()
                .map(|variant| variant.sku.as_str())
                .collect();
            let skus = skus.join(" ");
            let own: BTreeSet<_> = product.looks.iter().map(|look| &look.name).collect();
            names.extend(
                own.into_iter()
                    .map(|name| json!({"product_id": product.id, "name": name, "skus": skus})),
            );
            looks.extend(product.looks.iter().map(|look| {
                json!({
                    "product_id": product.id, "channel_id": look.channel,
                    "language": look.language.as_deref().unwrap_or_default(),
                    "name": look.name, "attributes": look.attributes,
                    "filters": short_texts(&look.attributes, &public),
                })
            }));
            variants.extend(product.variants.iter().map(|variant| {
                let mut filters = short_texts(&variant.attributes, &public);
                let options = variant.options.iter();
                filters.extend(options.map(|(name, value)| of_option(name, value)));
                json!({
                    "product_id": product.id, "id": variant.id, "sku": variant.sku,
                    "options": variant.options, "attributes": variant.attributes,
                    "filters": filters,
                })
            }));
            let (of_product, of_variants) = price::rows(product, &periods);
            prices.extend(of_product);
            variant_prices.extend(of_variants);
            categories.extend(product.categories.iter().map(|category| {
                json!({
                    "product_id": product.id, "category_id": category.id, "place": category.place,
                })
            }));
        }
        // While the place is being filled, nobody sees a difference.
        let is_read = self.slot.is_read();
        let before = match is_read {
            true => tags::read_short(tx.db(), self.slot, &self.ids).await?,
            false => HashMap::new(),
        };
        for sql in [
            "DELETE FROM search.product WHERE slot = $1 AND product_id = ANY ($2)",
            "DELETE FROM search.variant WHERE slot = $1 AND product_id = ANY ($2)",
            "DELETE FROM search.product_category WHERE slot = $1 AND product_id = ANY ($2)",
            "DELETE FROM search.price WHERE slot = $1 AND product_id = ANY ($2)",
            "DELETE FROM search.variant_price WHERE slot = $1 AND product_id = ANY ($2)",
        ] {
            let delete = sqlx::query(sql).bind(self.slot.number()).bind(&self.ids);
            delete.execute(tx.db()).await?;
        }
        for (sql, rows) in [
            (
                "INSERT INTO search.product
                     (slot, product_id, channel_id, language, name, attributes, words, sort_name,
                      filters)
                 SELECT $1, product_id, channel_id, language, name, attributes, words, sort_name,
                     filters
                 FROM jsonb_to_recordset($2::text::jsonb -> 'looks') AS n (product_id bigint,
                     channel_id bigint, language text, name text, attributes jsonb, filters text[])
                 JOIN (
                     SELECT product_id, name, left(search.plain(name), 100) AS sort_name,
                         array_to_tsvector(search.words_of(name || ' ' || skus)) AS words
                     FROM jsonb_to_recordset($2::text::jsonb -> 'names')
                         AS n (product_id bigint, name text, skus text)
                     -- Not once more for each look.
                     OFFSET 0
                 ) AS names USING (product_id, name)",
                json!({"looks": looks, "names": names}),
            ),
            (
                "INSERT INTO search.variant
                     (slot, product_id, id, sku, options, attributes, filters)
                 SELECT $1, product_id, id, sku, options, attributes, filters
                 FROM jsonb_to_recordset($2::text::jsonb) AS n (product_id bigint, id bigint,
                     sku text, options jsonb, attributes jsonb, filters text[])",
                Value::Array(variants),
            ),
            (
                "INSERT INTO search.product_category (slot, product_id, category_id, place)
                 SELECT $1, product_id, category_id, place
                 FROM jsonb_to_recordset($2::text::jsonb) AS n (product_id bigint,
                     category_id bigint, place bigint)",
                Value::Array(categories),
            ),
            (
                "INSERT INTO search.price
                     (slot, product_id, market_id, starts_at, ends_at, micros, highest)
                 SELECT $1, product_id, market_id, starts_at, ends_at, micros, highest
                 FROM jsonb_to_recordset($2::text::jsonb) AS n (product_id bigint,
                     market_id bigint, starts_at timestamptz, ends_at timestamptz, micros bigint,
                     highest bigint)",
                Value::Array(prices),
            ),
            (
                "INSERT INTO search.variant_price
                     (slot, product_id, variant_id, market_id, starts_at, ends_at, micros)
                 SELECT $1, product_id, variant_id, market_id, starts_at, ends_at, micros
                 FROM jsonb_to_recordset($2::text::jsonb) AS n (product_id bigint,
                     variant_id bigint, market_id bigint, starts_at timestamptz,
                     ends_at timestamptz, micros bigint)",
                Value::Array(variant_prices),
            ),
        ] {
            let insert = sqlx::query(sql).bind(self.slot.number());
            insert.bind(rows.to_string()).execute(tx.db()).await?;
        }
        if is_read {
            let after = tags::read_short(tx.db(), self.slot, &self.ids).await?;
            for tag in tags::changed(&self.ids, &before, &after) {
                tx.clear(tag);
            }
        }
        // A copy of data that is already in the log.
        tx.nothing_to_record();
        Ok(())
    }
}

/// To find a product or variant by its choices.
fn short_texts(values: &AttributeValues, public: &HashMap<String, PublicAttribute>) -> Vec<String> {
    let has_them = |code: &str| {
        public
            .get(code)
            .is_some_and(|own| has_short_texts(own.kind))
    };
    let values = values.iter().filter(|(code, _)| has_them(code));
    values
        .flat_map(|(code, value)| of_attribute(code, value))
        .collect()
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
            0 => {
                "TRUNCATE search.product_0, search.variant_0, search.product_category_0,
                     search.price_0, search.variant_price_0"
            }
            _ => {
                "TRUNCATE search.product_1, search.variant_1, search.product_category_1,
                     search.price_1, search.variant_price_1"
            }
        };
        sqlx::query(sql).execute(tx.db()).await?;
        tx.nothing_to_record();
        Ok(())
    }
}
