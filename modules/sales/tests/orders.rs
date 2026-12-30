//! Stories 1 and 2: an order is saved with everything. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{
    ANNA, BEN, ORDERS, body, euro, mistakes, place, placed, read_own, saved, shop, shop_with, with,
};

#[sqlx::test]
async fn an_order_is_saved_with_everything(db: PgPool) {
    let shop = shop(&db).await;
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    let book = shop.sold("BOOK", "10", json!({})).await;
    shop.promotion("Winter", "10", &["WINTER"], Some(5)).await;
    shop.put_in(ANNA, &shirt, 2).await;
    shop.put_in(ANNA, &book, 1).await;
    shop.put_in(BEN, &book, 1).await;
    shop.to_paris(ANNA).await;
    shop.choose(ANNA, "codes", json!({"codes": ["winter"]}))
        .await;
    let totals = shop.read(ANNA).await;
    assert_eq!(totals["total"], euro("68.00"));

    let more = json!({"email": " ada@example.com ", "company": "Example", "region": " ", "phone": "+33 1"});
    let (status, answer) = place(&shop, ANNA, with(body("68.00"), more)).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["id"], "1");
    let number = answer["number"].as_str().unwrap();
    assert_eq!(number.len(), 11, "{number}");

    let (status, mut order) = read_own(&shop, ANNA, number).await;
    assert_eq!(status, 200, "{order}");
    let created = order["created_at"].take();
    assert!(created.as_str().unwrap().starts_with("20"), "{created}");
    let local = order["created_at_local"].take();
    let same = local.as_str().unwrap().strip_suffix("+00:00").unwrap();
    assert!(created.as_str().unwrap().starts_with(same), "{local}");
    let line = |place: usize, quantity: u32, total: &str, discount: &str| {
        let own = &totals["lines"][place];
        assert_eq!(
            (&own["total"], &own["discount"]),
            (&euro(total), &euro(discount))
        );
        json!({
            "variant": own["variant"], "product": own["product"], "sku": own["sku"], "name": own["sku"], "options": {},
            "quantity": quantity, "total": own["total"], "discount": own["discount"], "tax": own["tax"],
        })
    };
    let expected = json!({
        "id": "1", "number": number, "state": "pending", "channel": "eu_web", "market": "1", "guest": 1, "customer": null,
        "lines": [line(0, 2, "60.00", "6.00"), line(1, 1, "10.00", "1.00")],
        "goods": euro("70.00"), "discount": euro("7.00"), "shipping": euro("5.00"), "tax": totals["tax"],
        "total": euro("68.00"), "prices_include_tax": true,
        "discounts": totals["discounts"], "taxes": totals["taxes"],
        "shipping_method": "standard", "shipping_name": "By standard",
        "address": {
            "name": "Ada Example", "company": "Example", "street": "1 Long Road", "city": "Paris", "region": null,
            "postcode": "75001", "country": "FR", "phone": "+33 1",
        },
        "email": "ada@example.com", "payment": "1", "created_at": null,
        "cancel_reason": null, "finished_at": null, "to_pay": null,
        "created_at_local": null, "finished_at_local": null, "time_zone": "UTC",
    });
    assert_eq!(order, expected);
    assert_eq!(
        order["discounts"],
        json!([{"name": "Winter", "code": "WINTER", "amount": euro("7.00")}])
    );

    let held = "SELECT concat_ws(' ', order_id, variant_id, quantity) FROM inventory.reservation ORDER BY variant_id";
    assert_eq!(
        shop.texts(held).await,
        [format!("1 {shirt} 2"), format!("1 {book} 1")]
    );
    let places = "SELECT place::text FROM sales.line ORDER BY 1";
    assert_eq!(shop.texts(places).await, ["0", "1"]);
    let used = "SELECT concat_ws(' ', order_id, coupon_id) FROM promotion.coupon_use";
    assert_eq!(shop.texts(used).await, ["1 1"]);
    let payment = "SELECT concat_ws(' ', purpose, market_id, provider, minor, currency, state) FROM payment.payment";
    assert_eq!(
        shop.texts(payment).await,
        ["sales.order/1 1 test 6800 EUR new"]
    );
    // The cart and the choices are empty now. Those of others are not.
    let after = shop.read(ANNA).await;
    assert_eq!(
        (&after["lines"], &after["address"], &after["codes"]),
        (&json!([]), &Value::Null, &json!([]))
    );
    assert_eq!(shop.read(BEN).await["lines"].as_array().unwrap().len(), 1);
    let log =
        "SELECT concat_ws(' ', record_id, action) FROM kernel.change WHERE kind = 'sales.order'";
    assert_eq!(shop.texts(log).await, ["1 created"]);
    // Names and addresses are in the order only.
    for table in ["change", "job", "request"] {
        let sql = format!(
            "SELECT count(*) FROM kernel.{table} t WHERE t::text ~* 'ada|long road|paris|approve'"
        );
        assert_eq!(shop.number(&sql).await, 0, "{table}");
    }
}

#[sqlx::test]
async fn tax_on_top(db: PgPool) {
    let shop = shop_with(&db, Vec::new(), false).await;
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    shop.put_in(ANNA, &shirt, 1).await;
    shop.to_paris(ANNA).await;
    let number = placed(&shop, ANNA, "42.00").await;
    let (_, order) = read_own(&shop, ANNA, &number).await;
    assert_eq!(
        (&order["tax"], &order["prices_include_tax"]),
        (&euro("7.00"), &json!(false))
    );
}

/// A gift card is not shipped, so it needs no method and no stock. An old choice does not matter.
#[sqlx::test]
async fn goods_that_are_not_shipped(db: PgPool) {
    let shop = shop(&db).await;
    let card = shop
        .sold("CARD", "30", json!({"delivery": "gift_card"}))
        .await;
    for guest in [ANNA, BEN] {
        shop.put_in(guest, &card, 1).await;
        shop.choose(guest, "address", json!({"country": "FR"}))
            .await;
    }
    shop.choose(BEN, "shipping_method", json!({"method": "standard"}))
        .await;
    for guest in [ANNA, BEN] {
        let number = placed(&shop, guest, "30.00").await;
        let (_, order) = read_own(&shop, guest, &number).await;
        for nothing in ["shipping", "shipping_method", "shipping_name"] {
            assert_eq!(order[nothing], Value::Null);
        }
        assert_eq!(order["address"]["postcode"], Value::Null);
    }
    assert_eq!(saved(&shop).await, [2, 2, 0, 0, 2, 2]);
}

#[sqlx::test]
async fn an_order_that_costs_nothing(db: PgPool) {
    let shop = shop(&db).await;
    let card = shop
        .sold("CARD", "30", json!({"delivery": "gift_card"}))
        .await;
    shop.promotion("Free", "100", &[], None).await;
    for guest in [ANNA, BEN] {
        shop.put_in(guest, &card, 1).await;
        shop.choose(guest, "address", json!({"country": "FR"}))
            .await;
    }
    let (status, answer) = place(&shop, ANNA, with(body("0.00"), json!({"payment": null}))).await;
    assert_eq!(status, 200, "{answer}");
    let (_, order) = read_own(&shop, ANNA, answer["number"].as_str().unwrap()).await;
    assert_eq!(
        (&order["total"], &order["payment"]),
        (&euro("0.00"), &Value::Null)
    );
    // A payment that is not needed is left out.
    placed(&shop, BEN, "0.00").await;
    assert_eq!(saved(&shop).await, [2, 2, 0, 0, 0, 0]);
}

/// The answer was lost, and the client sends the order again. The cart is empty and the price is another one, but the order is the same.
#[sqlx::test]
async fn a_repeat_gets_the_first_answer(db: PgPool) {
    let shop = shop(&db).await;
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    shop.put_in(ANNA, &shirt, 1).await;
    shop.to_paris(ANNA).await;
    let send = async |total: &str| {
        let who = Some(("Visitor", ANNA));
        shop.request(who, "POST", ORDERS, Some("order-1"), &body(total))
            .await
    };
    let first = send("35.00").await;
    assert_eq!(first.0, 200, "{first:?}");
    assert_eq!(send("35.00").await, first);
    shop.price(&shirt, "40", json!("1")).await;
    shop.put_in(ANNA, &shirt, 1).await;
    shop.to_paris(ANNA).await;
    assert_eq!(send("35.00").await, first);
    assert_eq!(saved(&shop).await, [1, 1, 1, 0, 1, 1]);
    // Another order needs another key.
    let (status, answer) = send("45.00").await;
    assert_eq!((status, &answer["code"]), (422, &json!("key_reused")));
    let (status, answer) = place(&shop, ANNA, body("35.00")).await;
    assert_eq!(status, 422);
    assert_eq!(mistakes(&answer), ["total changed"]);
    placed(&shop, ANNA, "45.00").await;
}
