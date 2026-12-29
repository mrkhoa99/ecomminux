//! Prices for a group of customers. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use axum::body::Body;
use axum::http::Request;
use catalog::api::{EditChannel, EditMarket};
use customer::api::{DeleteGroup, SetGroup};
use ecomminux_kernel::change::Change;
use pricing::api::{price_changes, price_offers};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Rule, Shop, TEST, euro, in_hours, mistakes, shop, shop_with};
use tower::ServiceExt;

/// A customer who is signed in. Gives the secret text.
async fn customer(shop: &Shop) -> String {
    let new = json!({"name": "Anna", "email": "anna@example.com", "password": "correct horse"});
    let request = Request::post("/v1/customer/accounts").header("Content-Type", "application/json");
    let request = request.header("Visitor", "a".repeat(64));
    let request = request.body(Body::from(new.to_string())).unwrap();
    let answer = shop.router.clone().oneshot(request).await.unwrap();
    let body = axum::body::to_bytes(answer.into_body(), 1 << 20).await;
    let answer: Value = serde_json::from_slice(&body.unwrap()).unwrap();
    answer["session"].as_str().unwrap().to_owned()
}

async fn move_to(shop: &Shop, group: i64) {
    let customers = vec![1];
    let put = SetGroup { group, customers };
    shop.database.execute(&TEST, &put).await.unwrap();
}

/// What a shopper sees for a variant, such as `7.00 former 9.00`.
async fn seen(shop: &Shop, who: Option<&str>, variant: &str) -> String {
    let address = format!("/channels/eu_web/prices?variants={variant}");
    let kind = "application/json";
    let (status, body) = shop.send(who, "GET", &address, kind, String::new()).await;
    assert_eq!(status, 200, "{body}");
    let answer: Value = serde_json::from_str(&body).unwrap();
    let price = &answer["prices"][0];
    let fields: Vec<_> = price.as_object().unwrap().keys().cloned().collect();
    assert_eq!(fields, ["former", "price", "total", "variant"]);
    let mut text = price["price"]["amount"]
        .as_str()
        .unwrap_or("none")
        .to_owned();
    if let Some(former) = price["former"]["amount"].as_str() {
        text += &format!(" former {former}");
    }
    text
}

#[sqlx::test]
async fn a_list_counts_only_for_its_group(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["A", "B"]).await;
    let (a, b) = (&*ids[0], &*ids[1]);
    shop.base(a, euro("9")).await;
    shop.wait("1000 hours").await;
    let start = in_hours(-1);
    let wholesale = shop.list_for(json!("2"), Some(&start), None).await;
    shop.in_list(&wholesale, a, 1, euro("7")).await;
    shop.in_list(&wholesale, a, 10, euro("5")).await;
    shop.in_list(&wholesale, b, 1, euro("3")).await;
    assert_eq!(shop.price(a, "").await, "9.00");
    assert_eq!(shop.price(a, "group=1").await, "9.00");
    assert_eq!(shop.price(a, "group=2").await, "7.00 list 1 former 9.00");
    assert_eq!(shop.price(a, "group=2&quantity=10").await, "5.00 list 1");
    // Nobody else can buy it.
    assert_eq!(shop.price(b, "").await, "none");
    assert_eq!(shop.price(b, "group=2").await, "3.00 list 1");
    // A sale for everybody that is lower, and later one that is not.
    let sale = shop.list(Some(&start), None).await;
    shop.in_list(&sale, a, 1, euro("6")).await;
    assert_eq!(shop.price(a, "group=2").await, "6.00 list 2 former 7.00");
    shop.in_list(&sale, a, 1, euro("8")).await;
    assert_eq!(shop.price(a, "group=2").await, "7.00 list 1 former 9.00");
}

#[sqlx::test]
async fn a_former_price_is_one_that_the_buyer_could_pay(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["A"]).await;
    let a = &*ids[0];
    shop.base(a, euro("9")).await;
    let start = in_hours(-1);
    let wholesale = shop.list_for(json!("2"), Some(&start), None).await;
    shop.in_list(&wholesale, a, 1, euro("7")).await;
    shop.wait("100 hours").await;
    // From now on, the 7.00 is in the past.
    assert_eq!(shop.plan(&wholesale, None, None).await.0, 200);
    shop.wait("100 hours").await;
    let sale = shop.list(Some(&start), None).await;
    shop.in_list(&sale, a, 1, euro("6")).await;
    assert_eq!(shop.price(a, "").await, "6.00 list 2 former 9.00");
    assert_eq!(shop.price(a, "group=3").await, "6.00 list 2 former 9.00");
    assert_eq!(shop.price(a, "group=2").await, "6.00 list 2 former 7.00");
}

#[sqlx::test]
async fn a_customer_sees_the_price_of_the_group(db: PgPool) {
    let shop = shop(&db).await;
    let open = json!({"id": "1", "version": "1", "open": true});
    shop.run::<EditMarket>(open).await.unwrap();
    let open = json!({"channel": "eu_web", "version": "1", "open": true});
    shop.run::<EditChannel>(open).await.unwrap();
    let (_, ids) = shop.product(&["A"]).await;
    let a = &*ids[0];
    shop.base(a, euro("9")).await;
    let start = in_hours(-1);
    let general = shop.list_for(json!("1"), Some(&start), None).await;
    shop.in_list(&general, a, 1, euro("8")).await;
    let wholesale = shop.list_for(json!("2"), Some(&start), None).await;
    shop.in_list(&wholesale, a, 1, euro("7")).await;
    let anna = customer(&shop).await;
    assert_eq!(seen(&shop, None, a).await, "9.00");
    assert_eq!(seen(&shop, Some(&anna), a).await, "8.00 former 9.00");
    move_to(&shop, 2).await;
    assert_eq!(seen(&shop, Some(&anna), a).await, "7.00 former 9.00");
    assert_eq!(seen(&shop, None, a).await, "9.00");
    // Staff are not customers.
    assert_eq!(seen(&shop, Some(&shop.key), a).await, "9.00");
    move_to(&shop, 3).await;
    assert_eq!(seen(&shop, Some(&anna), a).await, "9.00");
}

#[sqlx::test]
async fn staff_see_the_group_of_a_list(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["A"]).await;
    let new = json!({"market": "1", "name": "List", "group": "99"});
    let (status, answer) = shop.change("POST", "/price-lists", new).await;
    assert_eq!(status, 422);
    let expected = ("group".to_owned(), "unknown".to_owned());
    assert_eq!(mistakes(&answer), [expected]);
    shop.list(None, None).await;
    let vip = shop.list_for(json!("4"), Some(&in_hours(-1)), None).await;
    shop.in_list(&vip, &ids[0], 1, euro("7")).await;
    let lists = shop.get("/price-lists").await.1;
    let groups = lists["items"].as_array().unwrap().iter();
    let groups: Vec<_> = groups.map(|list| list["group"].clone()).collect();
    assert_eq!(groups, [Value::Null, json!("4")]);
    let price = |group| format!("/markets/1/variants/{}/price?group={group}", ids[0]);
    assert_eq!(shop.get(&price(4)).await.0, 200);
    assert_eq!(shop.get(&price(99)).await.0, 404);
    // Its list stays, and counts for nobody.
    let (id, version) = (4, ecomminux_kernel::command::Version::new(1));
    let delete = DeleteGroup { id, version };
    shop.database.execute(&TEST, &delete).await.unwrap();
    assert_eq!(shop.get(&price(4)).await.0, 404);
    assert_eq!(shop.price(&ids[0], "").await, "none");
}

/// The index has the prices for everybody.
#[sqlx::test]
async fn the_index_does_not_get_prices_of_groups(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["A"]).await;
    let id: i64 = ids[0].parse().unwrap();
    shop.base(&ids[0], euro("9")).await;
    let begin = in_hours(-1);
    let wholesale = shop.list_for(json!("2"), Some(&begin), None).await;
    shop.in_list(&wholesale, &ids[0], 1, euro("7")).await;
    let offers = price_offers(&db, &[id]).await.unwrap();
    let periods = offers.periods(shop.database.hooks()).unwrap();
    let own = &periods[&(id, 1)];
    assert_eq!((own.len(), own[0].price.unwrap().micros()), (1, 9_000_000));
    let changed = async |list: &str| {
        let change = Change {
            id: 1,
            saved_at: std::time::SystemTime::now(),
            kind: "pricing.price_list".to_owned(),
            record_id: list.parse().unwrap(),
            action: "period_changed".to_owned(),
        };
        price_changes(&db, &[change]).await.unwrap()
    };
    assert!(changed(&wholesale).await.is_empty());
    let sale = shop.list(Some(&begin), None).await;
    shop.in_list(&sale, &ids[0], 1, euro("8")).await;
    assert_eq!(changed(&sale).await, [id]);
}

#[sqlx::test]
async fn a_rule_knows_the_group(db: PgPool) {
    let vip = Rule("vip", |context, price| {
        if context.group != Some(4) {
            return Ok(price);
        }
        let half = price.price().micros() / 2;
        let half = ecomminux_kernel::money::UnitPrice::from_micros(half, context.currency);
        Ok(price.change(half, "vip.half"))
    });
    let shop = shop_with(&db, vec![vip]).await;
    let (_, ids) = shop.product(&["A"]).await;
    shop.base(&ids[0], euro("9")).await;
    assert_eq!(shop.price(&ids[0], "").await, "9.00");
    assert_eq!(shop.price(&ids[0], "group=4").await, "4.50");
}
