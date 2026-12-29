//! The currency of a market can change until something has a price. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::EditMarket;
use ecomminux_kernel::command::CommandError;
use pricing::api::SetBasePrices;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, euro, in_hours, shop};

async fn change(shop: &Shop, version: &str, currency: &str) -> Result<(), String> {
    let edit = json!({"id": "1", "version": version, "currency": currency});
    match shop.run::<EditMarket>(edit).await {
        Ok(_) => Ok(()),
        Err(CommandError::Invalid(problems)) => {
            let one = problems.iter().next().unwrap();
            Err(format!("{} {}", one.field, one.code))
        }
        Err(error) => panic!("{error:?}"),
    }
}

#[sqlx::test]
async fn it_changes_until_the_first_price(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["MUG"]).await;
    change(&shop, "1", "CHF").await.unwrap();
    // The old one does not count any more.
    let (status, _) = shop
        .set("1", json!([{"variant": ids[0], "price": euro("5")}]))
        .await;
    assert_eq!(status, 422);
    let franc = json!({"amount": "5", "currency": "CHF"});
    shop.base(&ids[0], franc).await;

    let in_use = Err("currency in_use".to_owned());
    assert_eq!(change(&shop, "2", "EUR").await, in_use);
    // The former price is still shown with a discount.
    shop.base(&ids[0], Value::Null).await;
    assert_eq!(change(&shop, "2", "EUR").await, in_use);
    // The same currency is no change.
    change(&shop, "2", "CHF").await.unwrap();
    // The other market has no price.
    let japan = json!({"id": "2", "version": "1", "currency": "USD"});
    shop.run::<EditMarket>(japan).await.unwrap();
}

#[sqlx::test]
async fn a_price_that_only_a_list_has_counts_too(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["MUG"]).await;
    let list = shop.list(Some(&in_hours(1)), None).await;
    change(&shop, "1", "CHF").await.unwrap();
    change(&shop, "2", "EUR").await.unwrap();
    shop.in_list(&list, &ids[0], 1, euro("4")).await;
    let in_use = Err("currency in_use".to_owned());
    assert_eq!(change(&shop, "3", "CHF").await, in_use);
}

/// Somebody saves the first price while the currency changes. Only one of them can win.
#[sqlx::test]
async fn no_price_is_left_in_the_old_currency(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["MUG"]).await;
    let mut wins = [0; 2];
    for round in 0..60_u64 {
        let sql = "TRUNCATE pricing.base_price, pricing.past_price;
            UPDATE catalog.market SET currency = 'EUR', version = 1 WHERE id = 1";
        sqlx::raw_sql(sql).execute(&db).await.unwrap();
        let price = async {
            let wait = std::time::Duration::from_micros(round % 20 * 250);
            tokio::time::sleep(wait).await;
            let prices = json!([{"variant": ids[0], "price": euro("5")}]);
            let prices = json!({"market": "1", "prices": prices});
            shop.run::<SetBasePrices>(prices).await.is_ok()
        };
        let (is_saved, changed) = tokio::join!(price, change(&shop, "1", "CHF"));
        assert_ne!(is_saved, changed.is_ok(), "round {round}");
        wins[usize::from(is_saved)] += 1;
        let wrong =
            "SELECT count(*) FROM pricing.base_price p JOIN catalog.market m ON m.id = p.market_id
             WHERE p.currency <> m.currency";
        assert_eq!(shop.number(wrong).await, 0, "round {round}");
    }
    println!(
        "the change won {} times, and the price {}",
        wins[0], wins[1]
    );
}
