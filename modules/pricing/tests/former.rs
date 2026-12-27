//! The former price of a sale. Written from the spec, before the code. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use serde_json::Value;
use sqlx::postgres::PgPool;
use support::{Shop, euro, in_hours, shop};

/// A mug for EUR 9.00 for a year.
async fn mug(shop: &Shop) -> String {
    let (_, ids) = shop.product(&["MUG"]).await;
    shop.base(&ids[0], euro("9")).await;
    shop.wait("365 days").await;
    ids[0].clone()
}

/// A sale that begins now. Gives the ID of the list.
async fn sale(shop: &Shop, mug: &str, price: &str) -> String {
    let list = shop.list(Some(&in_hours(-1)), None).await;
    shop.in_list(&list, mug, 1, euro(price)).await;
    list
}

#[sqlx::test]
async fn the_price_before_the_sale(db: PgPool) {
    let shop = shop(&db).await;
    let mug = mug(&shop).await;
    sale(&shop, &mug, "7").await;
    assert_eq!(shop.price(&mug, "").await, "7.00 list 1 former 9.00");
    // It stays, however long the sale is.
    shop.wait("50 days").await;
    assert_eq!(shop.price(&mug, "").await, "7.00 list 1 former 9.00");
    // Another base price during the sale is not from before it.
    shop.base(&mug, euro("8")).await;
    assert_eq!(shop.price(&mug, "").await, "7.00 list 1 former 9.00");
    shop.base(&mug, Value::Null).await;
    assert_eq!(shop.price(&mug, "").await, "7.00 list 1 former 9.00");
}

#[sqlx::test]
async fn a_raised_price_does_not_count_before_30_days(db: PgPool) {
    let shop = shop(&db).await;
    for (days, former) in [(10, "8.00"), (29, "8.00"), (31, "9.50")] {
        let (_, ids) = shop.product(&[&format!("MUG{days}")]).await;
        shop.base(&ids[0], euro("8")).await;
        shop.wait("100 days").await;
        shop.base(&ids[0], euro("9.5")).await;
        shop.wait(&format!("{days} days")).await;
        let list = sale(&shop, &ids[0], "7").await;
        let expected = format!("7.00 list {list} former {former}");
        assert_eq!(shop.price(&ids[0], "").await, expected);
    }
}

#[sqlx::test]
async fn an_earlier_sale_counts_for_30_days(db: PgPool) {
    let shop = shop(&db).await;
    let mug = mug(&shop).await;
    let first = shop.list(Some(&in_hours(-1)), Some(&in_hours(48))).await;
    shop.in_list(&first, &mug, 1, euro("7.50")).await;
    shop.wait("22 days").await;
    let soon = shop.list(Some(&in_hours(1)), Some(&in_hours(2))).await;
    shop.in_list(&soon, &mug, 1, euro("7")).await;
    let later = shop.list(Some(&in_hours(24 * 20)), None).await;
    shop.in_list(&later, &mug, 1, euro("6")).await;
    let at = |hours: i64| format!("at={}", in_hours(hours));
    // The list has not been changed, and nothing was written at its end.
    assert_eq!(
        shop.price(&mug, &at(24 * 20 + 1)).await,
        "6.00 list 3 former 7.00"
    );
    shop.wait("90 minutes").await;
    assert_eq!(shop.price(&mug, "").await, "7.00 list 2 former 7.50");
    // Taking the prices of the old sale away does not change what was.
    shop.in_list(&first, &mug, 1, Value::Null).await;
    assert_eq!(shop.price(&mug, "").await, "7.00 list 2 former 7.50");
    // The same list again, for another period.
    let answer = shop.plan(&soon, Some(&in_hours(24 * 40)), None).await;
    assert_eq!(answer.0, 200);
    assert_eq!(
        shop.price(&mug, &at(24 * 20 + 1)).await,
        "6.00 list 3 former 7.00"
    );
}

#[sqlx::test]
async fn no_former_price(db: PgPool) {
    let shop = shop(&db).await;
    let mug = mug(&shop).await;
    // From two pieces on, it is not a reduction for everybody.
    let list = shop.list(Some(&in_hours(-1)), None).await;
    shop.in_list(&list, &mug, 2, euro("5")).await;
    assert_eq!(shop.price(&mug, "quantity=2").await, "5.00 list 1");
    // Neither do such prices count for a sale.
    shop.wait("5 days").await;
    sale(&shop, &mug, "7").await;
    assert_eq!(shop.price(&mug, "").await, "7.00 list 2 former 9.00");
    // It was cheaper 5 days ago.
    shop.wait("60 days").await;
    let (_, ids) = shop.product(&["CUP"]).await;
    shop.base(&ids[0], euro("6")).await;
    shop.wait("1 day").await;
    shop.base(&ids[0], euro("9")).await;
    shop.wait("5 days").await;
    let list = sale(&shop, &ids[0], "7").await;
    assert_eq!(shop.price(&ids[0], "").await, format!("7.00 list {list}"));
    // A new product has no past.
    let (_, ids) = shop.product(&["NEW"]).await;
    shop.in_list(&list, &ids[0], 1, euro("7")).await;
    assert_eq!(shop.price(&ids[0], "").await, format!("7.00 list {list}"));
}

#[sqlx::test]
async fn a_change_during_the_sale(db: PgPool) {
    let shop = shop(&db).await;
    let mug = mug(&shop).await;
    let list = shop.list(Some(&in_hours(-1)), Some(&in_hours(240))).await;
    shop.wait("2 days").await;
    // Later than the list.
    shop.in_list(&list, &mug, 1, euro("7")).await;
    shop.wait("3 days").await;
    assert_eq!(shop.price(&mug, "").await, "7.00 list 1 former 9.00");
    // Another end does not begin the sale again.
    let start = shop.start_of(&list).await;
    let end = in_hours(24 * 90);
    assert_eq!(shop.plan(&list, Some(&start), Some(&end)).await.0, 200);
    assert_eq!(shop.price(&mug, "").await, "7.00 list 1 former 9.00");
    // A price for ten pieces has nothing to do with it.
    let past = "SELECT count(*) FROM pricing.past_price";
    let before = shop.number(past).await;
    shop.in_list(&list, &mug, 10, euro("6")).await;
    assert_eq!(shop.number(past).await, before);
    assert_eq!(shop.price(&mug, "").await, "7.00 list 1 former 9.00");
    // It gets cheaper once more.
    shop.in_list(&list, &mug, 1, euro("6.50")).await;
    assert_eq!(shop.price(&mug, "").await, "6.50 list 1 former 7.00");
    shop.wait("40 days").await;
    shop.in_list(&list, &mug, 1, euro("6")).await;
    assert_eq!(shop.price(&mug, "").await, "6.00 list 1 former 6.50");
}

/// The law is about the shopper of one market.
#[sqlx::test]
async fn prices_of_other_markets_and_variants_do_not_count(db: PgPool) {
    let shop = shop(&db).await;
    let mug = mug(&shop).await;
    let japan = serde_json::json!([{"variant": mug, "price": support::yen("1")}]);
    assert_eq!(shop.set("2", japan).await.0, 200);
    let (_, ids) = shop.product(&["CUP"]).await;
    shop.base(&ids[0], euro("1")).await;
    let list = serde_json::json!({"market": "2", "name": "Japan", "starts_at": in_hours(-1)});
    shop.change("POST", "/price-lists", list).await;
    shop.in_list("1", &mug, 1, support::yen("2")).await;
    shop.wait("5 days").await;
    shop.in_list("1", &mug, 1, support::yen("3")).await;
    shop.wait("5 days").await;
    sale(&shop, &mug, "7").await;
    assert_eq!(shop.price(&mug, "").await, "7.00 list 2 former 9.00");
}

/// Nobody has changed the first list after its end, so its time is still in the list itself.
#[sqlx::test]
async fn a_sale_that_ended_counts_for_720_hours(db: PgPool) {
    let shop = shop(&db).await;
    for (hours, former) in [(710, "7.50"), (730, "9.00")] {
        let (_, ids) = shop.product(&[&format!("MUG{hours}")]).await;
        shop.base(&ids[0], euro("9")).await;
        shop.wait("100 days").await;
        let first = shop.list(Some(&in_hours(-1)), Some(&in_hours(1))).await;
        shop.in_list(&first, &ids[0], 1, euro("7.50")).await;
        shop.wait(&format!("{} hours", hours + 1)).await;
        let list = sale(&shop, &ids[0], "7").await;
        let expected = format!("7.00 list {list} former {former}");
        assert_eq!(shop.price(&ids[0], "").await, expected);
    }
}

/// Buyers paid the sale price until somebody ended the sale, whatever end was written then.
#[sqlx::test]
async fn a_sale_that_was_ended_too_late(db: PgPool) {
    let shop = shop(&db).await;
    let mug = mug(&shop).await;
    let first = sale(&shop, &mug, "7").await;
    shop.wait("10 days").await;
    let start = shop.start_of(&first).await;
    let end = in_hours(-24 * 5);
    assert_eq!(shop.plan(&first, Some(&start), Some(&end)).await.0, 200);
    shop.wait("27 days").await;
    sale(&shop, &mug, "6").await;
    assert_eq!(shop.price(&mug, "").await, "6.00 list 2 former 7.00");
}

/// Prices that nobody could buy for are not former prices.
#[sqlx::test]
async fn drafts_never_counted(db: PgPool) {
    let shop = shop(&db).await;
    let mug = mug(&shop).await;
    let draft = shop.list(None, None).await;
    shop.in_list(&draft, &mug, 1, euro("5")).await;
    shop.wait("50 days").await;
    sale(&shop, &mug, "7").await;
    assert_eq!(shop.price(&mug, "").await, "7.00 list 2 former 9.00");
    shop.wait("5 days").await;
    // It begins now, and not when somebody says that it did. Then it is a draft again.
    let start = in_hours(-24 * 40);
    assert_eq!(shop.plan(&draft, Some(&start), None).await.0, 200);
    assert_eq!(shop.price(&mug, "").await, "5.00 list 1 former 7.00");
    assert_eq!(shop.plan(&draft, None, None).await.0, 200);
    assert_eq!(shop.price(&mug, "").await, "7.00 list 2 former 9.00");
}

#[sqlx::test]
async fn another_name_changes_no_price(db: PgPool) {
    let shop = shop(&db).await;
    let mug = mug(&shop).await;
    let list = sale(&shop, &mug, "7").await;
    shop.wait("40 days").await;
    let start = shop.start_of(&list).await;
    let edit = serde_json::json!({"version": "1", "name": "Winter", "starts_at": start});
    let address = format!("/price-lists/{list}");
    let (status, saved) = shop.change("PUT", &address, edit).await;
    assert_eq!((status, &saved["version"]), (200, &"2".into()));
    let (_, lists) = shop.get("/price-lists").await;
    assert_eq!(lists["items"][0]["name"], "Winter");
    assert_eq!(shop.price(&mug, "").await, "7.00 list 1 former 9.00");
}
