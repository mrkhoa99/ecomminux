//! Downloads. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use catalog::api::SetProductState;
use ecomminux_kernel::Module;
use ecomminux_kernel::command::{CommandError, Database, Temporary};
use ecomminux_kernel::hook::Hook;
use payment::api::{Answer, Answering, Ask, MoveAnswer, MoveAsk, Provider, add_provider};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, BEN, Ready, euro, key, mistakes, pay, ready};
use tokio::task::JoinSet;

/// Holds money. What it does with the next capture is here.
#[derive(Default)]
struct Bank(Mutex<Option<&'static str>>);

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
            match self.0.lock().unwrap().take() {
                Some("refuse") => Ok(MoveAnswer::Refused),
                Some(_) => Err(CommandError::Temporary(Temporary::Outside)),
                None => Ok(MoveAnswer::Done { reference, amount }),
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

#[sqlx::test]
async fn a_buyer_downloads_after_the_payment(db: PgPool) {
    let ready = ready(&db, Vec::new()).await;
    let (book, files) = ready
        .book("BOOK", &["chapter one", "songs"], json!({}))
        .await;
    let (_, other) = ready.book("OTHER", &["secret"], json!({})).await;
    let shirt = ready
        .shop
        .sold("SHIRT", "10", json!({"delivery": "virtual"}))
        .await;
    let order = ready.order(ANNA, &[(&shirt, 1), (&book, 1)], "test").await;
    let address = ready.address(&files[0]).await;

    // Before the payment.
    assert_eq!(
        ready.list(ANNA, &order).await,
        (200, json!({"files": [], "time_zone": "UTC"}))
    );
    let (status, answer) = ready.start(ANNA, &order, &files[0]).await;
    assert_eq!(status, 409, "{answer}");
    assert_eq!(ready.read(("Visitor", ANNA), &address, None).await.0, 404);

    assert_eq!(pay(&ready.shop, ANNA, &order.number).await.0, 200);
    let (status, list) = ready.list(ANNA, &order).await;
    assert_eq!(status, 200, "{list}");
    let expected = json!({
        "file": files[0], "variant": book, "sku": "BOOK", "product_name": "BOOK", "name": "BOOK-0.pdf",
        "type": "application/octet-stream", "size": "11", "left": null, "ends_at": null, "open_until": null,
        "ends_at_local": null, "open_until_local": null,
    });
    assert_eq!(list["files"][0], expected);
    assert_eq!(list["files"][1]["file"], json!(files[1]));
    assert_eq!(list["files"].as_array().unwrap().len(), 2);
    // Paid, but not started.
    assert_eq!(ready.read(("Visitor", ANNA), &address, None).await.0, 404);

    let (status, started) = ready.start(ANNA, &order, &files[0]).await;
    assert_eq!(status, 200, "{started}");
    assert_eq!(started["address"], json!(address));
    assert_eq!(started["name"], "BOOK-0.pdf");
    assert_eq!(started["size"], "11");
    let anna = ("Visitor", ANNA);
    let all = (200, "chapter one".to_owned());
    assert_eq!(ready.read(anna, &address, None).await, all);
    // The connection was lost. Going on does not count again.
    let rest = ready.read(anna, &address, Some("bytes=8-")).await;
    assert_eq!(rest, (206, "one".to_owned()));
    let again = ready.start(ANNA, &order, &files[0]).await;
    assert_eq!(again, (200, started.clone()));
    assert_eq!(ready.started().await, 1);
    let (_, list) = ready.list(ANNA, &order).await;
    assert_eq!(list["files"][0]["open_until"], started["open_until"]);
    assert_eq!(list["files"][1]["open_until"], Value::Null);
    let log = "SELECT concat_ws(' ', kind, action) FROM kernel.change WHERE kind LIKE 'download.%' ORDER BY id";
    let log = ready.shop.texts(log).await;
    let expected = [
        "download.variant created",
        "download.variant created",
        "download.start started",
    ];
    assert_eq!(log, expected);

    // Nobody else, and nothing else.
    assert_eq!(ready.read(("Visitor", BEN), &address, None).await.0, 404);
    let second = ready.address(&files[1]).await;
    assert_eq!(ready.read(anna, &second, None).await.0, 404);
    let unknown = ready.start(BEN, &order, &files[0]).await;
    assert_eq!(unknown.0, 404, "{unknown:?}");
    assert_eq!(ready.list(BEN, &order).await.0, 404);
    for file in [&*other[0], "999"] {
        let (status, answer) = ready.start(ANNA, &order, file).await;
        assert_eq!(status, 404, "{answer}");
    }

    // A day later, it must be started again.
    ready.next_day().await;
    assert_eq!(ready.read(anna, &address, None).await.0, 404);
    assert_eq!(ready.start(ANNA, &order, &files[0]).await.0, 200);
    assert_eq!(ready.started().await, 2);
}

#[sqlx::test]
async fn the_limits_end_the_downloads(db: PgPool) {
    let ready = ready(&db, Vec::new()).await;
    let limits = json!({"downloads": 1, "days": 30});
    let (book, files) = ready.book("BOOK", &["one", "two"], limits).await;
    // Two pieces, so two downloads of each file.
    let order = ready.buy(ANNA, &[(&book, 2)], "test").await;
    let left = async |place: usize| {
        let (_, list) = ready.list(ANNA, &order).await;
        list["files"][place]["left"].clone()
    };
    for rest in [1, 0] {
        assert_eq!(ready.start(ANNA, &order, &files[0]).await.0, 200);
        assert_eq!(left(0).await, json!(rest));
        ready.next_day().await;
    }
    let (status, answer) = ready.start(ANNA, &order, &files[0]).await;
    assert_eq!(status, 409, "{answer}");
    assert_eq!(left(1).await, json!(2));

    // An open download goes on after the last day, but a new one cannot start.
    assert_eq!(ready.start(ANNA, &order, &files[1]).await.0, 200);
    let later = "UPDATE sales.purchase SET finished_at = finished_at - interval '30 days'";
    ready.sql(later).await;
    assert_eq!(ready.start(ANNA, &order, &files[1]).await.0, 200);
    let address = ready.address(&files[1]).await;
    let read = ready.read(("Visitor", ANNA), &address, None).await;
    assert_eq!(read, (200, "two".to_owned()));
    ready.next_day().await;
    let (status, answer) = ready.start(ANNA, &order, &files[1]).await;
    assert_eq!(status, 409, "{answer}");
    assert_eq!(ready.started().await, 3);

    // Staff help a buyer who has lost everything.
    let renewal = format!("orders/{}/renewal", order.id);
    assert_eq!(ready.staff("POST", &renewal, json!({})).await.0, 200);
    assert_eq!(left(0).await, json!(2));
    let (_, list) = ready.list(ANNA, &order).await;
    let days = "SELECT count(*) FROM download.renewal
         WHERE renewed_at + interval '30 days' = '{}'::timestamptz";
    let ends = list["files"][0]["ends_at"].as_str().unwrap();
    assert_eq!(ready.shop.number(&days.replace("{}", ends)).await, 1);
    assert_eq!(ready.start(ANNA, &order, &files[0]).await.0, 200);
    assert_eq!(left(0).await, json!(1));
    // Once more, from now.
    assert_eq!(ready.staff("POST", &renewal, json!({})).await.0, 200);
    assert_eq!(left(0).await, json!(2));
    let (status, all) = ready
        .staff("GET", &format!("orders/{}/files", order.id), Value::Null)
        .await;
    assert_eq!(status, 200, "{all}");
    let started = all["started"].as_array().unwrap();
    let started: Vec<_> = started
        .iter()
        .map(|one| one["file"].as_str().unwrap())
        .collect();
    assert_eq!(started, [&files[0], &files[0], &files[1], &files[0]]);
    assert_eq!(all["files"].as_array().unwrap().len(), 2);
}

#[sqlx::test]
async fn no_file_without_money(db: PgPool) {
    let bank = Arc::new(Bank::default());
    let more: Vec<Box<dyn Module>> = vec![Box::new(WithBank(Arc::clone(&bank)))];
    let ready = ready(&db, more).await;
    let (book, files) = ready.book("BOOK", &["one"], json!({"downloads": 1})).await;
    let file = &files[0];
    let taken = "SELECT count(*) FROM payment.move WHERE kind = 'capture' AND state = 'done'";

    // Held money is taken first.
    let order = ready.buy(ANNA, &[(&book, 1)], "bank").await;
    for problem in ["no answer", "refuse"] {
        *bank.0.lock().unwrap() = Some(problem);
        let (status, answer) = ready.start(ANNA, &order, file).await;
        assert_eq!(status, 409, "{answer}");
        assert_eq!(ready.started().await, 0);
        assert_eq!(ready.shop.number(taken).await, 0);
        // The job asks for the first one again.
        ready
            .sql("UPDATE payment.move SET state = 'refused' WHERE state NOT IN ('done', 'refused')")
            .await;
    }
    // A mistake takes nothing.
    let (_, other) = ready.book("OTHER", &["other"], json!({})).await;
    assert_eq!(ready.start(ANNA, &order, &other[0]).await.0, 404);
    assert_eq!(ready.shop.number(taken).await, 0);
    assert_eq!(ready.start(ANNA, &order, file).await.0, 200);
    assert_eq!(ready.shop.number(taken).await, 1);

    // At the door, nobody has paid yet. It is for shipped goods only, but staff can change the product later.
    let door = ready.shop.sold("DOOR", "5", json!({})).await;
    ready.shop.put_in(BEN, &door, 1).await;
    ready.shop.to_paris(BEN).await;
    let order = ready.buy(BEN, &[], "cash_on_delivery").await;
    let change = format!("UPDATE catalog.variant SET delivery = 'download' WHERE id = {door}");
    ready.sql(&change).await;
    let file = &ready.upload("door.pdf", "door").await;
    let set = json!({"files": [file], "downloads": 1});
    assert_eq!(ready.set(&door, set).await.0, 200);
    let (status, answer) = ready.start(BEN, &order, file).await;
    assert_eq!(status, 409, "{answer}");
    let payment = "SELECT max(id) FROM payment.payment";
    let payment = ready.shop.number(payment).await;
    let staff = Some(("Authorization", &*ready.staff));
    let receive = format!("admin/payment/payments/{payment}/receive");
    let (status, answer) = ready
        .shop
        .request(
            staff,
            "POST",
            &receive,
            None,
            &json!({"amount": euro("10")}),
        )
        .await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(ready.start(BEN, &order, file).await.0, 200);

    // A part of the money goes back, and then all of it.
    ready.next_day().await;
    let renewal = format!("orders/{}/renewal", order.id);
    assert_eq!(ready.staff("POST", &renewal, json!({})).await.0, 200);
    let refunds = format!("admin/payment/payments/{payment}/refunds");
    for (amount, expected) in [("4", 200), ("6", 409)] {
        let refund = json!({"amount": euro(amount), "note": "sorry"});
        let (status, answer) = ready
            .shop
            .request(staff, "POST", &refunds, None, &refund)
            .await;
        assert_eq!(status, 200, "{answer}");
        support::work(&ready.shop).await;
        let (status, answer) = ready.start(BEN, &order, file).await;
        assert_eq!(status, expected, "{answer}");
        ready.next_day().await;
        ready.sql("DELETE FROM download.start").await;
    }

    // Nothing to pay.
    let (free, gift) = free(&ready).await;
    let order = ready.buy(ANNA, &[(&free, 1)], "test").await;
    assert_eq!(ready.start(ANNA, &order, &gift).await.0, 200);
}

#[sqlx::test]
async fn a_cancelled_order_gives_nothing(db: PgPool) {
    let ready = ready(&db, Vec::new()).await;
    let (book, files) = ready.book("BOOK", &["one"], json!({})).await;
    let first = ready.buy(ANNA, &[(&book, 1)], "test").await;
    let second = ready.buy(ANNA, &[(&book, 1)], "test").await;
    let address = ready.address(&files[0]).await;
    let anna = ("Visitor", ANNA);
    let staff = Some(("Authorization", &*ready.staff));
    let cancel = async |id: &str| {
        let address = format!("admin/sales/orders/{id}/cancel");
        let reason = json!({"reason": "other"});
        let answer = ready
            .shop
            .request(staff, "POST", &address, None, &reason)
            .await;
        assert_eq!(answer.0, 200, "{answer:?}");
    };
    assert_eq!(ready.start(ANNA, &first, &files[0]).await.0, 200);
    assert_eq!(ready.start(ANNA, &second, &files[0]).await.0, 200);
    cancel(&first.id).await;
    assert_eq!(ready.start(ANNA, &first, &files[0]).await.0, 409);
    assert_eq!(
        ready.list(ANNA, &first).await,
        (200, json!({"files": [], "time_zone": "UTC"}))
    );
    // The other order still has it.
    assert_eq!(ready.read(anna, &address, None).await.0, 200);
    cancel(&second.id).await;
    // At once, although the download was open for a day.
    assert_eq!(ready.read(anna, &address, None).await.0, 404);
    let renewal = format!("orders/{}/renewal", second.id);
    assert_eq!(ready.staff("POST", &renewal, json!({})).await.0, 409);
}

/// A product that costs nothing, with one file. Its orders have no payment.
async fn free(ready: &Ready) -> (String, String) {
    let more = json!({"delivery": "download"});
    let free = ready.shop.sold("FREE", "0", more).await;
    let gift = ready.upload("gift.pdf", "for you").await;
    let set = json!({"files": [gift], "downloads": 1});
    assert_eq!(ready.set(&free, set).await.0, 200);
    (free, gift)
}

#[sqlx::test]
async fn many_at_once_count_once(db: PgPool) {
    let ready = Arc::new(ready(&db, Vec::new()).await);
    let (book, files) = ready.book("BOOK", &["one"], json!({"downloads": 1})).await;
    let (free, gift) = free(&ready).await;
    let paid = ready.buy(ANNA, &[(&book, 1)], "test_hold").await;
    let free = ready.buy(ANNA, &[(&free, 1)], "test").await;
    for (round, (order, file)) in [(paid, files[0].clone()), (free, gift)]
        .into_iter()
        .enumerate()
    {
        let order = Arc::new(order);
        let mut callers = JoinSet::new();
        for _ in 0..20 {
            let (ready, order, file) = (Arc::clone(&ready), Arc::clone(&order), file.clone());
            callers.spawn(async move { ready.start(ANNA, &order, &file).await });
        }
        let answers = callers.join_all().await;
        for answer in &answers {
            assert_eq!((answer.0, answer), (200, &answers[0]));
        }
        let count = i64::try_from(round).unwrap() + 1;
        assert_eq!(ready.started().await, count);
        let log = "SELECT count(*) FROM kernel.change WHERE kind = 'download.start'";
        assert_eq!(ready.shop.number(log).await, count);
    }
    let taken = "SELECT count(*) FROM payment.move WHERE kind = 'capture'";
    assert_eq!(ready.shop.number(taken).await, 1);
}

#[sqlx::test]
async fn an_order_is_cancelled_while_its_download_starts(db: PgPool) {
    let ready = Arc::new(ready(&db, Vec::new()).await);
    let (free, gift) = free(&ready).await;
    let order = ready.buy(ANNA, &[(&free, 1)], "test").await;
    let mut other = db.begin().await.unwrap();
    let cancel = "UPDATE sales.purchase SET state = 'cancelled', cancel_reason = 'other'";
    sqlx::raw_sql(cancel).execute(&mut *other).await.unwrap();
    let own = Arc::clone(&ready);
    let start = tokio::spawn(async move { own.start(ANNA, &order, &gift).await });
    let waiting = "SELECT count(*) FROM pg_stat_activity
         WHERE datname = current_database() AND wait_event_type = 'Lock'";
    for round in 0.. {
        if ready.shop.number(waiting).await > 0 {
            break;
        }
        assert!(round < 500 && !start.is_finished(), "it does not wait");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    other.commit().await.unwrap();
    let (status, answer) = start.await.unwrap();
    assert_eq!(status, 409, "{answer}");
    assert_eq!(ready.started().await, 0);
}

#[sqlx::test]
async fn old_orders_keep_their_limits_and_get_new_files(db: PgPool) {
    let ready = ready(&db, Vec::new()).await;
    let more = json!({"delivery": "download"});
    let book = ready.shop.sold("BOOK", "10", more).await;
    // Bought before it had any files.
    let early = ready.buy(BEN, &[(&book, 1)], "test").await;
    let first = ready.upload("v1.pdf", "version 1").await;
    let set = json!({"files": [first], "downloads": 3, "days": 10});
    assert_eq!(ready.set(&book, set).await.0, 200);
    let old = ready.buy(ANNA, &[(&book, 1)], "test").await;
    for (version, downloads) in [("1", Value::Null), ("2", json!(1))] {
        let set = json!({"version": version, "files": [first], "downloads": downloads});
        assert_eq!(ready.set(&book, set).await.0, 200);
    }
    let new = ready.buy(ANNA, &[(&book, 1)], "test").await;
    for (guest, order, left, ends) in [
        (BEN, &early, 3, true),
        (ANNA, &old, 3, true),
        (ANNA, &new, 1, false),
    ] {
        let (_, list) = ready.list(guest, order).await;
        assert_eq!(list["files"][0]["left"], json!(left), "{list}");
        assert_eq!(list["files"][0]["ends_at"].is_string(), ends, "{list}");
    }

    // Everybody gets the second version, with its own count.
    assert_eq!(ready.start(ANNA, &new, &first).await.0, 200);
    let anna = ("Visitor", ANNA);
    let old_address = ready.address(&first).await;
    assert_eq!(ready.read(anna, &old_address, None).await.0, 200);
    let second = ready.upload("v2.pdf", "version 2").await;
    let set = json!({"version": "3", "files": [second], "downloads": 1});
    assert_eq!(ready.set(&book, set).await.0, 200);
    assert_eq!(ready.read(anna, &old_address, None).await.0, 404);
    assert_eq!(ready.start(ANNA, &new, &first).await.0, 404);
    let (status, started) = ready.start(ANNA, &new, &second).await;
    assert_eq!(status, 200, "{started}");
    let address = started["address"].as_str().unwrap();
    let read = ready.read(anna, address, None).await;
    assert_eq!(read, (200, "version 2".to_owned()));
    let uses = "SELECT uses::bigint FROM kernel.file ORDER BY id";
    let uses = [
        ready.shop.number(uses).await,
        ready.shop.number(&format!("{uses} OFFSET 1")).await,
    ];
    assert_eq!(uses, [0, 1]);

    // A product that is no longer sold.
    let archive = json!({"id": "1", "version": "2", "state": "archived"});
    ready.shop.run::<SetProductState>(archive).await.unwrap();
    assert_eq!(ready.start(BEN, &early, &second).await.0, 200);
}

#[sqlx::test]
async fn staff_set_the_files(db: PgPool) {
    let ready = ready(&db, Vec::new()).await;
    let (book, files) = ready
        .book("BOOK", &["one", "two"], json!({"days": 5}))
        .await;
    let more = json!({"delivery": "download"});
    let other = ready.shop.sold("OTHER", "10", more).await;
    let shirt = ready.shop.sold("SHIRT", "10", json!({})).await;
    let new = ready.upload("three.pdf", "three").await;
    let address = format!("variants/{book}");

    let (status, read) = ready.staff("GET", &address, Value::Null).await;
    assert_eq!(status, 200, "{read}");
    assert_eq!((&read["version"], &read["days"]), (&json!("1"), &json!(5)));
    assert_eq!(read["downloads"], Value::Null);
    assert_eq!(read["files"][1]["id"], json!(files[1]));
    let nothing = format!("variants/{other}");
    assert_eq!(ready.staff("GET", &nothing, Value::Null).await.0, 404);

    for (variant, body, field, code) in [
        (
            &book,
            json!({"version": "1", "files": [files[0], files[0]]}),
            "files[1]",
            "repeated",
        ),
        (
            &book,
            json!({"version": "1", "files": [], "downloads": 0}),
            "downloads",
            "invalid",
        ),
        (
            &book,
            json!({"version": "1", "files": [], "days": 3651}),
            "days",
            "invalid",
        ),
        (
            &book,
            json!({"version": "1", "files": [files[0], "999"]}),
            "files[1]",
            "not_found",
        ),
        (
            &other,
            json!({"files": [new, files[0]]}),
            "files[1]",
            "taken",
        ),
        (
            &book,
            json!({"version": "1", "files": vec!["1"; 101]}),
            "files",
            "too_many",
        ),
    ] {
        let (status, answer) = ready.set(variant, body).await;
        assert_eq!(status, 422, "{answer}");
        assert!(
            mistakes(&answer).contains(&format!("{field} {code}")),
            "{answer}"
        );
    }
    for (variant, body, expected) in [
        ("999", json!({"files": []}), 404),
        (&*other, json!({"version": "1", "files": []}), 404),
        (&shirt, json!({"files": [new]}), 409),
        (&book, json!({"files": []}), 409),
        (&book, json!({"version": "7", "files": []}), 409),
    ] {
        let (status, answer) = ready.set(variant, body).await;
        assert_eq!(status, expected, "{answer}");
    }
    // Nothing of this was saved.
    assert_eq!(ready.staff("GET", &address, Value::Null).await, (200, read));

    // The same again changes nothing. Another order does.
    let same = json!({"version": "1", "files": files, "days": 5});
    assert_eq!(ready.set(&book, same).await, (200, json!({"version": "1"})));
    let turned = json!({"version": "1", "files": [new, files[1], files[0]], "days": 5});
    assert_eq!(
        ready.set(&book, turned).await,
        (200, json!({"version": "2"}))
    );
    let (_, read) = ready.staff("GET", &address, Value::Null).await;
    let found = read["files"].as_array().unwrap().iter();
    let found: Vec<_> = found.map(|file| file["id"].as_str().unwrap()).collect();
    assert_eq!(found, [&new, &files[1], &files[0]]);
    let limits = "SELECT count(*) FROM download.limits";
    assert_eq!(ready.shop.number(limits).await, 1);

    // Only a caller with the permission reads the files, and sends them.
    let file = ready.address(&files[0]).await;
    let staff = ("Authorization", &*ready.staff);
    assert_eq!(ready.read(staff, &file, None).await.0, 200);
    let order = ready.buy(ANNA, &[(&book, 1)], "test").await;
    let viewer = key(&ready.shop, &["download.view"]).await;
    let viewer = ("Authorization", &*viewer);
    assert_eq!(ready.read(viewer, &file, None).await.0, 404);
    let own = format!("admin/download/orders/{}", order.id);
    let set = format!("admin/download/{address}");
    for (who, method, address, expected) in [
        (viewer, "GET", set.clone(), 200),
        (viewer, "GET", format!("{own}/files"), 200),
        (viewer, "PUT", set.clone(), 403),
        (viewer, "POST", format!("{own}/renewal"), 403),
        (("Visitor", ANNA), "GET", set, 401),
        (("Visitor", ANNA), "GET", format!("{own}/files"), 401),
    ] {
        let body = json!({"files": []});
        let body = if method == "PUT" { body } else { json!({}) };
        let body = if method == "GET" { Value::Null } else { body };
        let answer = ready
            .shop
            .request(Some(who), method, &address, None, &body)
            .await;
        assert_eq!(answer.0, expected, "{method} {address} {answer:?}");
    }
}

#[sqlx::test]
async fn one_of_many_people_sets_the_files(db: PgPool) {
    let ready = Arc::new(ready(&db, Vec::new()).await);
    let more = json!({"delivery": "download"});
    let book = ready.shop.sold("BOOK", "10", more).await;
    let file = ready.upload("one.pdf", "one").await;
    // The first files, and then a change.
    for (round, version) in [(0, Value::Null), (1, json!("1"))] {
        let mut people = JoinSet::new();
        for person in 1..=10 {
            let set = json!({"version": version, "files": [file], "days": round * 10 + person});
            let (ready, book) = (Arc::clone(&ready), book.clone());
            people.spawn(async move { ready.set(&book, set).await.0 });
        }
        let mut answers = people.join_all().await;
        answers.sort_unstable();
        assert_eq!(answers[0], 200);
        assert_eq!(answers[1..], [409; 9]);
    }
    let uses = "SELECT uses::bigint FROM kernel.file";
    assert_eq!(ready.shop.number(uses).await, 1);
}
