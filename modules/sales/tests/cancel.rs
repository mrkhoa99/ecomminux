//! Cancelling orders. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;

use payment::api::SetMethods;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{
    ANNA, BEN, Shop, body, follow, key, log, look, pay, place, read_own, shop, state, with, work,
};

/// Cards, held cards, cash and transfers, and a shirt for EUR 30.00 with the code `WINTER`, which can be used once.
async fn ready(db: &PgPool) -> (Shop, String, String) {
    let shop = shop(db).await;
    let methods = json!([
        {"provider": "test", "name": "Card"},
        {"provider": "test_hold", "name": "Held"},
        {"provider": "cash_on_delivery", "name": "Door"},
        {"provider": "bank_transfer", "name": "Transfer", "instructions": "IBAN"},
    ]);
    let methods = json!({"market": "1", "version": "1", "methods": methods});
    shop.run::<SetMethods>(methods).await.unwrap();
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    shop.promotion("Winter", "10", &["WINTER"], Some(1)).await;
    let staff = key(&shop, &["sales.cancel"]).await;
    (shop, shirt, staff)
}

/// An order of Anna for EUR 32.00 with the code.
async fn order(shop: &Shop, shirt: &str, payment: Value) -> (i64, String) {
    shop.put_in(ANNA, shirt, 1).await;
    shop.to_paris(ANNA).await;
    shop.choose(ANNA, "codes", json!({"codes": ["WINTER"]}))
        .await;
    let body = with(body("32.00"), json!({"payment": payment}));
    let (status, answer) = place(shop, ANNA, body).await;
    assert_eq!(status, 200, "{answer}");
    let text = |name: &str| answer[name].as_str().unwrap().to_owned();
    (text("id").parse().unwrap(), text("number"))
}

fn card(token: &str) -> Value {
    json!({"provider": "test", "token": token})
}

async fn cancel(shop: &Shop, key: &str, id: i64, reason: &str) -> (u16, Value) {
    let address = format!("admin/sales/orders/{id}/cancel");
    let who = Some(("Authorization", key));
    shop.request(who, "POST", &address, None, &json!({"reason": reason}))
        .await
}

async fn cancel_own(shop: &Shop, guest: &str, number: &str) -> (u16, Value) {
    let address = format!("sales/my-orders/{number}/cancel");
    shop.send(guest, "POST", &address, json!({})).await
}

/// All moves of money, such as `refund 3200 done`.
async fn moves(shop: &Shop) -> Vec<String> {
    let sql = "SELECT concat_ws(' ', kind, minor, state) FROM payment.move ORDER BY id";
    shop.texts(sql).await
}

async fn owed(shop: &Shop) -> i64 {
    shop.number("SELECT count(*) FROM payment.payment WHERE owes")
        .await
}

#[sqlx::test]
async fn staff_cancel_a_paid_order(db: PgPool) {
    let (shop, shirt, staff) = ready(&db).await;
    let (id, number) = order(&shop, &shirt, card("approve")).await;
    pay(&shop, ANNA, &number).await;
    assert_eq!(state(&shop, id).await, "confirmed 1 1");
    let (status, answer) = cancel(&shop, &staff, id, "not_available").await;
    let expected =
        json!({"id": id.to_string(), "number": number, "state": "cancelled", "money": "goes_back"});
    assert_eq!((status, answer), (200, expected));
    assert_eq!(state(&shop, id).await, "cancelled not_available 0 0");
    let (_, own) = read_own(&shop, ANNA, &number).await;
    assert_eq!(own["cancel_reason"], "not_available");
    work(&shop).await;
    assert_eq!(moves(&shop).await, ["refund 3200 done"]);
    assert_eq!(owed(&shop).await, 0);
    // Again, and everything else that looks at orders.
    assert_eq!(cancel(&shop, &staff, id, "other").await.0, 409);
    follow(&shop).await;
    work(&shop).await;
    look(&shop).await;
    let (_, paid) = pay(&shop, ANNA, &number).await;
    assert_eq!(paid["state"], "cancelled");
    assert_eq!(state(&shop, id).await, "cancelled not_available 0 0");
    assert_eq!(moves(&shop).await.len(), 1);
    assert_eq!(
        log(&shop).await,
        ["1 created", "1 confirmed", "1 cancelled"]
    );
    // The code can be used again.
    order(&shop, &shirt, card("approve")).await;
}

#[sqlx::test]
async fn each_way_to_pay(db: PgPool) {
    let (shop, shirt, staff) = ready(&db).await;
    for (payment, money, expected) in [
        (
            json!({"provider": "test_hold", "token": "approve"}),
            "goes_back",
            vec!["release 3200 done"],
        ),
        (json!({"provider": "cash_on_delivery"}), "nothing", vec![]),
        (json!({"provider": "bank_transfer"}), "nothing", vec![]),
        (card("confirm"), "not_known", vec!["refund 3200 done"]),
    ] {
        let (id, number) = order(&shop, &shirt, payment.clone()).await;
        if payment["token"] != json!(null) {
            pay(&shop, ANNA, &number).await;
        }
        let (status, answer) = cancel(&shop, &staff, id, "not_accepted").await;
        assert_eq!(
            (status, &answer["money"]),
            (200, &json!(money)),
            "{payment}"
        );
        assert_eq!(state(&shop, id).await, "cancelled not_accepted 0 0");
        for _ in 0..2 {
            follow(&shop).await;
            work(&shop).await;
        }
        assert_eq!(state(&shop, id).await, "cancelled not_accepted 0 0");
        assert_eq!(moves(&shop).await, expected, "{payment}");
        assert_eq!(owed(&shop).await, 0);
        sqlx::raw_sql("DELETE FROM payment.move")
            .execute(&db)
            .await
            .unwrap();
    }
    // Nobody waits for cash any more.
    let unpaid = "SELECT count(*) FROM payment.payment WHERE state IN ('to_collect', 'waiting')";
    assert_eq!(shop.number(unpaid).await, 0);
}

#[sqlx::test]
async fn a_free_order(db: PgPool) {
    let (shop, _, staff) = ready(&db).await;
    let gift = shop
        .sold("GIFT", "0", json!({"delivery": "gift_card"}))
        .await;
    shop.put_in(ANNA, &gift, 1).await;
    shop.choose(ANNA, "address", json!({"country": "FR"})).await;
    let free = with(body("0.00"), json!({"payment": null}));
    let (status, answer) = place(&shop, ANNA, free).await;
    assert_eq!(status, 200, "{answer}");
    let (status, answer) = cancel(&shop, &staff, 1, "other").await;
    assert_eq!((status, &answer["money"]), (200, &json!("nothing")));
}

#[sqlx::test]
async fn who_may_cancel(db: PgPool) {
    let (shop, shirt, staff) = ready(&db).await;
    let (id, _) = order(&shop, &shirt, card("approve")).await;
    assert_eq!(cancel(&shop, &staff, 99, "other").await.0, 404);
    for reason in ["", "payment_declined", "because"] {
        assert_eq!(cancel(&shop, &staff, id, reason).await.0, 422, "{reason}");
    }
    let address = format!("admin/sales/orders/{id}/cancel");
    let (status, _) = shop
        .send(ANNA, "POST", &address, json!({"reason": "other"}))
        .await;
    assert!(matches!(status, 401 | 403), "{status}");
    assert_eq!(state(&shop, id).await, "pending 1 1");
}

#[sqlx::test]
async fn cancelling_has_its_own_permission(db: PgPool) {
    let shop = shop(&db).await;
    let others = key(&shop, &["sales.view", "sales.edit", "payment.refund"]).await;
    assert_eq!(cancel(&shop, &others, 1, "other").await.0, 403);
}

#[sqlx::test]
async fn buyers_cancel_pending_orders(db: PgPool) {
    let (shop, shirt, _) = ready(&db).await;
    let transfer = json!({"provider": "bank_transfer"});
    let (id, number) = order(&shop, &shirt, transfer).await;
    let (status, others) = cancel_own(&shop, BEN, &number).await;
    assert_eq!(status, 404);
    let (status, nobodys) = cancel_own(&shop, BEN, "K7M-2QX-94T").await;
    assert_eq!((status, &nobodys["detail"]), (404, &others["detail"]));
    // As people type it.
    let typed = number.to_lowercase().replace('-', "");
    let (status, answer) = cancel_own(&shop, ANNA, &typed).await;
    assert_eq!((status, &answer["money"]), (200, &json!("nothing")));
    assert_eq!(state(&shop, id).await, "cancelled cancelled_by_buyer 0 0");
    assert_eq!(cancel_own(&shop, ANNA, &number).await.0, 409);
    assert_eq!(log(&shop).await, ["1 created", "1 cancelled"]);

    // A parcel may be on its way.
    let (id, number) = order(&shop, &shirt, json!({"provider": "cash_on_delivery"})).await;
    assert_eq!(cancel_own(&shop, ANNA, &number).await.0, 409);
    assert_eq!(state(&shop, id).await, "confirmed 1 1");
}

/// The bank waits for the buyer, who must not be sent there any more.
#[sqlx::test]
async fn a_cancelled_order_is_not_paid(db: PgPool) {
    let (shop, shirt, _) = ready(&db).await;
    let (_, number) = order(&shop, &shirt, card("confirm")).await;
    pay(&shop, ANNA, &number).await;
    sqlx::raw_sql("UPDATE payment.payment SET url = 'https://bank.example/7', busy_until = now() + interval '1 hour'")
        .execute(&db)
        .await
        .unwrap();
    let (_, before) = pay(&shop, ANNA, &number).await;
    assert_eq!(before["url"], "https://bank.example/7");
    assert_eq!(cancel_own(&shop, ANNA, &number).await.0, 200);
    let (_, after) = pay(&shop, ANNA, &number).await;
    assert_eq!(
        (&after["state"], &after["url"]),
        (&json!("cancelled"), &json!(null))
    );
}

/// SC-002
#[sqlx::test]
async fn twenty_callers_at_once(db: PgPool) {
    let (shop, shirt, staff) = ready(&db).await;
    let shop = Arc::new(shop);
    for round in 1..=10 {
        let (id, number) = order(&shop, &shirt, card("approve")).await;
        // The others are the buyer and the result of the payment.
        payment::api::settle(&shop.database, id).await.unwrap();
        let all = (0..20).map(|place| {
            let (shop, staff, number) = (Arc::clone(&shop), staff.clone(), number.clone());
            tokio::spawn(async move {
                match place % 4 {
                    0 => pay(&shop, ANNA, &number).await.0 == 0,
                    1 => cancel_own(&shop, ANNA, &number).await.0 == 200,
                    _ => cancel(&shop, &staff, id, "other").await.0 == 200,
                }
            })
        });
        let mut good = 0;
        for one in all.collect::<Vec<_>>() {
            good += i32::from(one.await.unwrap());
        }
        assert_eq!(good, 1);
        assert!(state(&shop, id).await.ends_with(" 0 0"));
        work(&shop).await;
        assert_eq!(moves(&shop).await.len(), round);
        assert_eq!(owed(&shop).await, 0);
    }
    let wrong = "SELECT count(*) FROM inventory.level WHERE reserved <> 0";
    assert_eq!(shop.number(wrong).await, 0);
}
