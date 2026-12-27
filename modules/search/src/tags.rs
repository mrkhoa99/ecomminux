//! What a page for shoppers depends on, and which pages are not right any more after a write of the index. A page
//! depends only on what it uses, so that an edit clears no others.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::index::{Index, Slot};
use sqlx::PgConnection;

use crate::index::Products;

/// Every page depends on it. The platform clears it when a rebuild is complete.
pub(crate) const INDEX: &str = Products::NAME;

/// Something that the products of a channel or category have in common.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// Which products are there.
    Products,
    /// The order of staff.
    Places,
    /// Names and SKUs.
    Names,
    /// Everything that can be a filter.
    Filters,
    /// What products and their variants cost, now and later.
    Prices,
}

/// Without a category, it is about the whole channel. For prices, `channel` is a market instead, because all its
/// channels have the same.
pub(crate) fn part(part: Part, channel: i64, category: Option<i64>) -> String {
    let part = match part {
        Part::Products => "products",
        Part::Places => "places",
        Part::Names => "names",
        Part::Filters => "filters",
        Part::Prices => "prices",
    };
    match category {
        Some(category) => format!("search.{part}:{channel}:{category}"),
        None => format!("search.{part}:{channel}"),
    }
}

/// A page shows the name and price of this product.
pub(crate) fn product(id: i64) -> String {
    format!("search.product:{id}")
}

/// Short marks of what the index has about a product. Equal marks mean that shoppers see no difference.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Short {
    channels: BTreeMap<i64, Marks>,
    of_variants: Marks,
    /// With the place in each.
    categories: BTreeMap<i64, Option<i64>>,
    /// By the market.
    prices: BTreeMap<i64, Prices>,
}

/// From now on.
#[derive(Debug, Default, PartialEq, Eq)]
struct Prices {
    of_product: String,
    of_variants: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Marks {
    /// In all languages. For variants, the SKUs.
    names: String,
    filters: String,
}

pub(crate) async fn read_short(
    db: &mut PgConnection,
    slot: Slot,
    ids: &[i64],
) -> Result<HashMap<i64, Short>, CommandError> {
    let mut found: HashMap<i64, Short> = HashMap::new();
    let sql = "SELECT product_id, channel_id,
             md5(json_agg(json_build_array(language, name) ORDER BY language)::text),
             md5(json_agg(json_build_array(language, attributes, filters) ORDER BY language)::text)
         FROM search.product WHERE slot = $1 AND product_id = ANY ($2)
         GROUP BY product_id, channel_id";
    let rows: Vec<(i64, i64, String, String)> = sqlx::query_as(sql)
        .bind(slot.number())
        .bind(ids)
        .fetch_all(&mut *db)
        .await?;
    for (id, channel, names, filters) in rows {
        let marks = Marks { names, filters };
        found.entry(id).or_default().channels.insert(channel, marks);
    }
    let sql = "SELECT product_id, md5(json_agg(sku ORDER BY id)::text),
             md5(json_agg(json_build_array(options, attributes, filters) ORDER BY id)::text)
         FROM search.variant WHERE slot = $1 AND product_id = ANY ($2) GROUP BY product_id";
    let rows: Vec<(i64, String, String)> = sqlx::query_as(sql)
        .bind(slot.number())
        .bind(ids)
        .fetch_all(&mut *db)
        .await?;
    for (id, names, filters) in rows {
        found.entry(id).or_default().of_variants = Marks { names, filters };
    }
    // A period that is over is no difference, and the one of this moment can have begun at any time.
    let sql = "SELECT product_id, market_id,
             md5(json_agg(json_build_array(ends_at, micros, highest > micros) ORDER BY ends_at)::text), ''
         FROM search.price WHERE slot = $1 AND product_id = ANY ($2) AND ends_at > now()
         GROUP BY product_id, market_id
         UNION ALL
         SELECT product_id, market_id, '',
             md5(json_agg(json_build_array(variant_id, ends_at, micros)
                 ORDER BY variant_id, ends_at)::text)
         FROM search.variant_price WHERE slot = $1 AND product_id = ANY ($2) AND ends_at > now()
         GROUP BY product_id, market_id";
    let rows: Vec<(i64, i64, String, String)> = sqlx::query_as(sql)
        .bind(slot.number())
        .bind(ids)
        .fetch_all(&mut *db)
        .await?;
    for (id, market, of_product, of_variants) in rows {
        let prices = &mut found.entry(id).or_default().prices;
        let prices = prices.entry(market).or_default();
        // One of the two is empty.
        prices.of_product += &of_product;
        prices.of_variants += &of_variants;
    }
    let sql = "SELECT product_id, category_id, place FROM search.product_category
         WHERE slot = $1 AND product_id = ANY ($2)";
    let rows: Vec<(i64, i64, Option<i64>)> = sqlx::query_as(sql)
        .bind(slot.number())
        .bind(ids)
        .fetch_all(db)
        .await?;
    for (id, category, place) in rows {
        let categories = &mut found.entry(id).or_default().categories;
        categories.insert(category, place);
    }
    Ok(found)
}

/// The tags of everything that is different.
pub(crate) fn changed(
    ids: &[i64],
    before: &HashMap<i64, Short>,
    after: &HashMap<i64, Short>,
) -> BTreeSet<String> {
    let nothing = Short::default();
    let mut tags = BTreeSet::new();
    for id in ids {
        let old = before.get(id).unwrap_or(&nothing);
        let new = after.get(id).unwrap_or(&nothing);
        if old != new {
            compare(*id, old, new, &mut tags);
        }
    }
    tags
}

fn compare(id: i64, old: &Short, new: &Short, tags: &mut BTreeSet<String>) {
    for (market, old_prices) in &old.prices {
        // If it came or went, that is in the tags of the channels.
        let Some(new_prices) = new.prices.get(market).filter(|new| *new != old_prices) else {
            continue;
        };
        if old_prices.of_product != new_prices.of_product {
            tags.insert(product(id));
        }
        tags.insert(part(Part::Prices, *market, None));
        for category in old.categories.keys().chain(new.categories.keys()) {
            tags.insert(part(Part::Prices, *market, Some(*category)));
        }
    }
    let channels: BTreeSet<_> = old.channels.keys().chain(new.channels.keys()).collect();
    for &channel in channels {
        let (old_marks, new_marks) = match (old.channels.get(&channel), new.channels.get(&channel))
        {
            (Some(old), Some(new)) => (old, new),
            // It came or went. Every page of its categories depends on that.
            (was_there, _) => {
                let own = if was_there.is_some() { old } else { new };
                tags.insert(part(Part::Products, channel, None));
                for category in own.categories.keys() {
                    tags.insert(part(Part::Products, channel, Some(*category)));
                }
                continue;
            }
        };
        let mut in_all = Vec::new();
        let has_new_name = old_marks.names != new_marks.names;
        if has_new_name {
            tags.insert(product(id));
        }
        if has_new_name || old.of_variants.names != new.of_variants.names {
            in_all.push(Part::Names);
        }
        if old_marks.filters != new_marks.filters
            || old.of_variants.filters != new.of_variants.filters
        {
            in_all.push(Part::Filters);
        }
        for own in &in_all {
            tags.insert(part(*own, channel, None));
        }
        let categories: BTreeSet<_> = old.categories.keys().chain(new.categories.keys()).collect();
        for category in categories {
            match (old.categories.get(category), new.categories.get(category)) {
                (Some(old), Some(new)) => {
                    let places = (old != new).then_some(Part::Places);
                    for own in in_all.iter().copied().chain(places) {
                        tags.insert(part(own, channel, Some(*category)));
                    }
                }
                _ => {
                    tags.insert(part(Part::Products, channel, Some(*category)));
                }
            }
        }
    }
}
