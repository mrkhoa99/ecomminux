//! Products in categories. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{AddCategory, PlaceProducts};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, field, number, problems, shop};

async fn category(shop: &Shop, name: &str, parent: Option<i64>) -> i64 {
    let json = json!({"name": name, "parent": parent.map(|id| id.to_string())});
    shop.run::<AddCategory>(json).await.unwrap().id
}

/// Adds products with the IDs from 1.
async fn products(db: &PgPool, count: i64) {
    let sql = "INSERT INTO catalog.product (name, description, state)
               SELECT 'P' || n, '', 'active' FROM generate_series(1, $1) n";
    sqlx::query(sql).bind(count).execute(db).await.unwrap();
}

fn ids(list: &[i64]) -> Value {
    list.iter().map(ToString::to_string).collect()
}

async fn place(shop: &Shop, id: i64, mut json: Value) -> Result<(), Vec<(String, &'static str)>> {
    json["id"] = json!(id.to_string());
    match shop.run::<PlaceProducts>(json).await {
        Ok(_) => Ok(()),
        error => Err(problems(error)),
    }
}

async fn list(shop: &Shop, id: i64, query: &str) -> Vec<i64> {
    let (mut list, mut after) = (Vec::new(), String::new());
    loop {
        let page = shop
            .get(&format!("/categories/{id}/products?{query}{after}"))
            .await;
        list.extend(
            page["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| number(&item["id"])),
        );
        let Some(next) = page["next"].as_str() else {
            return list;
        };
        after = format!("&after={next}");
    }
}

#[sqlx::test]
async fn each_category_has_its_own_order(db: PgPool) {
    let shop = shop(&db).await;
    products(&db, 5).await;
    let [shirts, sale] = [
        category(&shop, "T-shirts", None).await,
        category(&shop, "Sale", None).await,
    ];
    place(&shop, shirts, json!({"put": ids(&[3, 1, 2])}))
        .await
        .unwrap();
    place(&shop, sale, json!({"put": ids(&[2, 3])}))
        .await
        .unwrap();
    assert_eq!(list(&shop, shirts, "").await, [3, 1, 2]);
    assert_eq!(list(&shop, shirts, "limit=1").await, [3, 1, 2]);
    // New ones come last, and the others stay.
    place(&shop, shirts, json!({"put": ids(&[4, 3])}))
        .await
        .unwrap();
    assert_eq!(list(&shop, shirts, "").await, [3, 1, 2, 4]);
    place(
        &shop,
        shirts,
        json!({"put": ids(&[2]), "position": "first"}),
    )
    .await
    .unwrap();
    assert_eq!(list(&shop, shirts, "").await, [2, 3, 1, 4]);
    place(&shop, shirts, json!({"put": ids(&[5, 2]), "after": "3"}))
        .await
        .unwrap();
    assert_eq!(list(&shop, shirts, "").await, [3, 5, 2, 1, 4]);
    place(
        &shop,
        shirts,
        json!({"put": ids(&[3]), "position": "last", "remove": ids(&[1])}),
    )
    .await
    .unwrap();
    assert_eq!(list(&shop, shirts, "").await, [5, 2, 4, 3]);
    assert_eq!(list(&shop, sale, "").await, [2, 3]);

    let version = shop.version(2).await;
    let shown = shop.get("/products/2/categories").await;
    let names: Vec<_> = shown["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].clone())
        .collect();
    assert_eq!(
        (names, version),
        (vec![json!("T-shirts"), json!("Sale")], 1)
    );
    // Nothing changes, so there is nothing to follow.
    let before = shop.changes_of("catalog.category", shirts).await;
    for nothing in [
        json!({"put": ids(&[2, 5])}),
        json!({"remove": ids(&[1, 99])}),
        json!({}),
    ] {
        place(&shop, shirts, nothing).await.unwrap();
    }
    assert_eq!(shop.changes_of("catalog.category", shirts).await, before);
    assert_eq!(list(&shop, shirts, "").await, [5, 2, 4, 3]);
}

#[sqlx::test]
async fn wrong_products_change_nothing(db: PgPool) {
    let shop = shop(&db).await;
    products(&db, 1001).await;
    let id = category(&shop, "C", None).await;
    place(&shop, id, json!({"put": ids(&[1, 2, 3])}))
        .await
        .unwrap();
    for (wrong, expected) in [
        (
            json!({"put": ids(&[4, 9999, 4])}),
            vec![field("put[1]", "unknown"), field("put[2]", "repeated")],
        ),
        (
            json!({"put": ids(&[4]), "remove": ids(&[4])}),
            vec![field("remove[0]", "repeated")],
        ),
        (
            json!({"put": ids(&[4]), "after": "5"}),
            vec![field("after", "unknown")],
        ),
        (
            json!({"put": ids(&[2]), "after": "2"}),
            vec![field("after", "unknown")],
        ),
        (
            json!({"put": ids(&[4]), "after": "1", "remove": ids(&[1])}),
            vec![field("after", "unknown")],
        ),
        (
            json!({"put": ids(&[4]), "after": "1", "position": "last"}),
            vec![field("after", "invalid")],
        ),
        (
            json!({"remove": ids(&[1]), "position": "last"}),
            vec![field("put", "required")],
        ),
        (
            json!({"put": ids(&(1..=1001).collect::<Vec<_>>())}),
            vec![field("put", "too_many")],
        ),
    ] {
        assert_eq!(place(&shop, id, wrong).await, Err(expected));
    }
    assert_eq!(list(&shop, id, "").await, [1, 2, 3]);
    let most: Vec<_> = (1..=1000).rev().collect();
    place(&shop, id, json!({"put": ids(&most), "position": "first"}))
        .await
        .unwrap();
    assert_eq!(list(&shop, id, "limit=100").await, most);
}

#[sqlx::test]
async fn a_branch_lists_each_product_once(db: PgPool) {
    let shop = shop(&db).await;
    products(&db, 6).await;
    let men = category(&shop, "Men", None).await;
    let shirts = category(&shop, "Shirts", Some(men)).await;
    let polo = category(&shop, "Polo", Some(shirts)).await;
    let women = category(&shop, "Women", None).await;
    for (id, put) in [
        (men, [3, 1]),
        (shirts, [5, 3]),
        (polo, [4, 1]),
        (women, [6, 1]),
    ] {
        place(&shop, id, json!({"put": ids(&put)})).await.unwrap();
    }
    assert_eq!(list(&shop, men, "").await, [3, 1]);
    for query in ["inside=true", "inside=true&limit=2"] {
        assert_eq!(list(&shop, men, query).await, [1, 3, 4, 5]);
    }
    assert_eq!(list(&shop, polo, "inside=true").await, [1, 4]);
    // An archived product keeps its places.
    shop.set_state(3, "archived").await.unwrap();
    assert_eq!(list(&shop, shirts, "").await, [5]);
    assert_eq!(list(&shop, shirts, "archived=true").await, [5, 3]);
    assert_eq!(list(&shop, men, "inside=true").await, [1, 4, 5]);
    assert_eq!(
        list(&shop, men, "inside=true&archived=true").await,
        [1, 3, 4, 5]
    );
    shop.set_state(3, "draft").await.unwrap();
    assert_eq!(list(&shop, men, "").await, [3, 1]);
}

#[sqlx::test]
async fn a_full_space_is_made_free_again(db: PgPool) {
    let shop = shop(&db).await;
    products(&db, 3200).await;
    let id = category(&shop, "C", None).await;
    let mut expected: Vec<i64> = (1..=3000).collect();
    for part in expected.chunks(1000) {
        place(&shop, id, json!({"put": ids(part)})).await.unwrap();
    }
    // One at a time to the same spot, more often than numbers fit between two places.
    for product in 3001..=3100 {
        place(&shop, id, json!({"put": ids(&[product]), "after": "5"}))
            .await
            .unwrap();
        expected.insert(5, product);
    }
    assert_eq!(list(&shop, id, "limit=100").await, expected);
    // No room at all: all products are directly next to each other, first in the middle, then at both
    // ends of what a number can be.
    for (number, start) in [
        (3101, "0"),
        (3102, "9223372036854775807 - 3101"),
        (3103, "-9223372036854775808"),
    ] {
        let sql = format!(
            "UPDATE catalog.category_product c SET place = {start} + n.n - 1
             FROM (SELECT product_id, row_number() OVER (ORDER BY place) n
                   FROM catalog.category_product) n WHERE n.product_id = c.product_id"
        );
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&db)
            .await
            .unwrap();
        let (target, index) = match number {
            3101 => (
                json!({"after": "100"}),
                expected.iter().position(|p| *p == 100).unwrap() + 1,
            ),
            3102 => (json!({"position": "last"}), expected.len()),
            _ => (json!({"position": "first"}), 0),
        };
        let mut request = target;
        request["put"] = ids(&[number]);
        place(&shop, id, request).await.unwrap();
        expected.insert(index, number);
        assert_eq!(list(&shop, id, "limit=100").await, expected, "{number}");
    }
}
