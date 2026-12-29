//! Measures the time goals of the spec. Run it with
//! `cargo test --release -p search --test speed -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use catalog::api::{AddChannel, EditCategory, EditProduct};
use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::Database;
use ecomminux_worker::Worker;
use pricing::api::EditPriceList;
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{Shop, TEST, shop, work};
use tokio::sync::watch;

/// COUNT products with 3 variants, 4 channels and 2 languages. Half of the products are in the category 1.
const PRODUCTS: &str = "
    INSERT INTO catalog.market (code, name, currency, countries, offers_all, open)
    VALUES ('eu', 'EU', 'EUR', '{FR}', true, true), ('us', 'US', 'USD', '{US}', true, true);
    INSERT INTO catalog.channel (market_id, code, name, open)
    SELECT 1 + n % 2, n::text, 'Channel', true FROM generate_series(1, 4) n;
    INSERT INTO catalog.language (code, name, main) VALUES ('en', 'English', true);
    INSERT INTO catalog.language (code, name, main) VALUES ('fr', 'French', false);
    INSERT INTO catalog.attribute (code, name, owner, kind, choices, required, public)
    SELECT 'a' || n, 'A', 'product', 'text', '[]', false, n <= 5 FROM generate_series(1, 10) n;
    INSERT INTO catalog.product (name, description, state, attributes)
    SELECT 'Product ' || n, repeat('A long text. ', 50), 'active', (
        SELECT jsonb_object_agg('a' || a, 'value ' || n % 100) FROM generate_series(1, 10) a)
    FROM generate_series(1, COUNT) n;
    INSERT INTO catalog.product_option (id, product_id, place, name)
    SELECT 10000000 + n, n, 0, 'Size' FROM generate_series(1, COUNT) n;
    INSERT INTO catalog.option_value (id, option_id, place, value)
    SELECT 20000000 + n * 3 + v, 10000000 + n, v, (ARRAY['S', 'M', 'L'])[v + 1]
    FROM generate_series(1, COUNT) n, generate_series(0, 2) v;
    INSERT INTO catalog.variant (id, product_id, sku, sku_key, delivery, archived, value_ids)
    SELECT 30000000 + n * 3 + v, n, 'S' || n || '-' || v, 's' || n || '-' || v, 'shipped', false,
        ARRAY[20000000 + n * 3 + v]
    FROM generate_series(1, COUNT) n, generate_series(0, 2) v;
    INSERT INTO catalog.special_value (product_id, language_id, name)
    SELECT n, 2, 'Produit ' || n FROM generate_series(1, COUNT) n;
    INSERT INTO catalog.category (place, name, description, visible)
    SELECT n, 'Category ' || n, '', true FROM generate_series(1, 500) n;
    INSERT INTO catalog.category_product SELECT 1, n, n FROM generate_series(1, COUNT / 2) n;
    INSERT INTO catalog.category_product SELECT 2 + n % 400, n, n FROM generate_series(1, COUNT) n;
    ANALYZE;";

#[sqlx::test]
#[ignore = "a measurement"]
async fn edits_are_soon_in_the_index(db: PgPool) {
    let shop = shop(&db).await;
    shop.sql(&PRODUCTS.replace("COUNT", "20000")).await;
    let mut indexer = shop.indexer().await;
    println!("20,000 products: {:?}", work(&mut indexer).await);
    let size = "SELECT sum(pg_total_relation_size(c.oid))::bigint / 1000000 FROM pg_class c
        WHERE relnamespace = 'search'::regnamespace AND relkind = 'r'";
    println!("size: {} MB", shop.number(size).await);
    shop.sql("ANALYZE").await;

    let mut times = Vec::new();
    for id in 1..=100 {
        let edit = json!({"id": id.to_string(), "version": "1", "name": "Another name"});
        shop.run::<EditProduct>(edit).await.unwrap();
        times.push(work(&mut indexer).await);
    }
    times.sort();
    println!(
        "one product: middle {:?}, slowest {:?}",
        times[50], times[99]
    );
    assert!(times[99] < Duration::from_secs(1), "SC-001");

    let edit = json!({"id": "1", "version": "1", "visible": false});
    shop.run::<EditCategory>(edit).await.unwrap();
    let time = work(&mut indexer).await;
    println!("hide a category with 10,000 products: {time:?}");
    assert!(time < Duration::from_secs(30), "SC-003");

    let begin = Instant::now();
    let key = shop.app("catalog.view").await;
    for id in 1..=100 {
        let (status, _) = shop
            .get(Some(&key), &format!("/admin/search/products/{id}"))
            .await;
        assert_eq!(status, 200);
    }
    println!("read one: {:?}", begin.elapsed() / 100);
}

/// Edits products until `done`, and measures how long the index needs for each.
async fn edit_until(shop: &Shop, done: impl AsyncFn() -> bool) -> Vec<Duration> {
    let mut times = Vec::new();
    while !done().await {
        let id = times.len() * 97 + 1;
        let sql = format!("SELECT version FROM catalog.product WHERE id = {id}");
        let version = shop.number(&sql).await.to_string();
        let name = format!("Edit {version}");
        let edit = json!({"id": id.to_string(), "version": version, "name": name});
        shop.run::<EditProduct>(edit).await.unwrap();
        let begin = Instant::now();
        let found = format!(
            "SELECT count(*) FROM search.product p JOIN kernel.index_state s USING (slot)
             WHERE p.product_id = {id} AND p.channel_id = 1 AND p.language = 'en'
                 AND p.name = '{name}'"
        );
        while shop.number(&found).await == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        times.push(begin.elapsed());
    }
    times.sort();
    times
}

fn print(what: &str, times: &[Duration]) {
    let (count, middle) = (times.len(), times[times.len() / 2]);
    println!(
        "{what}: {count} times, middle {middle:?}, slowest {:?}",
        times[count - 1]
    );
}

#[sqlx::test]
#[ignore = "a measurement"]
async fn a_large_catalog_is_built_again(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let count = std::env::var("ECOMMINUX_TEST_PRODUCTS").unwrap_or("200000".to_owned());
    let begin = Instant::now();
    shop.sql(&PRODUCTS.replace("COUNT", &count)).await;
    println!("{count} products made in {:?}", begin.elapsed());
    let begin = Instant::now();
    let (stop, stopped) = watch::channel(false);
    let options = (*db.connect_options()).clone();
    let worker = Worker::new(Database::new(options, &shop.registry), &shop.registry);
    let worker = tokio::spawn(async move { worker.run(stopped).await });
    while shop
        .number("SELECT count(*) FROM kernel.index_state WHERE slot IS NOT NULL")
        .await
        == 0
    {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    println!("first build: {:?}", begin.elapsed());

    // Shoppers read the first page of a category all the time: with a complete request, and only from the
    // index.
    let reader = |is_request: bool| {
        let (shop, stopped) = (Arc::clone(&shop), stop.subscribe());
        tokio::spawn(async move {
            let mut times = Vec::new();
            while !*stopped.borrow() {
                let begin = Instant::now();
                if is_request {
                    let page = "/search/products?channel=1&category=1&limit=24";
                    let (_, answer) = shop.get(None, page).await;
                    assert_eq!(answer["items"].as_array().unwrap().len(), 24);
                } else {
                    let rows = "SELECT count(*) FROM (
                        SELECT p.name FROM kernel.index_state s
                        JOIN search.product_category c ON c.slot = s.slot AND c.category_id = 1
                        JOIN search.product p ON p.slot = s.slot AND p.product_id = c.product_id
                            AND p.channel_id = 1 AND p.language = 'en'
                        ORDER BY c.place LIMIT 24) t";
                    assert_eq!(shop.number(rows).await, 24);
                }
                times.push(begin.elapsed());
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            times.sort();
            times
        })
    };
    let (requests, reader) = (reader(true), reader(false));
    let begin = Instant::now();
    let quiet = edit_until(&shop, async || begin.elapsed() > Duration::from_secs(5)).await;
    print("edits, nothing else to do", &quiet);

    shop.sql("UPDATE kernel.index_state SET switched_at = now() - interval '1 hour'")
        .await;
    let old = shop.slot().await;
    let begin = Instant::now();
    shop.database
        .rebuild_index(&TEST, "search.products")
        .await
        .unwrap();
    let times = edit_until(&shop, async || shop.slot().await != old).await;
    let rebuild = begin.elapsed();
    println!("rebuild: {rebuild:?}");
    print("edits during the rebuild", &times);
    let mut slowest = times[times.len() - 1];

    let begin = Instant::now();
    let channel = json!({"market": "1", "code": "new", "name": "New"});
    let channel = shop.run::<AddChannel>(channel).await.unwrap().id;
    let last = format!(
        "SELECT count(*) FROM search.product p JOIN kernel.index_state s USING (slot)
         WHERE product_id = {count} AND channel_id = {channel}"
    );
    let times = edit_until(&shop, async || shop.number(&last).await > 0).await;
    println!("a new channel: {:?}", begin.elapsed());
    print("edits during it", &times);
    slowest = slowest.max(times[times.len() - 1]);

    stop.send(true).unwrap();
    let pages = reader.await.unwrap();
    print("a page of a category", &pages);
    print("the same with a complete request", &requests.await.unwrap());
    worker.await.unwrap();
    // The goals are for this many.
    if count == "200000" {
        assert!(rebuild < Duration::from_secs(120), "SC-001");
        assert!(slowest < Duration::from_secs(2), "SC-002");
        assert!(pages[pages.len() - 1] < Duration::from_millis(50), "SC-003");
    }
}

/// Two words in each name, and attributes of each kind: `a1` is a choice of 100, `a2` a number below
/// 1,000, `a3` a date, and `a4` yes or no.
const FOR_SHOPPERS: &str = "
    UPDATE catalog.attribute SET kind = (ARRAY['choice', 'number', 'date', 'yes_no'])[id] WHERE id < 5;
    UPDATE catalog.channel SET open = true;
    UPDATE catalog.product SET
        name = (ARRAY['Red', 'Blue', 'Green', 'White'])[1 + id % 4] || ' Word' || id % 2000 || ' ' || id,
        attributes = attributes || jsonb_build_object('a1', 'c' || id % 100, 'a2', (id * 7 % 1000)::text,
            'a3', (date '2020-01-01' + (id % 2000)::int)::text, 'a4', id % 2 = 0);
    DELETE FROM catalog.special_value;
    INSERT INTO catalog.category_product SELECT 500, n, n FROM generate_series(1, COUNT) n;
    ANALYZE;";

/// Each variant has a price in both markets, from 5 to 505. One product of 50 has none. The first of two lists is a sale in
/// a week, and the second one is a running sale. Each has one product of 20.
const PRICES: &str = "
    INSERT INTO pricing.base_price (variant_id, market_id, micros, currency, since)
    SELECT v.id, m.id, (5 + product_id * 7919 % 50000 / 100.0 + v.id % 3) * 1000000, m.currency, now()
    FROM catalog.variant v, catalog.market m WHERE product_id % 50 > 0;
    INSERT INTO pricing.price_list (market_id, name, starts_at, ends_at, since) VALUES
        (1, 'Later', now() + interval '7 days', now() + interval '9 days', now()),
        (1, 'Now', now() - interval '1 day', now() + interval '3 days', now());
    INSERT INTO pricing.list_price (list_id, variant_id, quantity, micros, currency, since)
    SELECT l.id, v.id, 1, 4000000 + v.id % 1000 * 1000, 'EUR', now()
    FROM catalog.variant v, pricing.price_list l WHERE product_id % 20 = l.id;
    ANALYZE;";

/// An open shop with its index, and how many products it has.
async fn for_shoppers(db: &PgPool) -> (Shop, String) {
    let shop = shop(db).await;
    let count = std::env::var("ECOMMINUX_TEST_PRODUCTS").unwrap_or("200000".to_owned());
    shop.sql(&(PRODUCTS.to_owned() + FOR_SHOPPERS + PRICES).replace("COUNT", &count))
        .await;
    let mut indexer = shop.indexer().await;
    println!("{count} products: {:?}", work(&mut indexer).await);
    let size = "SELECT sum(pg_total_relation_size(c.oid))::bigint / 1000000 FROM pg_class c
        WHERE relnamespace = 'search'::regnamespace AND relkind = 'r'";
    println!("size: {} MB", shop.number(size).await);
    (shop, count)
}

#[sqlx::test]
#[ignore = "a measurement"]
async fn lists_are_fast(db: PgPool) {
    let (shop, count) = for_shoppers(&db).await;
    let mut slowest = Duration::ZERO;
    let mut usual = Vec::new();
    // Those that are not usual only count for SC-002.
    for (is_usual, what, more) in [
        (true, "everything", ""),
        (true, "by name", "&sort=name"),
        (true, "a small category", "&category=7"),
        (true, "a small category by name", "&category=7&sort=name"),
        (true, "a category with half", "&category=1"),
        (
            true,
            "a category with half, by name",
            "&category=1&sort=name",
        ),
        (
            true,
            "a category with half, newest",
            "&category=1&sort=newest",
        ),
        (true, "a rare word", "&words=word77"),
        (true, "a rare word by name", "&words=word77&sort=name"),
        (true, "two words", "&words=red%20word12"),
        (true, "an SKU", "&words=S4711-2"),
        (true, "a common word", "&words=red"),
        (true, "one letter", "&words=w"),
        (true, "a word that nothing has", "&words=nothing"),
        (true, "a choice", "&attributes=a1:c5"),
        (true, "a choice by name", "&attributes=a1:c5&sort=name"),
        (true, "a size", "&options=Size:M"),
        (true, "a size by name", "&options=Size:M&sort=name"),
        (true, "a number", "&attributes=a2:10..200"),
        (
            true,
            "a category with filters",
            "&category=1&attributes=a1:c5,c6;a4:true&options=Size:M",
        ),
        (
            true,
            "a small category with filters",
            "&category=7&attributes=a2:10..200&options=Size:M",
        ),
        (
            true,
            "a word with filters",
            "&words=red&attributes=a1:c4;a2:..500",
        ),
        (true, "the lowest price", "&sort=lowest_price"),
        (true, "the highest price", "&sort=highest_price"),
        (
            true,
            "a small category by price",
            "&category=7&sort=lowest_price",
        ),
        (
            true,
            "a category with half, by price",
            "&category=1&sort=lowest_price",
        ),
        (
            true,
            "a rare word by price",
            "&words=word77&sort=lowest_price",
        ),
        (true, "a range of prices", "&price=100..200"),
        (
            true,
            "a range by price",
            "&price=100..200&sort=lowest_price",
        ),
        (
            true,
            "a range by the highest price",
            "&price=100..200&sort=highest_price",
        ),
        (
            true,
            "a range and a size in a category",
            "&category=1&price=20..50&options=Size:M&sort=lowest_price",
        ),
        (
            false,
            "a size by price",
            "&options=Size:M&sort=lowest_price",
        ),
        (false, "a price that nothing has", "&price=9000.."),
        (
            false,
            "the same by price, in the largest category",
            "&category=500&price=9000..&options=Size:S,M,L&sort=highest_price",
        ),
        (
            false,
            "a number that nothing has, by price",
            "&attributes=a2:5000..&sort=lowest_price",
        ),
        (false, "a choice that nothing has", "&attributes=a1:zero"),
        (false, "a number that nothing has", "&attributes=a2:5000.."),
        (false, "the same by name", "&attributes=a2:5000..&sort=name"),
        (
            false,
            "the same in the largest category",
            "&category=500&attributes=a2:5000..&sort=name",
        ),
        (
            false,
            "a date that nothing has, and all else",
            "&category=500&words=w&attributes=a3:2030-01-01..;a2:0..;a4:true,false&options=Size:S,M,L&sort=name",
        ),
        (
            false,
            "filters that exclude each other",
            "&attributes=a4:true;a2:1..1;a1:c1,c3,c5,c7&sort=name",
        ),
    ] {
        let mut times = Vec::new();
        let mut after = String::new();
        let mut items = 0;
        for page in 0..20 {
            // The first five pages, each four times.
            if page % 5 == 0 {
                after.clear();
            }
            let address = format!("/search/products?channel=1&limit=24{more}{after}");
            let begin = Instant::now();
            let (status, answer) = shop.get(None, &address).await;
            times.push(begin.elapsed());
            assert_eq!(status, 200, "{answer}");
            if page == 0 {
                items = answer["items"].as_array().unwrap().len();
            }
            after = match answer["next"].as_str() {
                Some(next) => format!("&after={next}"),
                None => String::new(),
            };
        }
        times.sort();
        println!(
            "{:>9.1?} {:>9.1?}  {items:>2}  {what}",
            times[10], times[19]
        );
        slowest = slowest.max(times[19]);
        if is_usual {
            usual.extend(times);
        }
    }
    usual.sort();
    let most = usual[usual.len() * 95 / 100];
    println!("95 of 100 usual requests: {most:?}, slowest of all: {slowest:?}");
    if count == "200000" {
        assert!(most < Duration::from_millis(50), "SC-001");
        assert!(slowest < Duration::from_secs(2), "SC-002");
    }
}

#[sqlx::test]
#[ignore = "a measurement"]
async fn counts_are_fast(db: PgPool) {
    let (shop, count) = for_shoppers(&db).await;
    // One product of 40.
    let sql = "INSERT INTO search.product_category
        SELECT slot, product_id, 600, product_id FROM search.product_category
        WHERE category_id = 500 AND product_id % 40 = 0;
        ANALYZE search.product_category";
    shop.sql(sql).await;
    let mut slowest = Duration::ZERO;
    let mut usual = Vec::new();
    let ranges: Vec<_> = (1..50).map(|n| format!("{n}000..{n}000.5")).collect();
    let dates: Vec<_> = (30..79)
        .map(|n| format!("20{n}-01-01..20{n}-02-01"))
        .collect();
    let many = format!(
        "&category=500&words=w&attributes=a2:0..,{};a3:2000-01-01..,{};a4:true,false&options=Size:S,M,L",
        ranges.join(","),
        dates.join(",")
    );
    for (is_usual, what, more) in [
        (
            false,
            "everything in 100 ranges, and all else",
            many.as_str(),
        ),
        (true, "a category with 1 of 40", "&category=600"),
        (true, "and a size", "&category=600&options=Size:M"),
        (true, "and a choice", "&category=600&attributes=a1:c40,c80"),
        (true, "and a number", "&category=600&attributes=a2:10..500"),
        (
            true,
            "and four filters",
            "&category=600&attributes=a1:c40,c80;a2:10..900;a4:true&options=Size:M",
        ),
        (true, "and a price", "&category=600&price=20..200"),
        (
            false,
            "everything with a price and a size",
            "&price=20..200&options=Size:M",
        ),
        (true, "a rare word", "&words=word77"),
        (true, "nothing", "&words=nothing"),
        (false, "a common word", "&words=red"),
        (false, "a category with half", "&category=1"),
        (
            false,
            "and four filters",
            "&category=1&attributes=a1:c5,c6;a2:10..900;a4:true&options=Size:M",
        ),
        (false, "everything", ""),
        (false, "everything in a size", "&options=Size:M"),
        (
            false,
            "everything in all sizes, and all else",
            "&category=500&words=w&attributes=a2:0..;a3:2000-01-01..;a4:true,false&options=Size:S,M,L",
        ),
    ] {
        let mut times = Vec::new();
        let mut products = 0;
        for _ in 0..if is_usual { 20 } else { 5 } {
            let address = format!("/search/filters?channel=1{more}");
            let begin = Instant::now();
            let (status, answer) = shop.get(None, &address).await;
            times.push(begin.elapsed());
            assert_eq!(status, 200, "{answer}");
            products = answer["products"].as_i64().unwrap();
        }
        times.sort();
        let (middle, last) = (times[times.len() / 2], times[times.len() - 1]);
        println!("{middle:>9.1?} {last:>9.1?}  {products:>6}  {what}");
        slowest = slowest.max(last);
        if is_usual {
            usual.extend(times);
        }
    }
    usual.sort();
    let most = usual[usual.len() * 95 / 100];
    println!("95 of 100 usual requests: {most:?}, slowest of all: {slowest:?}");
    if count == "200000" {
        assert!(most < Duration::from_millis(300), "SC-001");
        assert!(slowest < Duration::from_secs(3), "SC-002");
    }
}

/// SC-004 of the prices.
#[sqlx::test]
#[ignore = "a measurement"]
async fn a_price_list_is_soon_in_the_index(db: PgPool) {
    let shop = shop(&db).await;
    let sql = PRODUCTS.to_owned() + FOR_SHOPPERS + PRICES;
    // 3,334 products with 3 variants.
    let sql = sql.replace("product_id % 20 = l.id", "product_id % 6 = l.id");
    shop.sql(&sql.replace("COUNT", "20000")).await;
    let mut indexer = shop.indexer().await;
    work(&mut indexer).await;
    let count = shop.number("SELECT count(*) FROM pricing.list_price WHERE list_id = 1");
    assert!(count.await > 9_990);
    let starts = SystemTime::now() + Duration::from_secs(3600);
    let edit = json!({"id": "1", "version": "1", "name": "Later", "starts_at": Time(starts)});
    shop.run::<EditPriceList>(edit).await.unwrap();
    let time = work(&mut indexer).await;
    println!("another period for 10,000 prices: {time:?}");
    assert!(time < Duration::from_secs(30), "SC-004");
}

/// SC-002 of the response cache.
#[sqlx::test]
#[ignore = "a measurement"]
async fn kept_pages_are_fast(db: PgPool) {
    let (shop, _) = for_shoppers(&db).await;
    let cached = shop.cached().await;
    let mut pages = Vec::new();
    for category in 1..=50 {
        for more in ["", "&sort=name", "&options=Size:M"] {
            pages.push(format!(
                "/search/products?channel=1&limit=24&category={category}{more}"
            ));
        }
        pages.push(format!(
            "/search/filters?channel=1&category={}",
            category + 1
        ));
    }
    let mut times = [Vec::new(), Vec::new()];
    for _ in 0..50 {
        for page in &pages {
            let begin = Instant::now();
            let ((status, _), was_kept) = cached.get(page).await;
            times[usize::from(was_kept)].push(begin.elapsed());
            assert_eq!(status, 200);
        }
    }
    for (what, times) in ["made", "kept"].iter().zip(&mut times) {
        times.sort();
        let at = |part: usize| times[times.len() * part / 100];
        println!(
            "{what}: {} times, middle {:?}, 99% {:?}",
            times.len(),
            at(50),
            at(99)
        );
    }
    let kept = &times[1];
    assert!(
        kept[kept.len() * 99 / 100] < Duration::from_millis(2),
        "SC-002"
    );
}
