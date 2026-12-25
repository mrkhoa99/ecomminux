//! Measures the time goals of the specs with 100,000 products. Run it with
//! `cargo test --release -p catalog --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::Instant;

use serde_json::json;
use sqlx::postgres::PgPool;
use support::{shop, text};

#[sqlx::test]
#[ignore = "a measurement"]
async fn a_large_catalog_is_fast(db: PgPool) {
    let shop = shop(&db).await;
    // The old half is archived, as in a shop with many seasons.
    sqlx::raw_sql(
        "INSERT INTO catalog.product (name, description, state)
         SELECT 'Product ' || n, repeat('text ', 50), CASE WHEN n <= 50000 THEN 'archived'
             WHEN n % 3 = 0 THEN 'draft' ELSE 'active' END FROM generate_series(1, 100000) n;
         INSERT INTO catalog.variant
             (id, product_id, sku, sku_key, delivery, archived, value_ids)
         SELECT nextval('catalog.part_id'), p, 'SKU-' || p || '-' || v, 'sku-' || p || '-' || v,
             'shipped', false, ARRAY[v] FROM generate_series(1, 100000) p, generate_series(1, 3) v;
         ANALYZE;",
    )
    .execute(&db)
    .await
    .unwrap();
    let values: Vec<_> = (0..200).map(|n| n.to_string()).collect();
    let options: Vec<_> = (0..5)
        .map(|n| json!({"name": format!("O{n}"), "values": values}))
        .collect();
    let variant = |n: usize| {
        let (a, b) = ((n % 200).to_string(), (n / 200).to_string());
        json!({"sku": format!("L-{n}"), "values": {"O0": a, "O1": b, "O2": "1", "O3": "2", "O4": "3"}})
    };
    let variants: Vec<_> = (0..1000).map(variant).collect();
    let large = json!({"name": "Large", "options": options, "variants": variants});
    let begin = Instant::now();
    let id = shop.create(large).await.unwrap().id;
    println!("create 1,000 variants: {:?}", begin.elapsed());
    let begin = Instant::now();
    shop.read(id).await;
    println!("read them: {:?}", begin.elapsed());
    let begin = Instant::now();
    shop.edit(id, json!({"name": "Larger"})).await.unwrap();
    println!("change only the name: {:?}", begin.elapsed());

    for start in [
        "state=active",
        "state=archived",
        "state=draft",
        "",
        "sku=sku-77777-2",
    ] {
        let mut slowest = std::time::Duration::ZERO;
        let (mut pages, mut after) = (0, String::new());
        loop {
            let begin = Instant::now();
            let page = shop
                .get(&format!("/products?limit=100&{start}{after}"))
                .await;
            slowest = slowest.max(begin.elapsed());
            pages += 1;
            if page["next"].is_null() {
                break;
            }
            after = format!("&after={}", text(&page["next"]));
        }
        println!("{pages} pages of {start:?}, the slowest: {slowest:?}");
    }
}

/// SC-003 and SC-004 of custom attributes: 50 values for each product and each variant.
#[sqlx::test]
#[ignore = "a measurement"]
async fn many_attributes_are_fast(db: PgPool) {
    let shop = shop(&db).await;
    sqlx::raw_sql(
        r#"INSERT INTO catalog.attribute
             (code, name, owner, kind, max_length, decimals, choices, required, public)
         SELECT left(owner, 1) || n, 'A', owner, (ARRAY['number', 'choice', 'choices', 'text'])[n % 4 + 1],
             CASE n % 4 WHEN 3 THEN 10000 END, CASE n % 4 WHEN 0 THEN 10 END,
             '[{"code": "cotton", "name": "C"}, {"code": "wool", "name": "W"}, {"code": "silk", "name": "S"}]',
             n % 5 = 0, false
         FROM unnest(ARRAY['product', 'variant']) owner, generate_series(0, 49) n;
         CREATE FUNCTION pg_temp.v(owner text, id bigint) RETURNS jsonb LANGUAGE sql AS $$
             SELECT jsonb_object_agg(owner || n, CASE n % 4
                 WHEN 0 THEN to_jsonb((id * (n + 1) % 1000 / 10)::text) WHEN 1 THEN '"cotton"'
                 WHEN 2 THEN '["cotton", "wool"]' ELSE to_jsonb('Some text about ' || id) END)
             FROM generate_series(0, 49) n $$;
         INSERT INTO catalog.product (name, description, state, attributes)
         SELECT 'Product ' || n, 'Text', 'active', pg_temp.v('p', n) FROM generate_series(1, 100000) n;
         INSERT INTO catalog.product_option (id, product_id, name, place)
         SELECT p * 10, p, 'Size', 0 FROM generate_series(1, 100000) p;
         INSERT INTO catalog.option_value (id, option_id, value, place)
         SELECT p * 10 + v, p * 10, v, v FROM generate_series(1, 100000) p, generate_series(1, 3) v;
         INSERT INTO catalog.variant
             (id, product_id, sku, sku_key, delivery, archived, value_ids, attributes)
         SELECT p * 10 + 3 + v, p, p || '-' || v, p || '-' || v, 'shipped', false,
             ARRAY[p * 10 + v], pg_temp.v('v', p)
         FROM generate_series(1, 100000) p, generate_series(1, 3) v;
         ANALYZE;"#,
    )
    .execute(&db)
    .await
    .unwrap();
    let mut slowest = [std::time::Duration::ZERO; 2];
    for id in (1..=100_000).step_by(997) {
        let begin = Instant::now();
        let product = shop.read(id).await;
        slowest[0] = slowest[0].max(begin.elapsed());
        let mut values = product["attributes"].clone();
        values["p0"] = json!("7.5");
        let variants: Vec<_> = product["variants"]
            .as_array()
            .unwrap()
            .iter()
            .map(|variant| {
                let mut values = variant["attributes"].clone();
                values["v4"] = json!("8.5");
                json!({"id": variant["id"], "attributes": values})
            })
            .collect();
        let begin = Instant::now();
        shop.edit(id, json!({"attributes": values, "variants": variants}))
            .await
            .unwrap();
        slowest[1] = slowest[1].max(begin.elapsed());
    }
    println!(
        "the slowest of 101 reads: {:?}, and edits of all 200 values: {:?}",
        slowest[0], slowest[1]
    );
    let less = json!([{"code": "cotton", "name": "C"}, {"code": "wool", "name": "W"}]);
    for (code, rule) in [
        ("p4", json!({"max": "1000"})),
        ("p4", json!({"max": "50"})),
        ("p1", json!({"choices": less})),
        ("p3", json!({"max_length": 100})),
        ("v4", json!({"max": "1000"})),
        ("v4", json!({"max": "50"})),
        ("v8", json!({"min": "0", "max": "1000", "decimals": 1})),
        ("v2", json!({"choices": less})),
        ("v3", json!({"max_length": 100})),
    ] {
        let id = shop.get(&format!("/attributes?code={code}")).await["items"][0]["id"].clone();
        let id = support::number(&id);
        let begin = Instant::now();
        let saved = shop.edit_attribute(id, rule.clone()).await;
        println!(
            "{code} {rule}: {:?}, accepted: {}",
            begin.elapsed(),
            saved.is_ok()
        );
    }
}

/// SC-003 to SC-005 of categories: 5,000 of them, and one has 100,000 products.
#[sqlx::test]
#[ignore = "a measurement"]
async fn a_large_tree_is_fast(db: PgPool) {
    let shop = shop(&db).await;
    sqlx::raw_sql(
        "INSERT INTO catalog.category (parent_id, place, name, description, visible)
         SELECT CASE WHEN n > 10 THEN n / 10 END, n, 'Category ' || n, repeat('text ', 50), true
         FROM generate_series(1, 5000) n;
         INSERT INTO catalog.product (name, description, state)
         SELECT 'Product ' || n, repeat('text ', 50),
             CASE WHEN n <= 50000 THEN 'archived' ELSE 'active' END FROM generate_series(1, 100000) n;
         INSERT INTO catalog.category_product SELECT 1, n, n * (1::bigint << 40)
             FROM generate_series(1, 100000) n;
         INSERT INTO catalog.category_product
             SELECT DISTINCT 2 + (p::bigint * k * 7919) % 4998, p, p * (1::bigint << 40)
             FROM generate_series(1, 100000) p, generate_series(1, 2) k;
         ANALYZE;",
    )
    .execute(&db)
    .await
    .unwrap();
    let begin = Instant::now();
    let tree = shop.get("/categories").await;
    let count = tree["items"].as_array().unwrap().len();
    println!("the tree of {count}: {:?}", begin.elapsed());
    for query in [
        "",
        "archived=true",
        "inside=true",
        "inside=true&archived=true",
    ] {
        let mut slowest = std::time::Duration::ZERO;
        let (mut pages, mut after) = (0, String::new());
        loop {
            let begin = Instant::now();
            let address = format!("/categories/1/products?limit=100&{query}{after}");
            let page = shop.get(&address).await;
            slowest = slowest.max(begin.elapsed());
            pages += 1;
            if page["next"].is_null() {
                break;
            }
            after = format!("&after={}", text(&page["next"]));
        }
        println!("{pages} pages of {query:?}, the slowest: {slowest:?}");
    }
    // Always the same spot, so its space is used up more than once.
    let mut times = Vec::new();
    for product in 60_000..60_100 {
        let to = json!({"id": "1", "put": [product.to_string()], "after": "70000"});
        let begin = Instant::now();
        shop.run::<catalog::api::PlaceProducts>(to).await.unwrap();
        times.push(begin.elapsed());
    }
    times.sort_unstable();
    println!(
        "move one product: normally {:?}, at most {:?}",
        times[50], times[99]
    );
    let begin = Instant::now();
    let to = json!({"id": "2", "parent": "3", "position": "first"});
    shop.run::<catalog::api::MoveCategory>(to).await.unwrap();
    println!("move a branch: {:?}", begin.elapsed());
}

/// SC-003 and SC-004 of markets and channels: 100,000 products and 50 channels.
#[sqlx::test]
#[ignore = "a measurement"]
async fn many_channels_are_fast(db: PgPool) {
    let shop = shop(&db).await;
    // Market 1 offers all but every tenth product, and market 2 only one of 500.
    sqlx::raw_sql(
        "INSERT INTO catalog.market (code, name, currency, countries, offers_all, open)
         SELECT 'm' || n, 'M', 'EUR', '{}', n <> 2, true FROM generate_series(1, 10) n;
         INSERT INTO catalog.channel (market_id, code, name, open)
         SELECT (n - 1) % 10 + 1, 'c' || n, 'C', true FROM generate_series(1, 50) n;
         INSERT INTO catalog.product (name, description, state)
         SELECT 'Product ' || n, repeat('text ', 50), 'active' FROM generate_series(1, 100000) n;
         INSERT INTO catalog.market_product (market_id, product_id, offered)
         SELECT 1, n * 10, false FROM generate_series(1, 10000) n
         UNION ALL SELECT 2, n * 500, true FROM generate_series(1, 200) n;
         INSERT INTO catalog.channel_product (channel_id, product_id, offered)
         SELECT c, n * 20, true FROM generate_series(1, 50) c, generate_series(1, 5000) n WHERE c <> 2;
         ANALYZE;",
    )
    .execute(&db)
    .await
    .unwrap();
    for channel in [1, 2] {
        let mut slowest = std::time::Duration::ZERO;
        let (mut pages, mut after) = (0, String::new());
        loop {
            let begin = Instant::now();
            let address = format!("/channels/{channel}/products?limit=100{after}");
            let page = shop.get(&address).await;
            slowest = slowest.max(begin.elapsed());
            pages += 1;
            if page["next"].is_null() {
                break;
            }
            after = format!("&after={}", text(&page["next"]));
        }
        println!("{pages} pages of channel {channel}, the slowest: {slowest:?}");
    }
    let begin = Instant::now();
    shop.get("/products/20/offers").await;
    println!("all places of a product: {:?}", begin.elapsed());
    for (offered, start) in [("no", 1), ("yes", 1), ("default", 1), ("no", 50_001)] {
        let products: Vec<_> = (start..start + 1000).map(|n: i64| n.to_string()).collect();
        let json = json!({"market": "3", "products": products, "offered": offered});
        let begin = Instant::now();
        let changed = shop
            .run::<catalog::api::SetOffers>(json)
            .await
            .unwrap()
            .changed;
        println!(
            "{offered:?} for 1,000 products, {changed} changed: {:?}",
            begin.elapsed()
        );
    }
}

/// SC-003 of product types: 100,000 products of one type.
#[sqlx::test]
#[ignore = "a measurement"]
async fn a_type_with_many_products_is_fast(db: PgPool) {
    use catalog::api::EditProductType;
    let shop = shop(&db).await;
    for (code, owner) in [
        ("sole", "product"),
        ("width", "variant"),
        ("rare", "variant"),
    ] {
        let json = json!({"code": code, "name": code, "owner": owner, "kind": "text"});
        shop.add_attribute(json).await.unwrap();
    }
    sqlx::raw_sql(
        "INSERT INTO catalog.product_type (name, attributes, options, delivery)
         VALUES ('Shoes', '{sole,width,rare}', '[]', 'shipped');
         INSERT INTO catalog.product (name, description, state, type_id, attributes)
         SELECT 'Product ' || n, repeat('text ', 50), 'active', 1, '{\"sole\": \"rubber\"}'
         FROM generate_series(1, 100000) n;
         INSERT INTO catalog.variant (id, product_id, sku, sku_key, delivery, archived, value_ids, attributes)
         SELECT p * 3 + v, p, p || '-' || v, p || '-' || v, 'shipped', false, ARRAY[v], '{\"width\": \"wide\"}'
         FROM generate_series(1, 100000) p, generate_series(1, 3) v;
         ANALYZE;",
    )
    .execute(&db)
    .await
    .unwrap();
    for (attributes, what) in [
        (json!(["width", "rare"]), "refused, all products have it"),
        (json!(["sole", "rare"]), "refused, all variants have it"),
        (json!(["sole", "width"]), "accepted"),
    ] {
        let json = json!({"id": "1", "version": "1", "attributes": attributes});
        let begin = Instant::now();
        let result = shop.run::<EditProductType>(json).await;
        println!("{what}: {:?}, {}", begin.elapsed(), result.is_ok());
    }
    for filter in ["", "&state=active", "&state=draft"] {
        let (mut times, mut after) = (Vec::new(), String::new());
        // A tenth of all pages.
        while times.len() < 100 {
            let begin = Instant::now();
            let page = shop
                .get(&format!("/products?type=1&limit=100{filter}{after}"))
                .await;
            times.push(begin.elapsed());
            if page["next"].is_null() {
                break;
            }
            after = format!("&after={}", text(&page["next"]));
        }
        let first = times[0];
        times.sort_unstable();
        let (middle, slowest) = (times[times.len() / 2], times[times.len() - 1]);
        println!(
            "{filter:?}: first {first:?}, middle {middle:?}, slowest {slowest:?} of {}",
            times.len()
        );
    }
    let plan: Vec<String> = sqlx::query_scalar(
        "EXPLAIN (ANALYZE, BUFFERS) SELECT id, name, state, version FROM catalog.product
         WHERE type_id = 1 AND id > 0 AND state = 'draft' ORDER BY id LIMIT 101",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    println!("{}", plan.join("\n"));
}

/// SC-004 of special values: 100,000 products, 50 channels, 5 languages and 1,000,000 rows.
#[sqlx::test]
#[ignore = "a measurement"]
async fn many_special_values_are_fast(db: PgPool) {
    use catalog::api::SetSpecialValues;
    let shop = shop(&db).await;
    // All products have a name in the languages 2 to 4. Almost none is missing in 2, and all are in 5.
    sqlx::raw_sql(
        "INSERT INTO catalog.market (code, name, currency, countries, offers_all, open)
         SELECT 'm' || n, 'M', 'EUR', '{}', true, true FROM generate_series(1, 10) n;
         INSERT INTO catalog.channel (market_id, code, name, open)
         SELECT (n - 1) % 10 + 1, 'c' || n, 'C', true FROM generate_series(1, 50) n;
         INSERT INTO catalog.language (code, name, main)
         SELECT code, code, code = 'en' FROM unnest(ARRAY['en', 'fr', 'de', 'it', 'es']) code;
         INSERT INTO catalog.attribute (code, name, owner, kind, max_length, choices, required, public)
         SELECT 'a' || n, 'A', 'product', 'text', 10000, '[]', false, false FROM generate_series(1, 50) n;
         INSERT INTO catalog.product (name, description, state, attributes)
         SELECT 'Product ' || n, repeat('text ', 50), 'active',
             (SELECT jsonb_object_agg('a' || a, 'Some text about ' || n) FROM generate_series(1, 50) a)
         FROM generate_series(1, 100000) n;
         INSERT INTO catalog.special_value (product_id, language_id, name, description, attributes)
         SELECT p, l, 'Name ' || p, repeat('mot ', 50), '{\"a1\": \"Lin\", \"a2\": \"Laver\"}'
         FROM generate_series(1, 100000) p, generate_series(2, 4) l WHERE l > 2 OR p % 50000 <> 0;
         INSERT INTO catalog.special_value (product_id, market_id, language_id, name)
         SELECT p, m, CASE WHEN p % 2 = 0 THEN 2 END, 'Market ' || p
         FROM generate_series(1, 100000) p, generate_series(1, 4) m;
         INSERT INTO catalog.special_value (product_id, channel_id, name)
         SELECT p, c, 'Channel ' || p FROM generate_series(1, 100000) p, generate_series(1, 3) c;
         ANALYZE;",
    )
    .execute(&db)
    .await
    .unwrap();
    let mut times = Vec::new();
    for id in (1..=100_000).step_by(499) {
        let begin = Instant::now();
        shop.get(&format!("/products/{id}/values?channel=1&language=fr"))
            .await;
        times.push(begin.elapsed());
    }
    let first = times[0];
    times.sort_unstable();
    println!(
        "one product for a reader: first {first:?}, middle {:?}, slowest {:?}",
        times[times.len() / 2],
        times[times.len() - 1]
    );
    for address in [
        "/channels/1/products?language=fr&limit=100",
        "/channels/50/products?language=es&limit=100",
        "/products?without_name_in=fr&limit=100",
        "/products?without_name_in=es&limit=100",
    ] {
        let (mut times, mut after) = (Vec::new(), String::new());
        while times.len() < 1000 {
            let begin = Instant::now();
            let page = shop.get(&format!("{address}{after}")).await;
            times.push(begin.elapsed());
            if page["next"].is_null() {
                break;
            }
            after = format!("&after={}", text(&page["next"]));
        }
        times.sort_unstable();
        println!(
            "{address}: middle {:?}, slowest {:?} of {}",
            times[times.len() / 2],
            times[times.len() - 1],
            times.len()
        );
    }
    let mut times = Vec::new();
    for id in (1..=100_000).step_by(997) {
        let json = json!({"id": id.to_string(), "channel": "9", "language": "de", "name": "N", "attributes": {"a3": "x"}});
        let begin = Instant::now();
        shop.run::<SetSpecialValues>(json).await.unwrap();
        times.push(begin.elapsed());
    }
    println!(
        "save special values: slowest {:?}",
        times.iter().max().unwrap()
    );
    for (what, rule) in [
        ("accepted", json!({"max_length": 5000})),
        ("refused", json!({"max_length": 3})),
    ] {
        let begin = Instant::now();
        let result = shop.edit_attribute(1, rule).await;
        println!(
            "a stricter rule, {what}: {:?}, {}",
            begin.elapsed(),
            result.is_ok()
        );
    }
    let json = json!({"id": "5"});
    let begin = Instant::now();
    shop.run::<catalog::api::RemoveLanguage>(json)
        .await
        .unwrap();
    println!("remove a language: {:?}", begin.elapsed());
}
