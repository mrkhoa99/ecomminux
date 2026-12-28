//! Taking and refunding money. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx};
use payment::api::{MoveAnswer, MoveKind, NewPayment, NewRefund, refund};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::Fault::{HoldAfter, HoldBefore, LostAnswer, LostRequest};
use support::{Shop, TEST, euro, mistakes, money, new, shop};

fn waiting() -> MoveAnswer {
    MoveAnswer::Waiting {
        reference: "w".to_owned(),
    }
}

async fn changes(shop: &Shop) -> Vec<String> {
    let all = shop.changes().await;
    all.into_iter()
        .filter(|one| !one.starts_with("payment ") && !one.starts_with("market "))
        .collect()
}

#[sqlx::test]
async fn refunds_never_exceed_the_payment(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.paid("a/1").await;
    let start = "0.00 held, 12.00 taken, 0.00 refunding, 0.00 refunded, 12.00 refundable";
    assert_eq!(shop.sums(id).await, start);
    assert_eq!(shop.refund(id, "5.00").await, (200, json!({"id": "1"})));
    // It counts before the provider was asked.
    assert_eq!(shop.bank.requests(), "");
    let open = "0.00 held, 12.00 taken, 5.00 refunding, 0.00 refunded, 7.00 refundable";
    assert_eq!(shop.sums(id).await, open);
    let (status, answer) = shop.refund(id, "7.01").await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec!["amount too_much".to_owned()])
    );
    assert!(answer.to_string().contains("7.00"), "{answer}");
    shop.work_now().await;
    let done = "0.00 held, 12.00 taken, 0.00 refunding, 5.00 refunded, 7.00 refundable";
    assert_eq!(shop.sums(id).await, done);
    assert_eq!(shop.refund(id, "7.01").await.0, 422);
    assert_eq!(shop.refund(id, "7.00").await.0, 200);
    assert_eq!(shop.refund(id, "0.01").await.0, 422);
    shop.work_now().await;
    let all = "0.00 held, 12.00 taken, 0.00 refunding, 12.00 refunded, 0.00 refundable";
    assert_eq!(shop.sums(id).await, all);
    let key = shop.key_of(id).await;
    let refund = |minor| (key.clone(), MoveKind::Refund, minor);
    assert_eq!(shop.bank.moved(), [refund(500), refund(700)]);
    assert_eq!(shop.bank.requests(), "move move");
    let expected = [
        "refund 1 created",
        "refund 1 done",
        "refund 2 created",
        "refund 2 done",
    ];
    assert_eq!(changes(&shop).await, expected);
    // The payment itself is as before.
    assert_eq!(shop.state(id).await, "approved");
}

#[sqlx::test]
async fn wrong_refunds(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.paid("a/1").await;
    let euros = money("1.00", "EUR");
    let long = "x".repeat(201);
    for (body, expected) in [
        (json!({"amount": money("0.00", "EUR")}), "amount invalid"),
        (json!({"amount": money("-1.00", "EUR")}), "amount invalid"),
        (
            json!({"amount": money("1", "JPY")}),
            "amount wrong_currency",
        ),
        (json!({"amount": euros, "note": " "}), "note invalid"),
        (json!({"amount": euros, "note": long}), "note invalid"),
        (
            json!({"amount": euros, "reference": "a"}),
            "reference not_used",
        ),
    ] {
        let (status, answer) = shop.move_with(id, "refunds", &body).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec![expected.to_owned()]),
            "{body}"
        );
    }
    let body = json!({"amount": euros});
    assert_eq!(shop.move_with(99, "refunds", &body).await.0, 404);
    assert_eq!(shop.get("/payments/99/money").await.0, 404);
    // No money is there for these.
    for token in ["no", "wait"] {
        let other = shop.buy(new(&format!("b/{token}"), token)).await.unwrap();
        assert_eq!(shop.refund(other, "1.00").await.0, 409);
        shop.settle(other).await;
        assert_eq!(shop.refund(other, "1.00").await.0, 409);
        let nothing = "0.00 held, 0.00 taken, 0.00 refunding, 0.00 refunded, 0.00 refundable";
        assert_eq!(shop.sums(other).await, nothing);
    }
    shop.bank.can_refund.store(false, Ordering::Relaxed);
    assert_eq!(shop.refund(id, "1.00").await.0, 409);
    assert_eq!(shop.number("SELECT count(*) FROM payment.move").await, 0);

    // Each has its own permission.
    let viewer = shop
        .app(&["payment.view", "payment.edit", "payment.receive"])
        .await;
    for what in ["refunds", "capture"] {
        let address = format!("/payments/{id}/{what}");
        assert_eq!(
            shop.send(&viewer, "POST", &address, Some(&body)).await.0,
            403
        );
    }
    let address = format!("/payments/{id}/money");
    assert_eq!(shop.send("", "GET", &address, None).await.0, 401);
    assert_eq!(shop.send(&viewer, "GET", &address, None).await.0, 200);
}

/// SC-002
#[sqlx::test]
async fn a_hundred_refunds_at_once(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let id = shop.paid("a/1").await;
    let all = (0..100).map(|_| {
        let own = Arc::clone(&shop);
        tokio::spawn(async move { own.refund(id, "12.00").await.0 })
    });
    let mut good = 0;
    for one in all.collect::<Vec<_>>() {
        match one.await.unwrap() {
            200 => good += 1,
            status => assert_eq!(status, 422),
        }
    }
    assert_eq!(good, 1);
    shop.work_now().await;
    assert_eq!(shop.bank.moved().len(), 1);
}

#[sqlx::test]
async fn a_bank_without_an_answer(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.paid("a/1").await;
    shop.bank.fail(&[LostAnswer, LostRequest]);
    shop.refund(id, "12.00").await;
    for _ in 0..2 {
        shop.work().await;
        assert_eq!(shop.moves(id).await, ["refund 12.00 sent"]);
        assert_eq!(shop.refund(id, "1.00").await.0, 422);
    }
    shop.work().await;
    assert_eq!(shop.moves(id).await, ["refund 12.00 done"]);
    assert_eq!(shop.bank.requests(), "move find_move find_move");
    assert_eq!(shop.bank.moved().len(), 1);

    // It never heard of this one, so the shop sends it again.
    let id = shop.paid("a/2").await;
    shop.bank.fail(&[LostRequest]);
    shop.refund(id, "1.00").await;
    shop.work().await;
    shop.work().await;
    assert_eq!(shop.moves(id).await, ["refund 1.00 done"]);
    assert_eq!(shop.bank.requests(), "move find_move move");
}

/// The program ends while the bank works.
#[sqlx::test]
async fn a_crash(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    for fault in [HoldAfter, HoldBefore] {
        let id = shop.paid(&format!("a/{fault:?}")).await;
        shop.bank.fail(&[fault]);
        shop.refund(id, "2.00").await;
        let own = Arc::clone(&shop);
        let job = tokio::spawn(async move { own.work_now().await });
        while !shop.bank.faults.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        assert_eq!(shop.moves(id).await, ["refund 2.00 sent"]);
        job.abort();
        let _ = job.await;
        shop.bank.requests();
        // Another worker takes the job, but the first one may still be at work.
        shop.work().await;
        assert_eq!(shop.bank.requests(), "");
        assert_eq!(shop.moves(id).await, ["refund 2.00 sent"]);
        shop.sql("UPDATE payment.move SET busy_until = now()").await;
        shop.work().await;
        assert_eq!(shop.moves(id).await, ["refund 2.00 done"]);
        let key = shop.key_of(id).await;
        let moved = shop.bank.moved().into_iter();
        assert_eq!(moved.filter(|one| one.0 == key).count(), 1);
    }
}

#[sqlx::test]
async fn a_refused_refund_can_be_tried_again(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.paid("a/1").await;
    shop.bank
        .next
        .lock()
        .unwrap()
        .push_back(MoveAnswer::Refused);
    shop.refund(id, "12.00").await;
    shop.work_now().await;
    assert_eq!(shop.moves(id).await, ["refund 12.00 refused"]);
    let start = "0.00 held, 12.00 taken, 0.00 refunding, 0.00 refunded, 12.00 refundable";
    assert_eq!(shop.sums(id).await, start);
    assert_eq!(shop.refund(id, "12.00").await.0, 200);
    shop.work_now().await;
    assert_eq!(
        shop.moves(id).await,
        ["refund 12.00 refused", "refund 12.00 done"]
    );
    let expected = [
        "refund 1 created",
        "refund 1 refused",
        "refund 2 created",
        "refund 2 done",
    ];
    assert_eq!(changes(&shop).await, expected);
    assert_eq!(
        shop.number("SELECT count(*) FROM kernel.job WHERE kind = 'payment.finish_move'")
            .await,
        0
    );
}

#[sqlx::test]
async fn a_bank_that_needs_time(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.paid("a/1").await;
    shop.bank.next.lock().unwrap().push_back(waiting());
    shop.refund(id, "3.00").await;
    for _ in 0..3 {
        shop.work().await;
        assert_eq!(shop.moves(id).await, ["refund 3.00 waiting"]);
    }
    let open = "0.00 held, 12.00 taken, 3.00 refunding, 0.00 refunded, 9.00 refundable";
    assert_eq!(shop.sums(id).await, open);
    shop.bank.change_moves(|ask, answer| {
        let reference = "w".to_owned();
        *answer = MoveAnswer::Done {
            reference,
            amount: ask.amount,
        };
    });
    shop.work().await;
    assert_eq!(shop.moves(id).await, ["refund 3.00 done"]);
    assert_eq!(changes(&shop).await, ["refund 1 created", "refund 1 done"]);
    assert_eq!(shop.bank.requests(), "move find_move find_move find_move");
}

/// None of these may count as a result, and the shop keeps asking.
#[sqlx::test]
async fn answers_with_a_mistake(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.paid("a/1").await;
    shop.bank.next.lock().unwrap().push_back(MoveAnswer::Done {
        reference: "first".to_owned(),
        amount: euro(100),
    });
    shop.refund(id, "1.00").await;
    shop.work().await;
    let done = |reference: &str, minor| MoveAnswer::Done {
        reference: reference.to_owned(),
        amount: euro(minor),
    };
    shop.bank.next.lock().unwrap().push_back(waiting());
    shop.refund(id, "2.00").await;
    shop.work().await;
    for wrong in [
        done("w", 199),
        done("w", 201),
        done("", 200),
        done("a\nb", 200),
        done(&"x".repeat(201), 200),
        done("first", 200),
        done("other", 200),
    ] {
        shop.bank.change_moves(|ask, answer| {
            if ask.amount == euro(200) {
                *answer = wrong.clone();
            }
        });
        shop.work().await;
        assert_eq!(
            shop.moves(id).await,
            ["refund 1.00 done", "refund 2.00 waiting"],
            "{wrong:?}"
        );
    }
    shop.bank.change_moves(|ask, answer| {
        if ask.amount == euro(200) {
            *answer = done("w", 200);
        }
    });
    shop.work().await;
    assert_eq!(
        shop.moves(id).await,
        ["refund 1.00 done", "refund 2.00 done"]
    );
}

/// Without an earlier reference, nothing else can refuse these.
#[sqlx::test]
async fn first_answers_with_a_mistake(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.paid("a/1").await;
    let done = |reference: &str| MoveAnswer::Done {
        reference: reference.to_owned(),
        amount: euro(100),
    };
    shop.bank.next.lock().unwrap().push_back(done("first"));
    shop.refund(id, "1.00").await;
    shop.work().await;
    let mut expected = vec!["refund 1.00 done"];
    for wrong in ["", "a\nb", &"x".repeat(201), "first"] {
        shop.bank.next.lock().unwrap().push_back(done(wrong));
        assert_eq!(shop.refund(id, "1.00").await.0, 200);
        shop.work().await;
        expected.push("refund 1.00 sent");
        assert_eq!(shop.moves(id).await, expected, "{wrong:?}");
    }
    // The same reference is fine for another payment.
    let other = shop.paid("a/2").await;
    shop.bank.next.lock().unwrap().push_back(done("first"));
    shop.refund(other, "1.00").await;
    shop.work().await;
    assert_eq!(shop.moves(other).await, ["refund 1.00 done"]);
}

/// The bank knew it before, so sending it again could pay twice.
#[sqlx::test]
async fn a_bank_that_forgets(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.paid("a/1").await;
    shop.bank.next.lock().unwrap().push_back(waiting());
    shop.refund(id, "3.00").await;
    shop.work().await;
    shop.bank.forget_moves();
    for _ in 0..2 {
        shop.work().await;
        assert_eq!(shop.moves(id).await, ["refund 3.00 waiting"]);
    }
    assert_eq!(shop.bank.requests(), "move find_move find_move");
}

/// One worker is so slow that another one gets the result first.
#[sqlx::test]
async fn an_answer_that_comes_too_late(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    for (place, late) in [waiting(), MoveAnswer::Refused].into_iter().enumerate() {
        let id = shop.paid(&format!("a/{place}")).await;
        shop.bank.next.lock().unwrap().push_back(late);
        shop.bank.fail(&[HoldAfter]);
        shop.refund(id, "2.00").await;
        let own = Arc::clone(&shop);
        let slow = tokio::spawn(async move { own.work_now().await });
        while !shop.bank.faults.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        shop.bank.change_moves(|ask, answer| {
            let (reference, amount) = (format!("m-{}", ask.key), ask.amount);
            *answer = MoveAnswer::Done { reference, amount };
        });
        shop.sql("UPDATE payment.move SET busy_until = now() WHERE busy_until IS NOT NULL")
            .await;
        shop.work().await;
        assert_eq!(shop.moves(id).await, ["refund 2.00 done"]);
        shop.bank.release.add_permits(1);
        slow.await.unwrap();
        assert_eq!(shop.moves(id).await, ["refund 2.00 done"]);
    }
    let results =
        "SELECT count(*) FROM kernel.change WHERE kind = 'payment.refund' AND action <> 'created'";
    assert_eq!(shop.number(results).await, 2);
}

#[sqlx::test]
async fn money_that_is_held_first(db: PgPool) {
    let shop = shop(&db).await;
    let before = shop.paid("a/1").await;
    shop.bank.holds_first.store(true, Ordering::Relaxed);
    let id = shop.paid("a/2").await;
    let held = "12.00 held, 0.00 taken, 0.00 refunding, 0.00 refunded, 0.00 refundable";
    assert_eq!(shop.sums(id).await, held);
    assert_eq!(shop.refund(id, "1.00").await.0, 409);
    // The older payment is taken already, and the provider cannot change this.
    assert!(
        shop.sums(before)
            .await
            .starts_with("0.00 held, 12.00 taken")
    );
    let some = |amount: &str| json!({"amount": money(amount, "EUR")});
    assert_eq!(
        shop.move_with(before, "capture", &some("1.00")).await.0,
        409
    );
    assert_eq!(shop.move_with(id, "capture", &some("12.01")).await.0, 422);
    assert_eq!(shop.move_with(id, "capture", &some("0.00")).await.0, 422);
    assert_eq!(shop.move_with(99, "capture", &some("1.00")).await.0, 404);

    // The bank refuses the first try.
    shop.bank
        .next
        .lock()
        .unwrap()
        .push_back(MoveAnswer::Refused);
    assert_eq!(shop.move_with(id, "capture", &some("9.00")).await.0, 200);
    let open = "0.00 held, 0.00 taken, 0.00 refunding, 0.00 refunded, 0.00 refundable";
    assert_eq!(shop.sums(id).await, open);
    assert_eq!(shop.move_with(id, "capture", &some("1.00")).await.0, 409);
    assert_eq!(shop.refund(id, "1.00").await.0, 409);
    shop.work_now().await;
    assert_eq!(shop.sums(id).await, held);
    assert_eq!(shop.move_with(id, "capture", &some("9.00")).await.0, 200);
    shop.work_now().await;
    let taken = "0.00 held, 9.00 taken, 0.00 refunding, 0.00 refunded, 9.00 refundable";
    assert_eq!(shop.sums(id).await, taken);
    // Only once, also for the rest.
    assert_eq!(shop.move_with(id, "capture", &some("3.00")).await.0, 409);
    assert_eq!(shop.refund(id, "9.01").await.0, 422);
    assert_eq!(shop.refund(id, "9.00").await.0, 200);
    shop.work_now().await;
    let moves = [
        "capture 9.00 refused",
        "capture 9.00 done",
        "refund 9.00 done",
    ];
    assert_eq!(shop.moves(id).await, moves);
    let expected = [
        "capture 1 created",
        "capture 1 refused",
        "capture 2 created",
        "capture 2 done",
        "refund 3 created",
        "refund 3 done",
    ];
    assert_eq!(changes(&shop).await, expected);
}

#[sqlx::test]
async fn money_that_went_back_by_hand(db: PgPool) {
    let shop = shop(&db).await;
    let methods =
        json!({"version": "1", "methods": [{"provider": "cash_on_delivery", "name": "Cash"}]});
    assert_eq!(shop.put("/markets/1", &methods).await.0, 200);
    let cash = NewPayment {
        provider: "cash_on_delivery".to_owned(),
        token: None,
        ..new("a/1", "")
    };
    let id = shop.buy(cash).await.unwrap();
    assert_eq!(shop.refund(id, "1.00").await.0, 409);
    let exact = json!({"amount": money("12.00", "EUR")});
    assert_eq!(shop.move_with(id, "receive", &exact).await.0, 200);
    let body = json!({"amount": money("5.00", "EUR"), "reference": " cash 7 ", "note": " torn "});
    assert_eq!(shop.move_with(id, "refunds", &body).await.0, 200);
    // At once, without a job.
    assert_eq!(shop.moves(id).await, ["refund 5.00 done"]);
    let (_, answer) = shop.get(&format!("/payments/{id}/money")).await;
    let one = &answer["moves"][0];
    assert_eq!(
        (&one["reference"], &one["note"]),
        (&json!("cash 7"), &json!("torn"))
    );
    assert_eq!(changes(&shop).await, ["refund 1 created", "refund 1 done"]);
    assert_eq!(
        shop.number("SELECT count(*) FROM kernel.job WHERE kind = 'payment.finish_move'")
            .await,
        0
    );
    let (status, answer) = shop.move_with(id, "refunds", &body).await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec!["reference taken".to_owned()])
    );
    assert_eq!(shop.refund(id, "7.01").await.0, 422);
    assert_eq!(shop.refund(id, "4.00").await.0, 200);
    assert_eq!(shop.refund(id, "3.00").await.0, 200);
}

/// What another module does.
struct TakeBack {
    new: NewRefund,
    fail: bool,
}

impl Command for TakeBack {
    const NAME: &'static str = "test.take_back";
    const ACCESS: Access = Access::Public;
    type Output = i64;

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let id = refund(tx, &self.new).await?.id;
        match self.fail {
            true => Err(CommandError::Conflict("on purpose")),
            false => Ok(id),
        }
    }
}

#[sqlx::test]
async fn a_refund_with_another_change(db: PgPool) {
    let shop = shop(&db).await;
    let payment = shop.paid("a/1").await;
    for fail in [true, false] {
        let new = NewRefund {
            payment,
            amount: euro(1200),
            reference: None,
            note: None,
        };
        let result = shop.database.execute(&TEST, &TakeBack { new, fail }).await;
        assert_eq!(result.is_err(), fail);
        shop.work_now().await;
        assert_eq!(shop.bank.moved().len(), usize::from(!fail));
    }
}

/// As the guide says.
#[sqlx::test]
async fn the_test_providers(db: PgPool) {
    let shop = shop(&db).await;
    for (id, provider, steps) in [(1, "test", 1), (2, "test_hold", 2)] {
        let trial = json!({"market": "1", "provider": provider, "token": "approve", "amount": money("3.00", "EUR")});
        assert_eq!(shop.try_it(&trial).await.0, 200);
        shop.work_now().await;
        let body = json!({"amount": money("3.00", "EUR")});
        if provider == "test_hold" {
            assert_eq!(shop.refund(id, "1.00").await.0, 409);
            assert_eq!(shop.move_with(id, "capture", &body).await.0, 200);
            shop.work_now().await;
        }
        assert_eq!(shop.refund(id, "1.00").await.0, 200);
        shop.work_now().await;
        let sums = "0.00 held, 3.00 taken, 0.00 refunding, 1.00 refunded, 2.00 refundable";
        assert_eq!(shop.sums(id).await, sums);
        let (_, answer) = shop.get(&format!("/payments/{id}/money")).await;
        assert_eq!(answer["moves"].as_array().map(Vec::len), Some(steps));
        assert_ne!(answer["moves"][0]["reference"], Value::Null);
    }
}
