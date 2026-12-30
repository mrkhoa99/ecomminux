//! Prices that begin and end, and what a change of a price does. Written from the spec, before the code. Needs
//! PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, SystemTime};

use serde_json::json;
use sqlx::postgres::PgPool;
use support::edits::allow_rebuild;
use support::{Cached, Shop, active, category, open_shop, product, ready, work};

const HOUR: Duration = Duration::from_secs(3600);

/// Until a sale begins. On a busy computer, 3 seconds were not enough to look at the prices before it.
const PREPARING: Duration = Duration::from_secs(10);

/// The kitchen 1 has a mug for 9 and a pan for 20, and the living room 2 a sofa for 500.
async fn prepare(db: &PgPool) -> Shop {
    let shop = open_shop(db).await;
    let mut ids = Vec::new();
    for (name, price) in [("Mug", "9"), ("Pan", "20"), ("Sofa", "500")] {
        ids.push(product(&shop, name, json!({})).await);
        shop.price(1, &name.to_uppercase(), Some(price)).await;
    }
    category(&shop, "Kitchen", None, &ids[..2]).await;
    category(&shop, "Living", None, &ids[2..]).await;
    shop
}

async fn until(time: SystemTime) {
    let left = time.duration_since(SystemTime::now()).unwrap_or_default();
    tokio::time::sleep(left).await;
}

/// The names and prices of a kept page, such as `Mug 9.00`, or the range of the filters.
async fn read(cached: &Cached, address: &str) -> String {
    let ((status, answer), _) = cached.get(&format!("/search/{address}")).await;
    assert_eq!(status, 200, "{answer}");
    let amount = |price: &serde_json::Value| price["amount"].as_str().unwrap().to_owned();
    let Some(items) = answer["items"].as_array() else {
        let price = &answer["price"];
        return format!("{} to {}", amount(&price["from"]), amount(&price["to"]));
    };
    let items = items.iter().map(|item| {
        format!(
            "{} {}",
            item["name"].as_str().unwrap(),
            amount(&item["price"])
        )
    });
    items.collect::<Vec<_>>().join(", ")
}

/// Nobody works on the index while the sale begins and ends.
#[sqlx::test]
async fn a_sale_begins_and_ends_by_itself(db: PgPool) {
    let shop = prepare(&db).await;
    let mut indexer = ready(&shop).await;
    let cached = shop.cached().await;
    let begins = SystemTime::now() + PREPARING;
    let ends = begins + Duration::from_secs(4);
    let sale = shop.price_list(1, (Some(begins), Some(ends))).await;
    shop.in_list(sale, "PAN", 1, Some("7")).await;
    work(&mut indexer).await;
    drop(indexer);
    let pages = [
        "products?channel=web&category=1",
        "products?channel=web&category=1&sort=lowest_price",
        "products?channel=web&sort=name&price=..10",
        "filters?channel=web&category=1",
    ];
    let before = [
        "Mug 9.00, Pan 20.00",
        "Mug 9.00, Pan 20.00",
        "Mug 9.00",
        "9.00 to 20.00",
    ];
    let during = [
        "Mug 9.00, Pan 7.00",
        "Pan 7.00, Mug 9.00",
        "Mug 9.00, Pan 7.00",
        "7.00 to 9.00",
    ];
    let is = async |expected: [&str; 4]| {
        for (page, expected) in pages.iter().zip(expected) {
            assert_eq!(read(&cached, page).await, expected, "{page}");
        }
    };
    tokio::time::sleep(Duration::from_secs(1)).await;
    is(before).await;
    let second = Duration::from_secs(1);
    // Kept until the last moment.
    until(begins - second / 2).await;
    is(before).await;
    let kept = cached.get(&format!("/search/{}", pages[0])).await.1;
    assert!(kept);
    until(begins + second).await;
    is(during).await;
    assert!(cached.get(&format!("/search/{}", pages[0])).await.1);
    until(ends + second).await;
    is(before).await;
}

#[sqlx::test]
async fn changes_of_lists_reach_the_index(db: PgPool) {
    let shop = prepare(&db).await;
    let mut indexer = ready(&shop).await;
    let price = async |shop: &Shop| {
        let (_, answer) = shop
            .get(None, "/search/products?channel=web&words=pan")
            .await;
        answer["items"][0]["price"]["amount"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let now = SystemTime::now();
    let sale = shop.price_list(1, (None, None)).await;
    shop.in_list(sale, "PAN", 1, Some("7")).await;
    work(&mut indexer).await;
    assert_eq!(price(&shop).await, "20.00");
    let starts = Some(now - HOUR);
    shop.edit_price_list(sale, "Sale", (starts, None)).await;
    work(&mut indexer).await;
    assert_eq!(price(&shop).await, "7.00");
    shop.in_list(sale, "PAN", 1, Some("8")).await;
    work(&mut indexer).await;
    assert_eq!(price(&shop).await, "8.00");

    // Story 3, scenario 4: another name writes no product.
    let rows = "SELECT string_agg(xmin::text, ' ') FROM search.product";
    let before = shop.texts(rows).await;
    shop.edit_price_list(sale, "Another", (starts, None)).await;
    work(&mut indexer).await;
    assert_eq!(shop.texts(rows).await, before);

    allow_rebuild(&shop).await;
    work(&mut indexer).await;
    assert_eq!(price(&shop).await, "8.00");
    shop.edit_price_list(sale, "Another", (starts, Some(now)))
        .await;
    work(&mut indexer).await;
    assert_eq!(price(&shop).await, "20.00");
}

/// Story 3, scenario 3.
#[sqlx::test]
async fn a_price_clears_only_the_pages_that_it_changes(db: PgPool) {
    let shop = prepare(&db).await;
    let mut indexer = ready(&shop).await;
    let cached = shop.cached().await;
    let pages = [
        ("kitchen", "products?channel=web&category=1"),
        ("kitchen, first", "products?channel=web&category=1&limit=1"),
        (
            "kitchen by price",
            "products?channel=web&category=1&sort=highest_price&limit=1",
        ),
        ("kitchen, free", "products?channel=web&category=1&price=0"),
        ("kitchen, filters", "filters?channel=web&category=1"),
        ("living", "products?channel=web&category=2"),
        (
            "living by price",
            "products?channel=web&category=2&sort=lowest_price",
        ),
        ("living, filters", "filters?channel=web&category=2"),
        (
            "all by price",
            "products?channel=web&sort=lowest_price&limit=1",
        ),
    ];
    let mut made = async || {
        work(&mut indexer).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        let mut made = Vec::new();
        for (name, address) in pages {
            let address = format!("/search/{address}");
            let (answer, was_kept) = cached.get(&address).await;
            assert_eq!(answer, shop.get(None, &address).await, "{name}");
            if !was_kept {
                made.push(name);
            }
        }
        made
    };
    assert_eq!(made().await.len(), pages.len());
    assert_eq!(made().await.len(), 0);
    let of_the_pan = [
        "kitchen",
        "kitchen by price",
        "kitchen, free",
        "kitchen, filters",
        "all by price",
    ];
    shop.price(1, "PAN", Some("21")).await;
    assert_eq!(made().await, of_the_pan);
    // It does not count, so nobody sees a difference.
    let many = shop.price_list(1, (Some(SystemTime::now()), None)).await;
    shop.in_list(many, "PAN", 10, Some("5")).await;
    shop.in_list(many, "PAN", 1, Some("30")).await;
    assert_eq!(made().await.len(), 0);
    // The pages must know when it begins, although they are the same until then.
    let later = SystemTime::now() + HOUR;
    let later = shop.price_list(1, (Some(later), None)).await;
    shop.in_list(later, "PAN", 1, Some("5")).await;
    assert_eq!(made().await, of_the_pan);
}

/// The price of the product stays the same, but a filter finds the new one.
#[sqlx::test]
async fn a_sale_of_a_dearer_variant_begins_by_itself(db: PgPool) {
    let shop = open_shop(&db).await;
    let mug = json!({"name": "Mug", "options": [{"name": "Size", "values": ["S", "L"]}],
        "variants": [{"sku": "S", "values": {"Size": "S"}}, {"sku": "L", "values": {"Size": "L"}}]});
    active(&shop, mug).await;
    shop.price(1, "S", Some("9")).await;
    shop.price(1, "L", Some("20")).await;
    let mut indexer = ready(&shop).await;
    let cached = shop.cached().await;
    let begins = SystemTime::now() + PREPARING;
    let sale = shop.price_list(1, (Some(begins), None)).await;
    shop.in_list(sale, "L", 1, Some("15")).await;
    work(&mut indexer).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let (list, filters) = ("products?channel=web&price=14..16", "filters?channel=web");
    assert_eq!(read(&cached, list).await, "");
    assert_eq!(read(&cached, filters).await, "9.00 to 20.00");
    until(begins + Duration::from_secs(1)).await;
    assert_eq!(read(&cached, list).await, "Mug 9.00");
    assert_eq!(read(&cached, filters).await, "9.00 to 15.00");
}

/// A list only shows the lowest price, and if another one is higher. So only a filter or the numbers need the rest.
#[sqlx::test]
async fn the_price_in_the_middle_changes(db: PgPool) {
    let shop = open_shop(&db).await;
    let sizes = ["S", "M", "L"];
    let variants = sizes.map(|size| json!({"sku": size, "values": {"Size": size}}));
    let mug = json!({"name": "Mug", "options": [{"name": "Size", "values": sizes}],
        "variants": variants});
    active(&shop, mug).await;
    for (size, price) in [("S", "9"), ("M", "20"), ("L", "30")] {
        shop.price(1, size, Some(price)).await;
    }
    let mut indexer = ready(&shop).await;
    let cached = shop.cached().await;
    let (list, by_price) = ("products?channel=web", "products?channel=web&price=14..16");
    assert_eq!(read(&cached, list).await, "Mug 9.00");
    assert_eq!(read(&cached, by_price).await, "");
    shop.price(1, "M", Some("15")).await;
    work(&mut indexer).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let (_, was_kept) = cached.get(&format!("/search/{list}")).await;
    assert!(was_kept);
    assert_eq!(read(&cached, by_price).await, "Mug 9.00");

    // The lowest and the highest price stay, but the kept page must end.
    let begins = SystemTime::now() + PREPARING;
    let sale = shop.price_list(1, (Some(begins), None)).await;
    shop.in_list(sale, "M", 1, Some("12")).await;
    work(&mut indexer).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(read(&cached, by_price).await, "Mug 9.00");
    until(begins + Duration::from_secs(1)).await;
    assert_eq!(read(&cached, by_price).await, "");
}
