//! Parcels. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "../../sales/tests/support/mod.rs"]
mod support;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use ecomminux_kernel::Module;
use ecomminux_kernel::command::{CommandError, Database, Temporary};
use ecomminux_kernel::hook::Hook;
use fulfilment::Fulfilment;
use inventory::api::{AddLocation, CorrectStock, SetMarketLocations};
use payment::api::{
    Answer, Answering, Ask, MoveAnswer, MoveAsk, Provider, SetMethods, add_provider,
};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{
    ANNA, BEN, Shop, body, follow, key, mistakes, pay, place, shop_with, state, with, work,
};

/// Holds money. What it does with the next capture is here.
#[derive(Default)]
struct Bank {
    next: Mutex<Option<&'static str>>,
    captures: AtomicU32,
}

impl Provider for Bank {
    fn code(&self) -> &'static str {
        "bank"
    }
    fn description(&self) -> &'static str {
        "Holds money"
    }
    fn holds_first(&self) -> bool {
        true
    }
    fn can_refund(&self) -> bool {
        true
    }
    fn pay<'a>(&'a self, _: &'a Database, ask: &'a Ask) -> Answering<'a, Answer> {
        let (reference, amount) = (ask.key.clone(), ask.amount);
        Box::pin(async move { Ok(Answer::Approved { reference, amount }) })
    }
    fn find<'a>(&'a self, _: &'a Database, _: &'a Ask) -> Answering<'a, Option<Answer>> {
        Box::pin(async { Ok(None) })
    }
    fn move_money<'a>(&'a self, _: &'a Database, ask: &'a MoveAsk) -> Answering<'a, MoveAnswer> {
        let (reference, amount) = (ask.key.clone(), ask.amount);
        Box::pin(async move {
            match self.next.lock().unwrap().take() {
                Some("refuse") => Ok(MoveAnswer::Refused),
                Some(_) => Err(CommandError::Temporary(Temporary::Outside)),
                None => {
                    self.captures.fetch_add(1, Ordering::Relaxed);
                    Ok(MoveAnswer::Done { reference, amount })
                }
            }
        })
    }
    fn find_move<'a>(
        &'a self,
        _: &'a Database,
        _: &'a MoveAsk,
    ) -> Answering<'a, Option<MoveAnswer>> {
        Box::pin(async { Ok(None) })
    }
}

struct WithBank(Arc<Bank>);

impl Module for WithBank {
    fn name(&self) -> &'static str {
        "my_bank"
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![add_provider(Arc::clone(&self.0) as Arc<dyn Provider>)]
    }
}

struct Ready {
    shop: Arc<Shop>,
    bank: Arc<Bank>,
    staff: String,
    /// EUR 30.00, at the locations 1 and 2.
    shirt: String,
    /// EUR 10.00, only at the location 2.
    mug: String,
}

async fn ready(db: &PgPool) -> Ready {
    let bank = Arc::new(Bank::default());
    let more: Vec<Box<dyn Module>> =
        vec![Box::new(Fulfilment), Box::new(WithBank(Arc::clone(&bank)))];
    let shop = shop_with(db, more, true).await;
    let methods = json!([
        {"provider": "test", "name": "Card"},
        {"provider": "bank", "name": "Held"},
        {"provider": "cash_on_delivery", "name": "Door"},
        {"provider": "bank_transfer", "name": "Transfer", "instructions": "IBAN"},
    ]);
    let methods = json!({"market": "1", "version": "1", "methods": methods});
    shop.run::<SetMethods>(methods).await.unwrap();
    let lyon = json!({"code": "lyon", "name": "Lyon"});
    shop.run::<AddLocation>(lyon).await.unwrap();
    let locations = json!({"market": "1", "version": "1", "locations": ["1", "2"]});
    shop.run::<SetMarketLocations>(locations).await.unwrap();
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    let mug = shop.sold("MUG", "10", json!({})).await;
    let away =
        json!({"id": "1", "reason": "other", "changes": [{"variant": mug, "change": -1000}]});
    shop.run::<CorrectStock>(away).await.unwrap();
    let there =
        json!({"id": "2", "reason": "other", "changes": [{"variant": mug, "change": 1000}]});
    shop.run::<CorrectStock>(there).await.unwrap();
    let permissions = [
        "fulfilment.view",
        "fulfilment.send",
        "sales.cancel",
        "payment.view",
        "payment.receive",
    ];
    let staff = key(&shop, &permissions).await;
    let shop = Arc::new(shop);
    Ready {
        shop,
        bank,
        staff,
        shirt,
        mug,
    }
}

impl Ready {
    /// Anna orders these pieces. Gives the ID and the number.
    async fn order(&self, lines: &[(&str, i64)], provider: &str) -> (i64, String) {
        for (variant, quantity) in lines {
            self.shop.put_in(ANNA, variant, *quantity).await;
        }
        self.shop.to_paris(ANNA).await;
        let totals = self.shop.read(ANNA).await;
        let total = totals["total"]["amount"].as_str().unwrap();
        let payment = json!({"payment": {"provider": provider, "token": "approve"}});
        let (status, answer) = place(&self.shop, ANNA, with(body(total), payment)).await;
        assert_eq!(status, 200, "{answer}");
        let text = |name: &str| answer[name].as_str().unwrap().to_owned();
        let number = text("number");
        pay(&self.shop, ANNA, &number).await;
        (text("id").parse().unwrap(), number)
    }

    async fn staff(&self, method: &str, address: &str, body: Value) -> (u16, Value) {
        let who = Some(("Authorization", &*self.staff));
        self.shop.request(who, method, address, None, &body).await
    }

    async fn send(&self, order: i64, body: Value) -> (u16, Value) {
        let address = format!("admin/fulfilment/orders/{order}/parcels");
        self.staff("POST", &address, body).await
    }

    async fn cancel(&self, order: i64) -> (u16, Value) {
        let address = format!("admin/sales/orders/{order}/cancel");
        let reason = json!({"reason": "not_accepted"});
        self.staff("POST", &address, reason).await
    }

    async fn back(&self, parcel: i64, restock: bool) -> u16 {
        let address = format!("admin/fulfilment/parcels/{parcel}/return");
        let body = json!({"restock": restock});
        self.staff("POST", &address, body).await.0
    }

    /// The orders with something to send.
    async fn open(&self) -> Vec<String> {
        let (status, answer) = self
            .staff("GET", "admin/fulfilment/open-orders", Value::Null)
            .await;
        assert_eq!(status, 200, "{answer}");
        let items = answer["items"].as_array().unwrap().iter();
        items
            .map(|one| one["id"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The level and what is reserved.
    async fn stock(&self, variant: &str, location: i64) -> String {
        let sql = format!(
            "SELECT quantity || ' ' || reserved FROM inventory.level WHERE variant_id = {variant} AND location_id = {location}"
        );
        self.shop.texts(&sql).await.remove(0)
    }

    async fn parcels(&self) -> i64 {
        self.shop
            .number("SELECT count(*) FROM fulfilment.parcel")
            .await
    }
}

#[sqlx::test]
async fn an_order_in_several_parcels(db: PgPool) {
    let own = ready(&db).await;
    let (shirt, mug) = (&*own.shirt, &*own.mug);
    // Nobody can send both from one place, so the shirts come from the first.
    let (id, _) = own.order(&[(shirt, 3), (mug, 1)], "test").await;
    follow(&own.shop).await;
    assert_eq!(own.open().await, [id.to_string()]);
    let some = json!({"location": "1", "lines": [{"variant": shirt, "quantity": 2}], "carrier": " DHL ", "tracking": "JD01"});
    assert_eq!(own.send(id, some).await, (200, json!({"id": "1"})));
    assert_eq!(own.stock(shirt, 1).await, "998 1");
    let address = format!("admin/fulfilment/orders/{id}/parcels");
    let (_, now) = own.staff("GET", &address, Value::Null).await;
    let one = &now["parcels"][0];
    assert_eq!(
        json!([
            one["carrier"],
            one["tracking"],
            one["state"],
            one["location"],
            one["returned_at"]
        ]),
        json!(["DHL", "JD01", "sent", "1", null])
    );
    assert_eq!(
        one["lines"],
        json!([{"variant": shirt, "sku": "SHIRT", "name": "SHIRT", "quantity": 2}])
    );
    assert_eq!(
        now["to_send"],
        json!([{"variant": shirt, "location": "1", "quantity": "1"}, {"variant": mug, "location": "2", "quantity": "1"}])
    );
    // The rest of each place.
    for location in ["1", "2"] {
        assert_eq!(own.open().await, [id.to_string()]);
        let (status, answer) = own.send(id, json!({"location": location})).await;
        assert_eq!(status, 200, "{answer}");
        let (status, answer) = own.send(id, json!({"location": location})).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec!["lines nothing_left".to_owned()])
        );
    }
    assert_eq!(own.open().await, [""; 0]);
    assert_eq!(own.stock(shirt, 1).await, "997 0");
    assert_eq!(own.stock(mug, 2).await, "999 0");
    let log = "SELECT concat_ws(' ', record_id, action) FROM kernel.change WHERE kind = 'fulfilment.parcel' ORDER BY id";
    assert_eq!(own.shop.texts(log).await, ["1 sent", "2 sent", "3 sent"]);
    // An old change does not bring it back.
    follow(&own.shop).await;
    assert_eq!(own.open().await, [""; 0]);
}

#[sqlx::test]
async fn wrong_parcels(db: PgPool) {
    let own = ready(&db).await;
    let shirt = &*own.shirt;
    let (id, _) = own.order(&[(shirt, 2)], "bank").await;
    let line = |quantity: i64| json!([{"variant": shirt, "quantity": quantity}]);
    for (body, expected) in [
        (
            json!({"location": "1", "lines": line(3)}),
            "lines[0].quantity not_reserved",
        ),
        (
            json!({"location": "2", "lines": line(1)}),
            "lines[0].quantity not_reserved",
        ),
        (
            json!({"location": "1", "lines": line(0)}),
            "lines[0].quantity invalid",
        ),
        (
            json!({"location": "1", "lines": [{"variant": shirt, "quantity": 1}, {"variant": shirt, "quantity": 1}]}),
            "lines[1].variant repeated",
        ),
        (json!({"location": "1", "lines": []}), "lines required"),
        (json!({"location": "9"}), "lines nothing_left"),
        (json!({"location": "1", "carrier": " "}), "carrier invalid"),
        (
            json!({"location": "1", "tracking": "a\nb"}),
            "tracking invalid",
        ),
    ] {
        let (status, answer) = own.send(id, body.clone()).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec![expected.to_owned()]),
            "{body}"
        );
        let captures = own.bank.captures.load(Ordering::Relaxed);
        assert_eq!(captures, 0, "money was taken for {body}");
    }
    assert_eq!(own.send(99, json!({"location": "1"})).await.0, 404);
    // Somebody has counted, and one is missing.
    let sql = format!(
        "UPDATE inventory.level SET quantity = 1 WHERE variant_id = {shirt} AND location_id = 1"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&db)
        .await
        .unwrap();
    let (status, answer) = own.send(id, json!({"location": "1"})).await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec!["lines[0].quantity not_enough".to_owned()])
    );
    assert_eq!(
        (own.parcels().await, own.stock(shirt, 1).await),
        (0, "1 2".to_owned())
    );

    // Not confirmed.
    let (pending, _) = own.order(&[(&own.mug, 1)], "bank_transfer").await;
    assert_eq!(own.send(pending, json!({"location": "2"})).await.0, 409);
    let (cancelled, _) = own.order(&[(&own.mug, 1)], "test").await;
    assert_eq!(own.cancel(cancelled).await.0, 200);
    assert_eq!(own.send(cancelled, json!({"location": "2"})).await.0, 409);
    follow(&own.shop).await;
    assert_eq!(own.open().await, [id.to_string()]);
}

/// SC-002
#[sqlx::test]
async fn twenty_people_send_the_last_piece(db: PgPool) {
    let own = Arc::new(ready(&db).await);
    let (id, _) = own.order(&[(&own.shirt, 1)], "bank").await;
    let all = (0..20).map(|_| {
        let own = Arc::clone(&own);
        tokio::spawn(async move { own.send(id, json!({"location": "1"})).await.0 })
    });
    let mut good = 0;
    for one in all.collect::<Vec<_>>() {
        good += i32::from(one.await.unwrap() == 200);
    }
    assert_eq!(good, 1);
    assert_eq!(
        (own.parcels().await, own.stock(&own.shirt, 1).await),
        (1, "999 0".to_owned())
    );
    assert_eq!(own.bank.captures.load(Ordering::Relaxed), 1);
}

#[sqlx::test]
async fn the_money_comes_first(db: PgPool) {
    let own = ready(&db).await;
    let (id, _) = own.order(&[(&own.shirt, 2)], "bank").await;
    let line = json!([{"variant": own.shirt, "quantity": 1}]);
    let one = json!({"location": "1", "lines": line});
    for problem in ["refuse", "no answer"] {
        *own.bank.next.lock().unwrap() = Some(problem);
        let (status, answer) = own.send(id, one.clone()).await;
        assert_eq!(status, 409, "{answer}");
        assert_eq!(
            (own.parcels().await, own.stock(&own.shirt, 1).await),
            (0, "1000 2".to_owned())
        );
    }
    // The capture without an answer is asked again, and there is no second one.
    assert_eq!(own.send(id, one.clone()).await.0, 200);
    let moves = "SELECT concat_ws(' ', kind, minor, state) FROM payment.move ORDER BY id";
    let expected = ["capture 6500 refused", "capture 6500 done"];
    assert_eq!(own.shop.texts(moves).await, expected);
    // Once for all parcels.
    assert_eq!(own.send(id, one).await.0, 200);
    assert_eq!(own.bank.captures.load(Ordering::Relaxed), 1);
}

#[sqlx::test]
async fn orders_without_a_capture(db: PgPool) {
    let own = ready(&db).await;
    let (door, _) = own.order(&[(&own.shirt, 1)], "cash_on_delivery").await;
    assert_eq!(own.send(door, json!({"location": "1"})).await.0, 200);
    let (transfer, _) = own.order(&[(&own.shirt, 1)], "bank_transfer").await;
    let amount = json!({"amount": support::euro("35.00")});
    let received = own
        .staff("POST", "admin/payment/payments/2/receive", amount)
        .await;
    assert_eq!(received.0, 200, "{}", received.1);
    follow(&own.shop).await;
    work(&own.shop).await;
    assert_eq!(own.send(transfer, json!({"location": "1"})).await.0, 200);

    // Nothing to send, so it is never in the list.
    let gift = own
        .shop
        .sold("GIFT", "0", json!({"delivery": "gift_card"}))
        .await;
    own.shop.put_in(BEN, &gift, 1).await;
    own.shop
        .choose(BEN, "address", json!({"country": "FR"}))
        .await;
    let free = with(body("0.00"), json!({"payment": null}));
    assert_eq!(place(&own.shop, BEN, free).await.0, 200);
    follow(&own.shop).await;
    assert_eq!(own.open().await, [""; 0]);
}

#[sqlx::test]
async fn buyers_follow_their_parcels(db: PgPool) {
    let own = ready(&db).await;
    let (id, number) = own.order(&[(&own.shirt, 1)], "test").await;
    let address = format!("fulfilment/my-orders/{number}/parcels");
    let look = async |guest: &str| own.shop.send(guest, "GET", &address, Value::Null).await;
    assert_eq!(look(ANNA).await, (200, json!({"parcels": []})));
    own.send(id, json!({"location": "1", "tracking": "wrong"}))
        .await;
    let right = json!({"carrier": "DHL", "tracking": "right"});
    assert_eq!(
        own.staff("PUT", "admin/fulfilment/parcels/1", right.clone())
            .await
            .0,
        200
    );
    assert_eq!(
        own.staff("PUT", "admin/fulfilment/parcels/9", right)
            .await
            .0,
        404
    );
    let long = json!({"carrier": "x".repeat(201)});
    assert_eq!(
        own.staff("PUT", "admin/fulfilment/parcels/1", long).await.0,
        422
    );
    let (_, answer) = look(ANNA).await;
    let one = &answer["parcels"][0];
    assert_eq!(
        json!([one["carrier"], one["tracking"]]),
        json!(["DHL", "right"])
    );
    assert_eq!(one["lines"][0]["sku"], "SHIRT");
    assert!(one.get("location").is_none() && answer.get("to_send").is_none());
    let (status, others) = look(BEN).await;
    let nobodys = "fulfilment/my-orders/K7M-2QX-94T/parcels";
    let (same, nobodys) = own.shop.send(BEN, "GET", nobodys, Value::Null).await;
    assert_eq!((status, &others["detail"]), (404, &nobodys["detail"]));
    assert_eq!(same, 404);
    // Guests see nothing of staff.
    for address in [
        "admin/fulfilment/open-orders".to_owned(),
        format!("admin/fulfilment/orders/{id}/parcels"),
    ] {
        let (status, _) = own.shop.send(ANNA, "GET", &address, Value::Null).await;
        assert!(matches!(status, 401 | 403), "{status}");
    }
}

#[sqlx::test]
async fn each_part_has_its_permission(db: PgPool) {
    let more: Vec<Box<dyn Module>> = vec![Box::new(Fulfilment)];
    let shop = shop_with(&db, more, true).await;
    let viewer = key(&shop, &["fulfilment.view", "sales.view", "payment.capture"]).await;
    for (method, address, body) in [
        (
            "POST",
            "admin/fulfilment/orders/1/parcels",
            json!({"location": "1"}),
        ),
        ("PUT", "admin/fulfilment/parcels/1", json!({})),
        (
            "POST",
            "admin/fulfilment/parcels/1/return",
            json!({"restock": true}),
        ),
    ] {
        let who = Some(("Authorization", &*viewer));
        assert_eq!(shop.request(who, method, address, None, &body).await.0, 403);
    }
}

#[sqlx::test]
async fn a_parcel_comes_back(db: PgPool) {
    let own = ready(&db).await;
    let (id, _) = own.order(&[(&own.shirt, 3)], "bank").await;
    let two = json!([{"variant": own.shirt, "quantity": 2}]);
    own.send(id, json!({"location": "1", "lines": two})).await;
    own.send(id, json!({"location": "1"})).await;
    let refused = async || {
        let (status, answer) = own.cancel(id).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec!["order parcel_away".to_owned()])
        );
    };
    refused().await;
    assert_eq!(own.back(1, true).await, 200);
    assert_eq!(own.stock(&own.shirt, 1).await, "999 0");
    assert_eq!(own.back(1, true).await, 409);
    assert_eq!(own.back(9, true).await, 404);
    assert_eq!(own.stock(&own.shirt, 1).await, "999 0");
    refused().await;
    // This one is damaged.
    assert_eq!(own.back(2, false).await, 200);
    assert_eq!(own.stock(&own.shirt, 1).await, "999 0");
    let why = "SELECT concat_ws(' ', change, reason, note) FROM inventory.stock_change ORDER BY id DESC LIMIT 1";
    assert_eq!(own.shop.texts(why).await, ["2 returned Parcel 1"]);
    let (status, answer) = own.cancel(id).await;
    assert_eq!((status, &answer["money"]), (200, &json!("goes_back")));
    assert_eq!(state(&own.shop, id).await, "cancelled not_accepted 0 0");
    work(&own.shop).await;
    let moves = "SELECT concat_ws(' ', kind, minor, state) FROM payment.move ORDER BY id";
    assert_eq!(
        own.shop.texts(moves).await,
        ["capture 9500 done", "refund 9500 done"]
    );
}

/// One sends, one cancels. Only one of them can succeed.
#[sqlx::test]
async fn sending_and_cancelling_at_once(db: PgPool) {
    let own = Arc::new(ready(&db).await);
    let mut sent = 0;
    for round in 0..40 {
        let provider = ["test", "bank"][round % 2];
        let (id, _) = own.order(&[(&own.shirt, 1)], provider).await;
        let (one, two) = (Arc::clone(&own), Arc::clone(&own));
        let send = tokio::spawn(async move { one.send(id, json!({"location": "1"})).await.0 });
        let pause = std::time::Duration::from_millis(u64::try_from(round).unwrap());
        tokio::time::sleep(pause).await;
        let cancel = tokio::spawn(async move { two.cancel(id).await.0 });
        let is_sent = send.await.unwrap() == 200;
        assert_ne!(is_sent, cancel.await.unwrap() == 200, "{round}");
        sent += i32::from(is_sent);
    }
    println!("{sent} sent");
    work(&own.shop).await;
    assert_eq!(own.parcels().await, i64::from(sent));
    assert_eq!(own.stock(&own.shirt, 1).await, format!("{} 0", 1000 - sent));
    let owed = "SELECT count(*) FROM payment.payment WHERE owes";
    assert_eq!(own.shop.number(owed).await, 0);
}

/// The shop was open before it had parcels.
#[sqlx::test]
async fn orders_from_before(db: PgPool) {
    let own = ready(&db).await;
    let (id, _) = own.order(&[(&own.shirt, 1)], "test").await;
    let (sent, _) = own.order(&[(&own.shirt, 1)], "test").await;
    own.send(sent, json!({"location": "1"})).await;
    // Without this, the follower could learn it from the change log.
    sqlx::raw_sql("DELETE FROM kernel.change")
        .execute(&db)
        .await
        .unwrap();
    follow(&own.shop).await;
    assert_eq!(own.open().await, [id.to_string()]);
}
