//! The price of a line with its reasons, and the rules of other modules. Written from the spec, before the code. Needs
//! PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::money::{Currency, UnitPrice};
use pricing::api::current_prices;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{
    FIVE_CENTS, Rule, Shop, TEN_PERCENT, euro, in_hours, mistake, mistakes, shop, shop_with,
};

/// Such as `8.00 x 10 = 80.00: base_price 9.00, list 1 from 10 8.00`.
async fn line(shop: &Shop, variant: &str, quantity: u32) -> String {
    let address = format!("/markets/1/variants/{variant}/price?quantity={quantity}");
    let (status, answer) = shop.get(&address).await;
    assert_eq!(status, 200, "{answer}");
    let amount = |value: &Value| value["amount"].as_str().unwrap().to_owned();
    let reasons = answer["reasons"].as_array().unwrap();
    if answer["price"].is_null() {
        assert!(answer["total"].is_null() && reasons.is_empty(), "{answer}");
        return "none".to_owned();
    }
    assert_eq!(reasons.last().unwrap()["price"], answer["price"]);
    let reasons = reasons.iter().map(|reason| {
        let price = amount(&reason["price"]);
        match reason["kind"].as_str().unwrap() {
            "price_list" => {
                let list = reason["list"].as_str().unwrap();
                format!("list {list} from {} {price}", reason["quantity"])
            }
            "rule" => format!("{} {price}", reason["code"].as_str().unwrap()),
            kind => format!("{kind} {price}"),
        }
    });
    let reasons: Vec<_> = reasons.collect();
    let (price, total) = (amount(&answer["price"]), amount(&answer["total"]));
    format!("{price} x {quantity} = {total}: {}", reasons.join(", "))
}

// Story 1

#[sqlx::test]
async fn a_price_has_its_reasons(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["MUG", "PAN", "SPOON"]).await;
    shop.base(&ids[0], euro("9")).await;
    let list = shop.list(Some(&in_hours(-1)), None).await;
    shop.in_list(&list, &ids[0], 10, euro("8")).await;
    shop.in_list(&list, &ids[1], 1, euro("20")).await;
    let nine = line(&shop, &ids[0], 9).await;
    assert_eq!(nine, "9.00 x 9 = 81.00: base_price 9.00");
    let ten = line(&shop, &ids[0], 10).await;
    assert_eq!(
        ten,
        "8.00 x 10 = 80.00: base_price 9.00, list 1 from 10 8.00"
    );
    // Without a base price, and without any.
    let pan = line(&shop, &ids[1], 1).await;
    assert_eq!(pan, "20.00 x 1 = 20.00: list 1 from 1 20.00");
    assert_eq!(line(&shop, &ids[2], 1).await, "none");
    // A list that is dearer is no reason.
    shop.in_list(&list, &ids[0], 1, euro("12")).await;
    assert_eq!(line(&shop, &ids[0], 9).await, nine);

    let variant: i64 = ids[0].parse().unwrap();
    let asked = [(variant, 10), (variant, 9)];
    let first = current_prices(&shop.database, 1, None, &asked, None).await;
    let first = serde_json::to_string(&first.unwrap()).unwrap();
    for _ in 0..10 {
        let again = current_prices(&shop.database, 1, None, &asked, None).await;
        assert_eq!(serde_json::to_string(&again.unwrap()).unwrap(), first);
    }
}

#[sqlx::test]
async fn only_the_total_is_rounded(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["SCREW", "SHIP", "GIFT"]).await;
    shop.base(&ids[0], euro("0.0125")).await;
    shop.base(&ids[1], euro("1000000000000")).await;
    shop.base(&ids[2], euro("0")).await;
    for (quantity, total) in [(1, "0.01"), (2, "0.03"), (3, "0.04"), (1000, "12.50")] {
        let expected = format!("0.0125 x {quantity} = {total}: base_price 0.0125");
        assert_eq!(line(&shop, &ids[0], quantity).await, expected);
    }
    let gift = line(&shop, &ids[2], 3).await;
    assert_eq!(gift, "0.00 x 3 = 0.00: base_price 0.00");
    let address = format!("/markets/1/variants/{}/price?quantity=1000000", ids[1]);
    let (status, answer) = shop.get(&address).await;
    assert_eq!(status, 422, "{answer}");
    assert_eq!(mistakes(&answer), [mistake("quantity", "too_large")]);
}

// Story 2

#[sqlx::test]
async fn rules_work_in_the_order_of_the_modules(db: PgPool) {
    let shop = shop_with(&db, vec![TEN_PERCENT, FIVE_CENTS]).await;
    let (_, ids) = shop.product(&["MUG", "PAN"]).await;
    shop.base(&ids[0], euro("9.99")).await;
    let one = line(&shop, &ids[0], 1).await;
    assert_eq!(
        one,
        "10.00 x 1 = 10.00: base_price 9.99, swiss.five_cents 10.00"
    );
    let ten = line(&shop, &ids[0], 10).await;
    assert_eq!(
        ten,
        "9.00 x 10 = 90.00: base_price 9.99, wholesale.ten_percent 8.991, swiss.five_cents 9.00"
    );
    // It changes nothing here, so it is no reason. And no rule makes a price out of nothing.
    shop.base(&ids[0], euro("9.95")).await;
    let same = line(&shop, &ids[0], 1).await;
    assert_eq!(same, "9.95 x 1 = 9.95: base_price 9.95");
    assert_eq!(line(&shop, &ids[1], 1).await, "none");
}

#[sqlx::test]
async fn in_the_other_order(db: PgPool) {
    let shop = shop_with(&db, vec![FIVE_CENTS, TEN_PERCENT]).await;
    let (_, ids) = shop.product(&["MUG"]).await;
    shop.base(&ids[0], euro("9.93")).await;
    let ten = line(&shop, &ids[0], 10).await;
    assert_eq!(
        ten,
        "8.955 x 10 = 89.55: base_price 9.93, swiss.five_cents 9.95, wholesale.ten_percent 8.955"
    );
}

/// FR-007.
#[sqlx::test]
async fn the_former_price_has_the_same_rules(db: PgPool) {
    let shop = shop_with(&db, vec![FIVE_CENTS]).await;
    let (_, ids) = shop.product(&["MUG", "PAN"]).await;
    shop.base(&ids[0], euro("9.99")).await;
    shop.base(&ids[1], euro("9.99")).await;
    shop.wait("10 days").await;
    let sale = shop.list(Some(&in_hours(-1)), None).await;
    shop.in_list(&sale, &ids[0], 1, euro("7.01")).await;
    // After the rule it is the same price, so nothing is reduced.
    shop.in_list(&sale, &ids[1], 1, euro("9.98")).await;
    assert_eq!(shop.price(&ids[0], "").await, "7.00 list 1 former 10.00");
    assert_eq!(shop.price(&ids[1], "").await, "10.00 list 1");
}

#[sqlx::test]
async fn a_wrong_rule_stops_the_calculation(db: PgPool) {
    fn price(micros: i64, code: &str) -> UnitPrice {
        let currency = Currency::all().find(|currency| currency.code() == code);
        UnitPrice::from_micros(micros, currency.unwrap())
    }
    // What it does depends on the quantity.
    let rule = Rule("wrong", |context, calculated| match context.quantity {
        1 => Ok(calculated.change(price(-1, "EUR"), "wrong.negative")),
        2 => Ok(calculated.change(price(5_000_000, "USD"), "wrong.currency")),
        3 => Ok(calculated.change(price(1_000_000_000_000_000_001, "EUR"), "wrong.large")),
        4 => Err(CommandError::internal("on purpose")),
        5 => panic!("on purpose"),
        6 => Ok(calculated.change(price(0, "EUR"), "wrong.free")),
        _ => Ok(calculated.change(price(1_000_000_000_000_000_000, "EUR"), "wrong.most")),
    });
    let shop = shop_with(&db, vec![rule]).await;
    let (_, ids) = shop.product(&["MUG", "PAN"]).await;
    shop.base(&ids[0], euro("9")).await;
    for quantity in 1..=5 {
        let address = format!("/markets/1/variants/{}/price?quantity={quantity}", ids[0]);
        let (status, answer) = shop.get(&address).await;
        assert_eq!(status, 500, "{quantity}: {answer}");
        assert!(!answer.to_string().contains("wrong"), "{answer}");
        // One wrong price is enough, also beside others.
        let ids = [ids[1].parse().unwrap(), ids[0].parse().unwrap()];
        let asked = ids.map(|id| (id, quantity));
        let found = current_prices(&shop.database, 1, None, &asked, None).await;
        assert!(matches!(found, Err(CommandError::Internal(_))), "{found:?}");
    }
    let free = line(&shop, &ids[0], 6).await;
    assert_eq!(free, "0.00 x 6 = 0.00: base_price 9.00, wrong.free 0.00");
    assert!(
        line(&shop, &ids[0], 7)
            .await
            .starts_with("1000000000000.00 ")
    );
}

/// The exact answer of the contract.
#[sqlx::test]
async fn the_answer_is_as_in_the_contract(db: PgPool) {
    let shop = shop_with(&db, vec![FIVE_CENTS]).await;
    let (_, ids) = shop.product(&["MUG"]).await;
    shop.base(&ids[0], euro("9")).await;
    for _ in 0..3 {
        shop.list(Some(&in_hours(-1)), None).await;
    }
    shop.in_list("3", &ids[0], 10, euro("7.99")).await;
    let address = format!("/markets/1/variants/{}/price?quantity=10", ids[0]);
    let (_, answer) = shop.get(&address).await;
    let expected = json!({
        "price": euro("8.00"), "total": euro("80.00"), "list": "3", "former": null,
        "reasons": [
            {"kind": "base_price", "price": euro("9.00")},
            {"kind": "price_list", "list": "3", "quantity": 10, "price": euro("7.99")},
            {"kind": "rule", "code": "swiss.five_cents", "price": euro("8.00")},
        ],
    });
    assert_eq!(answer, expected);
}
