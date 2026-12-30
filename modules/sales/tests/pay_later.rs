//! Orders with cash on delivery and bank transfer. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::BTreeMap;
use std::sync::Arc;

use payment::api::SetMethods;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{
    ANNA, BEN, Shop, body, euro, follow, key, log, look, mistakes, pay, place, read_own, shop,
    state, viewer, visitor, with, work,
};

const DETAILS: &str = "IBAN FR00 1234\nExample Shop";
/// The time of all transfers is over.
const LATE: &str = "UPDATE payment.payment SET due_at = now() - interval '1 second' WHERE due_at IS NOT NULL;
     UPDATE sales.purchase SET wait_until = now() - interval '1 second' WHERE wait_until IS NOT NULL";

/// A shop with a card, COD and transfers, and a shirt for EUR 30.00.
async fn with_all(db: &PgPool) -> (Shop, String) {
    let shop = shop(db).await;
    let methods = json!([
        {"provider": "test", "name": "Card"},
        {"provider": "cash_on_delivery", "name": "At the door", "instructions": "Have it ready."},
        {"provider": "bank_transfer", "name": "Transfer", "instructions": DETAILS},
    ]);
    let methods = json!({"market": "1", "version": "1", "methods": methods});
    shop.run::<SetMethods>(methods).await.unwrap();
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    follow(&shop).await;
    (shop, shirt)
}

fn by(provider: &str) -> Value {
    with(body("35.00"), json!({"payment": {"provider": provider}}))
}

async fn order(shop: &Shop, guest: &str, shirt: &str, provider: &str) -> String {
    shop.put_in(guest, shirt, 1).await;
    shop.to_paris(guest).await;
    let (status, answer) = place(shop, guest, by(provider)).await;
    assert_eq!(status, 200, "{answer}");
    answer["number"].as_str().unwrap().to_owned()
}

async fn sql(shop: &Shop, sql: &'static str) {
    sqlx::raw_sql(sql).execute(&shop.db).await.unwrap();
}

/// Staff mark the payment as received.
async fn receive(shop: &Shop, key: &str, payment: i64, amount: &str) -> (u16, Value) {
    let who = Some(("Authorization", key));
    let address = format!("admin/payment/payments/{payment}/receive");
    let amount = json!({"amount": euro(amount)});
    shop.request(who, "POST", &address, None, &amount).await
}

async fn list(shop: &Shop, key: &str, what: &str) -> Vec<(String, String)> {
    let who = Some(("Authorization", key));
    let address = format!("admin/sales/{what}");
    let (status, answer) = shop.request(who, "GET", &address, None, &Value::Null).await;
    assert_eq!(status, 200, "{answer}");
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let items = answer["items"].as_array().unwrap().iter();
    let items = items.map(|one| (text(&one["number"]), text(&one["payment_now"]["state"])));
    items.collect()
}

#[sqlx::test]
async fn cash_on_delivery_is_confirmed_at_once(db: PgPool) {
    let (shop, shirt) = with_all(&db).await;
    let staff = key(&shop, &["payment.receive"]).await;
    let number = order(&shop, ANNA, &shirt, "cash_on_delivery").await;
    // Without a worker, and without another request.
    assert_eq!(state(&shop, 1).await, "confirmed 1 0");
    assert_eq!(log(&shop).await, ["1 created", "1 confirmed"]);
    let to_pay = json!({"later": "on_delivery", "amount": euro("35.00"), "instructions": "Have it ready.", "until": null, "until_local": null});
    let (_, own) = read_own(&shop, ANNA, &number).await;
    assert_eq!(
        (&own["state"], &own["to_pay"]),
        (&json!("confirmed"), &to_pay)
    );
    let (status, paid) = pay(&shop, ANNA, &number).await;
    assert_eq!(
        (status, &paid["state"], &paid["to_pay"]),
        (200, &json!("confirmed"), &to_pay)
    );
    // Time changes nothing.
    sql(&shop, LATE).await;
    follow(&shop).await;
    work(&shop).await;
    look(&shop).await;
    assert_eq!(state(&shop, 1).await, "confirmed 1 0");
    assert_eq!(receive(&shop, &staff, 1, "35.00").await.0, 200);
    follow(&shop).await;
    work(&shop).await;
    assert_eq!(state(&shop, 1).await, "confirmed 1 0");
    assert_eq!(log(&shop).await.len(), 2);
    let (_, own) = read_own(&shop, ANNA, &number).await;
    assert_eq!(own["to_pay"], json!(null));
}

#[sqlx::test]
async fn cash_only_for_what_is_brought_to_the_door(db: PgPool) {
    let (shop, shirt) = with_all(&db).await;
    let card = shop
        .sold("CARD", "10", json!({"delivery": "gift_card"}))
        .await;
    shop.put_in(ANNA, &card, 1).await;
    shop.put_in(ANNA, &shirt, 1).await;
    shop.to_paris(ANNA).await;
    let cash = json!({"payment": {"provider": "cash_on_delivery"}});
    let (status, answer) = place(&shop, ANNA, with(body("45.00"), cash.clone())).await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec!["payment.provider not_shipped".to_owned()])
    );
    shop.put_in(BEN, &card, 1).await;
    shop.choose(BEN, "address", json!({"country": "FR"})).await;
    let (status, answer) = place(&shop, BEN, with(body("10.00"), cash)).await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec!["payment.provider not_shipped".to_owned()])
    );
    assert_eq!(shop.number("SELECT count(*) FROM sales.purchase").await, 0);
    // A transfer is paid before anything is sent, so it is fine.
    let transfer = json!({"payment": {"provider": "bank_transfer"}});
    assert_eq!(
        place(&shop, ANNA, with(body("45.00"), transfer)).await.0,
        200
    );
    // A card needs a token.
    shop.put_in(ANNA, &shirt, 1).await;
    shop.to_paris(ANNA).await;
    let (status, answer) = place(&shop, ANNA, by("test")).await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec!["payment.token required".to_owned()])
    );
}

#[sqlx::test]
async fn a_transfer_waits_for_the_money(db: PgPool) {
    let (shop, shirt) = with_all(&db).await;
    let staff = key(&shop, &["payment.receive"]).await;
    let number = order(&shop, ANNA, &shirt, "bank_transfer").await;
    follow(&shop).await;
    work(&shop).await;
    look(&shop).await;
    assert_eq!(state(&shop, 1).await, "pending 1 0");
    let (_, own) = read_own(&shop, ANNA, &number).await;
    let to_pay = &own["to_pay"];
    assert_eq!(
        (&to_pay["later"], &to_pay["instructions"]),
        (&json!("transfer"), &json!(DETAILS))
    );
    assert_eq!(to_pay["amount"], euro("35.00"));
    let same_time =
        "SELECT count(*) FROM payment.payment JOIN sales.purchase ON wait_until = due_at
         WHERE due_at BETWEEN now() + interval '6 days 23 hours' AND now() + interval '7 days'";
    assert_eq!(shop.number(same_time).await, 1);
    assert!(to_pay["until"].is_string(), "{to_pay}");
    let (_, paid) = pay(&shop, ANNA, &number).await;
    assert_eq!(
        (&paid["state"], &paid["to_pay"]),
        (&json!("pending"), to_pay)
    );
    // Nobody else sees it.
    assert_eq!(read_own(&shop, BEN, &number).await.0, 404);
    // Later changes of the bank details are for new orders.
    sql(
        &shop,
        "UPDATE payment.market SET instructions = '{null,null,other}'",
    )
    .await;
    assert_eq!(&read_own(&shop, ANNA, &number).await.1["to_pay"], to_pay);

    assert_eq!(receive(&shop, &staff, 1, "35.00").await.0, 200);
    follow(&shop).await;
    work(&shop).await;
    assert_eq!(state(&shop, 1).await, "confirmed 1 0");
    // The end of the time does not matter any more.
    sql(&shop, LATE).await;
    work(&shop).await;
    look(&shop).await;
    assert_eq!(state(&shop, 1).await, "confirmed 1 0");
    assert_eq!(log(&shop).await, ["1 created", "1 confirmed"]);
}

/// Each of the ways to notice it is enough: the job of the payment, the job for old orders, and the buyer.
#[sqlx::test]
async fn the_time_is_over(db: PgPool) {
    let (shop, shirt) = with_all(&db).await;
    let staff = key(&shop, &["payment.receive"]).await;
    shop.promotion("Winter", "10", &["WINTER"], Some(3)).await;
    for id in 1..=3 {
        shop.put_in(ANNA, &shirt, 1).await;
        shop.to_paris(ANNA).await;
        shop.choose(ANNA, "codes", json!({"codes": ["WINTER"]}))
            .await;
        let transfer = json!({"payment": {"provider": "bank_transfer"}});
        let (status, answer) = place(&shop, ANNA, with(body("32.00"), transfer)).await;
        assert_eq!(status, 200, "{answer}");
        let number = answer["number"].as_str().unwrap();
        follow(&shop).await;
        work(&shop).await;
        look(&shop).await;
        assert_eq!(state(&shop, id).await, "pending 1 1");
        sql(&shop, LATE).await;
        match id {
            1 => {
                work(&shop).await;
                follow(&shop).await;
                work(&shop).await;
            }
            2 => look(&shop).await,
            _ => {
                let (status, paid) = pay(&shop, ANNA, number).await;
                assert_eq!((status, &paid["reason"]), (200, &json!("not_paid")));
            }
        }
        assert_eq!(state(&shop, id).await, "cancelled payment_declined 0 0");
        let (_, own) = read_own(&shop, ANNA, number).await;
        assert_eq!(own["to_pay"], json!(null));
        // The money comes too late.
        assert_eq!(receive(&shop, &staff, id, "32.00").await.0, 409);
        assert_eq!(state(&shop, id).await, "cancelled payment_declined 0 0");
    }
}

#[sqlx::test]
async fn staff_see_who_has_not_paid(db: PgPool) {
    let (shop, shirt) = with_all(&db).await;
    let staff = key(&shop, &["sales.view", "payment.receive"]).await;
    let cash = order(&shop, ANNA, &shirt, "cash_on_delivery").await;
    let transfer = order(&shop, BEN, &shirt, "bank_transfer").await;
    let card = with(
        by("test"),
        json!({"payment": {"provider": "test", "token": "confirm"}}),
    );
    shop.put_in(ANNA, &shirt, 1).await;
    shop.to_paris(ANNA).await;
    assert_eq!(place(&shop, ANNA, card).await.0, 200);
    let late = order(&shop, BEN, &shirt, "bank_transfer").await;
    let one = |number: &str, state: &str| (number.to_owned(), state.to_owned());
    let all = [
        one(&cash, "to_collect"),
        one(&transfer, "waiting"),
        one(&late, "waiting"),
    ];
    assert_eq!(list(&shop, &staff, "unpaid-orders").await, all);
    let mut found = Vec::new();
    let mut address = "unpaid-orders?limit=1".to_owned();
    loop {
        let who = Some(("Authorization", staff.as_str()));
        let (_, page) = shop
            .request(
                who,
                "GET",
                &format!("admin/sales/{address}"),
                None,
                &Value::Null,
            )
            .await;
        let items = page["items"].as_array().unwrap();
        found.extend(
            items
                .iter()
                .map(|one| one["number"].as_str().unwrap().to_owned()),
        );
        let Some(next) = page["next"].as_str() else {
            break;
        };
        address = format!("unpaid-orders?limit=1&after={next}");
    }
    assert_eq!(found, [cash.clone(), transfer.clone(), late.clone()]);

    // Two hours later, only the card is stuck. A transfer is stuck if its time is over for an hour.
    sql(
        &shop,
        "UPDATE sales.purchase SET created_at = created_at - interval '2 hours'",
    )
    .await;
    let stuck = list(&shop, &staff, "stuck-orders").await;
    assert_eq!(
        stuck
            .iter()
            .map(|(_, state)| state.as_str())
            .collect::<Vec<_>>(),
        ["new"]
    );
    sql(
        &shop,
        "UPDATE sales.purchase SET wait_until = now() - interval '59 minutes' WHERE id = 4",
    )
    .await;
    assert_eq!(list(&shop, &staff, "stuck-orders").await.len(), 1);
    sql(
        &shop,
        "UPDATE sales.purchase SET wait_until = now() - interval '61 minutes' WHERE id = 4",
    )
    .await;
    assert_eq!(list(&shop, &staff, "stuck-orders").await[1].0, late);

    for payment in [1, 2] {
        assert_eq!(receive(&shop, &staff, payment, "35.00").await.0, 200);
    }
    assert_eq!(
        list(&shop, &staff, "unpaid-orders").await,
        [one(&late, "waiting")]
    );
}

#[sqlx::test]
async fn who_may_see_and_mark(db: PgPool) {
    let (shop, shirt) = with_all(&db).await;
    order(&shop, ANNA, &shirt, "bank_transfer").await;
    let looking = viewer(&shop).await;
    assert_eq!(receive(&shop, &looking, 1, "35.00").await.0, 403);
    let without = format!("Bearer {}", shop.app("without").await);
    let who = Some(("Authorization", without.as_str()));
    let (status, _) = shop
        .request(who, "GET", "admin/sales/unpaid-orders", None, &Value::Null)
        .await;
    assert_eq!(status, 403);
    let own = "admin/payment/payments/1/receive";
    let (status, _) = shop
        .send(ANNA, "POST", own, json!({"amount": euro("35.00")}))
        .await;
    assert_eq!(status, 401);
}

/// The job for old orders does not look at a transfer before its time is over.
#[sqlx::test]
async fn nobody_looks_before_the_end(db: PgPool) {
    let (shop, shirt) = with_all(&db).await;
    order(&shop, ANNA, &shirt, "bank_transfer").await;
    follow(&shop).await;
    let early = "SELECT count(*) FROM kernel.job WHERE state = 'waiting' AND next_at < now() + interval '7 days'";
    assert_eq!(shop.number(early).await, 0);
    let all = "SELECT count(*) FROM kernel.job WHERE state = 'waiting' AND next_at < now() + interval '7 days 2 hours'";
    assert_eq!(shop.number(all).await, 2);
}

/// SC-001: staff, buyers and the end of the time at the same moment.
#[sqlx::test]
async fn everything_at_the_same_moment(db: PgPool) {
    let (shop, shirt) = with_all(&db).await;
    let staff = key(&shop, &["payment.receive"]).await;
    let shop = Arc::new(shop);
    let mut numbers = BTreeMap::new();
    for id in 1..=200 {
        let guest = visitor(id);
        let number = order(&shop, &guest, &shirt, "bank_transfer").await;
        numbers.insert(i64::from(id), (guest, number));
    }
    follow(&shop).await;
    let mut ends = BTreeMap::from([(true, 0), (false, 0)]);
    for (id, (guest, number)) in numbers {
        let own = Arc::clone(&shop);
        let end = tokio::spawn(async move {
            let sql = "UPDATE payment.payment SET due_at = now() WHERE id = $1";
            sqlx::query(sql).bind(id).execute(&own.db).await.unwrap();
        });
        let own = Arc::clone(&shop);
        let buyer = tokio::spawn(async move {
            for _ in 0..2 {
                assert_eq!(pay(&own, &guest, &number).await.0, 200);
            }
        });
        let marks = [0, 1].map(|_| {
            let (own, staff) = (Arc::clone(&shop), staff.clone());
            tokio::spawn(async move { receive(&own, &staff, id, "35.00").await.0 })
        });
        let mut received = 0;
        for mark in marks {
            let status = mark.await.unwrap();
            assert!([200, 409].contains(&status), "{status}");
            received += u32::from(status == 200);
        }
        buyer.await.unwrap();
        end.await.unwrap();
        assert!(received <= 1, "received twice");
        let sql = format!("SELECT state FROM payment.payment WHERE id = {id}");
        let is_received = shop.texts(&sql).await == ["received"];
        assert_eq!(is_received, received == 1);
        *ends.get_mut(&is_received).unwrap() += 1;
    }
    follow(&shop).await;
    work(&shop).await;
    follow(&shop).await;
    work(&shop).await;
    println!("received and not: {ends:?}");
    assert!(ends.values().all(|count| *count > 0), "{ends:?}");
    for (what, sql) in [
        ("payments without a result", "SELECT count(*) FROM payment.payment WHERE state NOT IN ('received', 'declined')"),
        ("orders that do not fit", "SELECT count(*) FROM sales.purchase o JOIN payment.payment p ON p.id = o.payment_id
             WHERE (o.state = 'confirmed') <> (p.state = 'received') OR (o.state = 'cancelled') <> (p.state = 'declined')"),
        ("stock that does not fit", "SELECT count(*) FROM sales.purchase o
             WHERE (o.state = 'confirmed') <> EXISTS (SELECT FROM inventory.reservation r WHERE r.order_id = o.id)"),
        ("results that came twice", "SELECT count(*) FROM (SELECT FROM kernel.change WHERE kind IN ('sales.order', 'payment.payment')
             AND action <> 'created' GROUP BY kind, record_id HAVING count(*) <> 1) twice"),
    ] {
        assert_eq!(shop.number(sql).await, 0, "{what}");
    }
}
