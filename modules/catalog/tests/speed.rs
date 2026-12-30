//! Measures the time goals of the specs with 100,000 products. Run it with
//! `cargo test --release -p catalog --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::Instant;

use catalog::api::{ChannelCode, open_market, open_market_by_id};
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
        "find=product",
        "find=product 7777",
        "find=nothing",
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
         SELECT (n - 1) % 10 + 1, n::text, 'C', true FROM generate_series(1, 50) n;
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
         SELECT (n - 1) % 10 + 1, n::text, 'C', true FROM generate_series(1, 50) n;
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

/// SC-001 and SC-004 of labels: 100,000 products, 1,800,000 option values, 50,000 words, 5 languages.
#[sqlx::test]
#[ignore = "a measurement"]
async fn many_words_are_fast(db: PgPool) {
    use catalog::api::TranslateWords;
    let shop = shop(&db).await;
    // French has all words but one, German a half, Italian none. The product 100001 is the largest.
    sqlx::raw_sql(
        "INSERT INTO catalog.market (code, name, currency, countries, offers_all, open)
         VALUES ('m', 'M', 'EUR', '{}', true, true);
         INSERT INTO catalog.channel (market_id, code, name, open) VALUES (1, '1', 'C', true);
         INSERT INTO catalog.language (code, name, main)
         SELECT code, code, code = 'en' FROM unnest(ARRAY['en', 'fr', 'de', 'it', 'es']) code;
         INSERT INTO catalog.category (place, name, description, visible)
         SELECT n, 'Category ' || n, 'Text', true FROM generate_series(1, 5000) n;
         INSERT INTO catalog.category_label (category_id, language_id, name, description)
         SELECT n, 2, 'Rayon ' || n, 'Texte' FROM generate_series(1, 5000) n;
         INSERT INTO catalog.product (name, description, state)
         SELECT 'Product ' || n, '', CASE WHEN n % 20 = 0 THEN 'archived' ELSE 'active' END
         FROM generate_series(1, 100001) n;
         INSERT INTO catalog.product_option (id, product_id, place, name)
         SELECT p * 10 + o, p, o,
             CASE o WHEN 0 THEN 'Size' WHEN 1 THEN 'Colour' ELSE 'Style ' || p % 500 END
         FROM generate_series(1, 100000) p, generate_series(0, 2) o;
         INSERT INTO catalog.option_value (id, option_id, place, value)
         SELECT o.id * 10 + v, o.id, v, CASE o.place WHEN 0 THEN 'S' || v
             WHEN 1 THEN 'Red ' || (o.product_id * 7 + v) % 25000
             ELSE 'V' || (o.product_id / 500) % 25 * 2 + v END
         FROM catalog.product_option o, generate_series(0, 7) v WHERE o.place < 2 OR v < 2;
         INSERT INTO catalog.product_option (id, product_id, place, name)
         SELECT 90000000 + o, 100001, o, 'Large ' || o FROM generate_series(1, 5) o;
         INSERT INTO catalog.option_value (id, option_id, place, value)
         SELECT 900000000 + o * 1000 + v, 90000000 + o, v, 'L' || v FROM generate_series(1, 5) o, generate_series(1, 200) v;
         INSERT INTO catalog.word (language_id, option, value, text)
         SELECT 2, name, NULL, 'mot' FROM catalog.product_option GROUP BY name
         UNION ALL SELECT 2, o.name, v.value, 'mot' FROM catalog.product_option o
             JOIN catalog.option_value v ON v.option_id = o.id
             WHERE v.value <> 'Red 24999' GROUP BY o.name, v.value;
         INSERT INTO catalog.word (language_id, option, value, text)
         SELECT 3, option, value, 'Wort' FROM catalog.word WHERE language_id = 2 AND id % 2 = 0;
         ANALYZE;",
    )
    .execute(&db)
    .await
    .unwrap();
    let words: i64 = sqlx::query_scalar("SELECT count(*) FROM catalog.word WHERE language_id = 2")
        .fetch_one(&db)
        .await
        .unwrap();
    println!("words in French: {words}");
    let mut times = Vec::new();
    for id in (1..=100_001).step_by(500) {
        let begin = Instant::now();
        shop.get(&format!("/products/{id}/values?channel=1&language=fr"))
            .await;
        times.push(begin.elapsed());
    }
    let first = times[0];
    let largest = times[times.len() - 1];
    times.sort_unstable();
    println!(
        "one product: first {first:?}, middle {:?}, slowest {:?}, the largest {largest:?}",
        times[times.len() / 2],
        times[times.len() - 1]
    );
    for address in [
        "/channels/1/products?language=fr&limit=100",
        "/categories?language=fr",
        "/words?language=fr&limit=100",
        "/words?language=fr&option=colour&limit=100",
        "/untranslated-labels?language=fr&limit=100",
        "/untranslated-labels?language=de&limit=100",
        "/untranslated-labels?language=it&limit=100",
    ] {
        let (mut times, mut after, mut items) = (Vec::new(), String::new(), 0);
        // Enough pages to get from the categories to the words.
        while times.len() < 110 {
            let begin = Instant::now();
            let page = shop.get(&format!("{address}{after}")).await;
            times.push(begin.elapsed());
            items += page["items"].as_array().unwrap().len();
            // One page is not enough to measure, so read it again.
            after = match page["next"].as_str() {
                Some(next) => format!("&after={next}"),
                None if times.len() < 10 => String::new(),
                None => break,
            };
        }
        times.sort_unstable();
        println!(
            "{address}: middle {:?}, slowest {:?} of {}, {items} items",
            times[times.len() / 2],
            times[times.len() - 1],
            times.len()
        );
    }
    let one = json!({"language": "it", "words": [{"option": "Size", "value": "S1", "text": "P"}]});
    let begin = Instant::now();
    shop.run::<TranslateWords>(one).await.unwrap();
    println!("a word of 100,000 products: {:?}", begin.elapsed());
    let word = |n: usize| json!({"option": "Colour", "value": format!("Red {n}"), "text": "Rosso"});
    let words: Vec<_> = (0..500).map(word).collect();
    let begin = Instant::now();
    shop.run::<TranslateWords>(json!({"language": "it", "words": words}))
        .await
        .unwrap();
    println!("500 words: {:?}", begin.elapsed());
}

/// SC-004 of images: 100,000 products and 500,000 images. The product 100001 has 100 images and 1,000
/// variants.
#[sqlx::test]
#[ignore = "a measurement"]
async fn many_images_are_fast(db: PgPool) {
    let shop = shop(&db).await;
    let values: Vec<_> = (0..100).map(|n| n.to_string()).collect();
    sqlx::raw_sql(
        "INSERT INTO catalog.market (code, name, currency, countries, offers_all, open)
         VALUES ('m', 'M', 'EUR', '{}', true, true);
         INSERT INTO catalog.channel (market_id, code, name, open) VALUES (1, '1', 'C', true);
         INSERT INTO catalog.language (code, name, main)
         SELECT code, code, code = 'en' FROM unnest(ARRAY['en', 'fr', 'de', 'it', 'es']) code;
         INSERT INTO catalog.product (name, description, state)
         SELECT 'Product ' || n, repeat('text ', 50), 'active' FROM generate_series(1, 100000) n;
         INSERT INTO kernel.file (key, kind, sender, name, state, type, size, fingerprint, uses,
             was_used, unused_since, width, height)
         SELECT md5(n::text), 'catalog.product_image', 'system test', 'a.jpg', 'sent', 'image/jpeg',
             100000, sha256('a'), 1, true, NULL, 800, 600 FROM generate_series(1, 500000) n;
         INSERT INTO catalog.product_image (product_id, place, file_id, text)
         SELECT (n - 1) / 5 + 1, (n - 1) % 5, n, 'A photo of the product' FROM generate_series(1, 500000) n;
         INSERT INTO kernel.file (key, kind, sender, name, state, type, size, fingerprint, uses,
             was_used, unused_since, width, height, copy_of)
         SELECT md5(n || ' ' || w), 'catalog.product_image', 'system test', 'a.webp', 'sent',
             'image/webp', 10000, sha256('a'), 1, true, NULL, w, w * 3 / 4, n
         FROM generate_series(1, 500000) n, unnest(ARRAY[320, 640, 1280, 1920]) w;
         INSERT INTO catalog.image_text (image_id, language_id, text)
         SELECT n, l, 'Une photo du produit' FROM generate_series(1, 500000) n, generate_series(2, 4) l
         WHERE l > 2 OR n <> 499990;",
    )
    .execute(&db)
    .await
    .unwrap();
    let variants: Vec<_> = (0..1000)
        .map(|n| {
            json!({"sku": format!("L-{n}"), "values": {
            "Colour": (n % 100).to_string(), "Size": (n / 100).to_string()}})
        })
        .collect();
    let options = json!([{"name": "Colour", "values": values}, {"name": "Size", "values": values}]);
    let large = json!({"name": "Large", "options": options, "variants": variants});
    let id = shop.create(large).await.unwrap().id;
    let product = shop.read(id).await;
    let mut files = Vec::new();
    for _ in 0..100 {
        files.push(shop.photo().await.to_string());
    }
    let images = |linked: usize| {
        let image = |(n, file): (usize, &String)| {
            let value = &product["options"][0]["values"][n]["id"];
            let linked_to = if n < linked {
                json!([value])
            } else {
                json!([])
            };
            json!({"file": file, "linked_to": linked_to, "text": "A photo", "translations": {"fr": "Une photo"}})
        };
        json!(files.iter().enumerate().map(image).collect::<Vec<_>>())
    };
    sqlx::raw_sql(
        "INSERT INTO kernel.file (key, kind, sender, name, state, type, size, fingerprint, uses,
             was_used, unused_since, width, height, copy_of)
         SELECT md5(id || ' ' || w), kind, sender, name, state, type, size, fingerprint, 1, true, NULL,
             w, w * 3 / 4, id
         FROM kernel.file, unnest(ARRAY[320, 640, 1280, 1920]) w WHERE id > 2500000;
         ANALYZE",
    )
    .execute(&db)
    .await
    .unwrap();
    for linked in [100, 0] {
        let begin = Instant::now();
        shop.set_images(id, images(linked)).await.unwrap();
        println!("save 100 images, {linked} linked: {:?}", begin.elapsed());
        for address in [
            format!("/products/{id}"),
            format!("/products/{id}/values?language=fr"),
        ] {
            measure(&shop, &address, 20).await;
        }
    }
    for address in [
        "/products/50000",
        "/products?limit=100",
        "/channels/1/products?language=fr&limit=100",
        "/products?without_image_text_in=fr&limit=100",
        "/products?without_image_text_in=es&limit=100",
        "/products?without_image_text_in=en&limit=100",
    ] {
        measure(&shop, address, 20).await;
    }
}

async fn measure(shop: &support::Shop, address: &str, times: usize) {
    let mut all = Vec::new();
    for _ in 0..times {
        let begin = Instant::now();
        shop.get(address).await;
        all.push(begin.elapsed());
    }
    let first = all[0];
    all.sort_unstable();
    println!(
        "{address}: first {first:?}, middle {:?}, slowest {:?}",
        all[times / 2],
        all[times - 1]
    );
}

/// SC-001 of bulk changes, without HTTP and with fewer products.
#[sqlx::test]
#[ignore = "a measurement"]
async fn loading_products_is_fast(db: PgPool) {
    let shop = shop(&db).await;
    let product = |n: usize| {
        let variant =
            |v: usize| json!({"sku": format!("{n}-{v}"), "values": {"Size": v.to_string()}});
        let variants: Vec<_> = (0..6).map(variant).collect();
        json!({
            "key": format!("A-{n}"), "name": format!("Product {n}"), "variants": variants,
            "options": [{"name": "Size", "values": ["0", "1", "2", "3", "4", "5"]}],
        })
    };
    let file: Vec<_> = (0..20_000).map(product).collect();
    for expected in [[20_000, 0, 0, 0], [0, 0, 20_000, 0]] {
        let begin = Instant::now();
        let (_, totals) = shop.load("erp", &file).await;
        println!("20,000 products, {totals:?}: {:?}", begin.elapsed());
        assert_eq!(totals, expected);
    }
}

/// SC-001 of loading places, with fewer products.
#[sqlx::test]
#[ignore = "a measurement"]
async fn loading_places_is_fast(db: PgPool) {
    let shop = shop(&db).await;
    sqlx::raw_sql(
        "INSERT INTO catalog.market (code, name, currency, countries, offers_all, open)
         VALUES ('eu', 'EU', 'EUR', '{}', false, true);
         INSERT INTO catalog.language (code, name, main)
         SELECT code, code, code = 'en' FROM unnest(ARRAY['en', 'fr', 'de']) code;
         INSERT INTO catalog.category (parent_id, place, name, description, visible)
         SELECT NULL, n, 'Top ' || n, '', true FROM generate_series(1, 50) n;
         INSERT INTO catalog.category (parent_id, place, name, description, visible)
         SELECT (n - 1) % 50 + 1, n, 'Inside ' || n, '', true FROM generate_series(1, 4950) n",
    )
    .execute(&db)
    .await
    .unwrap();
    let product = |n: usize| {
        let inside = n % 4950;
        json!({
            "key": format!("A-{n}"), "name": format!("Product {n}"), "variants": [{"sku": n.to_string()}],
            "categories": [[format!("Top {}", inside % 50 + 1), format!("Inside {}", inside + 1)], ["Top 1"]],
            "markets": {"eu": "yes"},
            "special": [
                {"language": "fr", "name": format!("Produit {n}"), "description": "Un texte"},
                {"language": "de", "name": format!("Produkt {n}"), "description": "Ein Text"},
            ],
        })
    };
    let file: Vec<_> = (0..5_000).map(product).collect();
    for expected in [[5_000, 0, 0, 0], [0, 0, 5_000, 0]] {
        let begin = Instant::now();
        let (results, totals) = shop.load("erp", &file).await;
        println!(
            "5,000 products with places, {totals:?}: {:?}",
            begin.elapsed()
        );
        assert_eq!(totals, expected, "{:?}", results[0]);
    }
    // Everything is compared again after a change of the tree.
    sqlx::raw_sql("UPDATE catalog.category SET version = 2 WHERE id = 50")
        .execute(&db)
        .await
        .unwrap();
    let begin = Instant::now();
    assert_eq!(shop.load("erp", &file).await.1, [0, 0, 5_000, 0]);
    println!(
        "5,000 products after a change of a category: {:?}",
        begin.elapsed()
    );
}

#[sqlx::test]
#[ignore = "a measurement"]
async fn a_code_is_as_fast_as_an_id(db: PgPool) {
    let _shop = shop(&db).await;
    sqlx::raw_sql(
        "INSERT INTO catalog.market (code, name, currency, countries, offers_all, open)
         SELECT 'm' || n, 'M', 'EUR', '{}', true, true FROM generate_series(1, 250) n;
         INSERT INTO catalog.channel (market_id, code, name, open)
         SELECT m.id, m.code || '_' || n, 'C', true FROM catalog.market m, generate_series(1, 4) n;
         ANALYZE;",
    )
    .execute(&db)
    .await
    .unwrap();
    let channels = "SELECT id, code FROM catalog.channel";
    let channels: Vec<(i64, String)> = sqlx::query_as(channels).fetch_all(&db).await.unwrap();
    let mut times = [Vec::new(), Vec::new()];
    for (id, code) in channels {
        let code = ChannelCode::new(code.as_str());
        let begin = Instant::now();
        let by_id = open_market_by_id(&db, id).await.unwrap();
        times[0].push(begin.elapsed());
        let begin = Instant::now();
        let by_code = open_market(&db, &code).await.unwrap();
        times[1].push(begin.elapsed());
        assert_eq!(by_id.channel, by_code.channel);
    }
    for (name, mut times) in ["ID", "code"].into_iter().zip(times) {
        times.sort();
        println!(
            "by {name}: middle {:?}, 99% below {:?}",
            times[500], times[990]
        );
    }
}
