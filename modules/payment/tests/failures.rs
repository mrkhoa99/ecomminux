//! Story 2: a bank that fails, and a shop that stops, at every point. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::time::Duration;

use ecomminux_kernel::command::CommandError;
use payment::api::{Answer, Reason, settle};
use sqlx::postgres::PgPool;
use support::Fault::{HoldAfter, HoldBefore, LostAnswer, LostRequest};
use support::{Fault, Shop, new, shop, shop_with, word};

const BUSY_IS_OVER: &str =
    "UPDATE payment.payment SET busy_until = clock_timestamp() - interval '1 second'";

/// Asks the bank in a task, and gives the task when the bank has the request.
async fn ask(shop: &Arc<Shop>, id: i64) -> tokio::task::JoinHandle<String> {
    let before = shop.bank.requests.lock().unwrap().len();
    let own = Arc::clone(shop);
    let task = tokio::spawn(async move { own.state(id).await });
    for _ in 0..500 {
        if shop.bank.requests.lock().unwrap().len() > before {
            return task;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("nobody asked the bank");
}

#[sqlx::test]
async fn nothing_is_guessed(db: PgPool) {
    let shop = shop(&db).await;
    // The faults, and what the bank is asked with each call.
    for (place, (fault, calls)) in [
        (LostRequest, ["pay", "find pay"]),
        (LostAnswer, ["pay", "find"]),
    ]
    .into_iter()
    .enumerate()
    {
        for (token, last) in [("ok", "approved"), ("no", "declined not_enough_money")] {
            let id = shop.buy(new(&format!("{token}/{place}"), token)).await;
            let id = id.unwrap();
            shop.bank.fail(&[fault]);
            assert_eq!(shop.state(id).await, "sent");
            assert_eq!(shop.bank.requests(), calls[0]);
            // Asking for it can fail too.
            shop.bank.fail(&[LostRequest]);
            assert_eq!(shop.state(id).await, "sent");
            assert_eq!(shop.bank.requests(), "find");
            assert_eq!(shop.state(id).await, last);
            assert_eq!(shop.bank.requests(), calls[1]);
            assert_eq!(shop.state(id).await, last);
            assert_eq!(shop.bank.requests(), "");
        }
    }
    assert_eq!(shop.bank.paid(), ["ok/0", "ok/1"]);
    let changes = shop.changes().await;
    let of = |id: i64| {
        let begin = format!("payment {id} ");
        let own = changes.iter().filter_map(|text| text.strip_prefix(&begin));
        own.collect::<Vec<_>>()
    };
    assert_eq!(of(1), ["created", "approved"]);
    assert_eq!(of(2), ["created", "declined"]);
}

/// The program stops: its task ends, and nobody cleans up. Then only the worker does something.
#[sqlx::test]
async fn a_worker_finishes_after_a_crash(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    // Before the request.
    let id = shop.buy(new("a", "ok")).await.unwrap();
    assert_eq!(shop.work().await, 1);
    assert_eq!(shop.bank.requests(), "pay");
    assert_eq!(shop.state(id).await, "approved");
    // During the request, and after the bank has taken the money.
    for (purpose, fault, calls) in [("b", HoldBefore, "find pay"), ("c", HoldAfter, "find")] {
        let id = shop.buy(new(purpose, "ok")).await.unwrap();
        shop.bank.fail(&[fault]);
        let task = ask(&shop, id).await;
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        assert_eq!(shop.bank.requests(), "pay");
        // Perhaps the program only waits, so nobody else asks yet.
        assert_eq!(shop.work().await, 1);
        assert_eq!(shop.bank.requests(), "");
        let sql = format!(
            "SELECT round(extract(epoch FROM busy_until - changed_at))::bigint FROM payment.payment WHERE id = {id}"
        );
        assert_eq!(shop.number(&sql).await, 30);
        shop.sql(BUSY_IS_OVER).await;
        assert_eq!(shop.work().await, 1);
        assert_eq!(shop.bank.requests(), calls);
        assert_eq!(shop.state(id).await, "approved");
    }
    assert_eq!(shop.bank.paid(), ["a", "b", "c"]);
    assert_eq!(shop.number("SELECT count(*) FROM kernel.job").await, 0);
}

#[sqlx::test]
async fn the_job_tries_until_there_is_a_result(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.buy(new("a", "wait")).await.unwrap();
    for _ in 0..12 {
        assert_eq!(shop.work().await, 1);
    }
    let sql = "SELECT count(*) FROM kernel.job WHERE state = 'waiting'";
    assert_eq!(shop.number(sql).await, 1);
    let payment = shop.settle(id).await;
    assert_eq!(word(&payment), "waiting");
    assert_eq!(payment.url.as_deref(), Some("https://bank.example/7"));
    // The buyer never came back.
    shop.bank.change(|_, answer| {
        *answer = Answer::Declined {
            reference: None,
            reason: Reason::NotConfirmed,
        };
    });
    assert_eq!(shop.work().await, 1);
    let payment = shop.settle(id).await;
    assert_eq!(word(&payment), "declined not_confirmed");
    // The name at the bank stays, and the address is of no use now.
    assert!(payment.reference.is_some());
    assert_eq!(payment.url, None);
    assert_eq!(
        shop.changes().await[1..],
        [
            "payment 1 created",
            "payment 1 waiting",
            "payment 1 declined"
        ]
    );
}

/// None of these counts as paid or as declined.
#[sqlx::test]
async fn a_wrong_answer_is_no_answer(db: PgPool) {
    let shop = shop(&db).await;
    let mut last = 0;
    for token in [
        "less",
        "more",
        "yen",
        "no name",
        "long name",
        "control",
        "http",
        "script",
        "long url",
    ] {
        last = shop.buy(new(token, token)).await.unwrap();
        let payment = shop.settle(last).await;
        assert_eq!(word(&payment), "sent", "{token}");
        assert_eq!((payment.reference, payment.url), (None, None), "{token}");
        // Nobody has to wait before asking again.
        let sql = "SELECT count(*) FROM payment.payment WHERE busy_until IS NOT NULL";
        assert_eq!(shop.number(sql).await, 0, "{token}");
    }
    assert_eq!(last, 9);
    assert_eq!(shop.changes().await.len(), 10);
}

#[sqlx::test]
async fn a_reference_belongs_to_one_payment(db: PgPool) {
    let shop = shop(&db).await;
    let first = shop.buy(new("a", "same name")).await.unwrap();
    let second = shop.buy(new("b", "same name")).await.unwrap();
    assert_eq!(shop.state(first).await, "approved");
    assert_eq!(shop.state(second).await, "sent");
    // A name that changes means that there are two payments.
    let third = shop.buy(new("c", "wait")).await.unwrap();
    assert_eq!(shop.state(third).await, "waiting");
    let before = shop.settle(third).await.reference;
    shop.bank.change(|ask, answer| {
        if ask.token.reveal() == "wait" {
            *answer = Answer::Approved {
                reference: "another".to_owned(),
                amount: ask.amount,
            };
        }
    });
    let after = shop.settle(third).await;
    assert_eq!(
        (word(&after).as_str(), after.reference),
        ("waiting", before)
    );
}

/// The bank has lost a payment that it knew. Sending it again could take the money twice.
#[sqlx::test]
async fn a_payment_that_waits_is_never_sent_again(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.buy(new("a", "wait")).await.unwrap();
    assert_eq!(shop.state(id).await, "waiting");
    shop.sql("UPDATE payment.payment SET key = gen_random_uuid()")
        .await;
    shop.bank.requests();
    assert_eq!(shop.state(id).await, "waiting");
    assert_eq!(shop.bank.requests(), "find");
}

#[sqlx::test]
async fn the_first_result_stays(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let id = shop.buy(new("a", "ok")).await.unwrap();
    shop.bank.fail(&[HoldAfter]);
    // It gets "approved", but is so slow that somebody else asks meanwhile, and hears something else.
    let slow = ask(&shop, id).await;
    shop.sql(BUSY_IS_OVER).await;
    shop.bank.change(|_, answer| {
        *answer = Answer::Declined {
            reference: None,
            reason: Reason::Declined,
        };
    });
    assert_eq!(shop.state(id).await, "declined declined");
    shop.bank.release.add_permits(1);
    assert_eq!(slow.await.unwrap(), "declined declined");
    assert_eq!(
        shop.changes().await[1..],
        ["payment 1 created", "payment 1 declined"]
    );
}

/// A slow request without an answer does not end the time of the one after it.
#[sqlx::test]
async fn an_old_request_does_not_free_the_provider(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let id = shop.buy(new("a", "ok")).await.unwrap();
    shop.bank.fail(&[HoldBefore, Fault::Nothing, HoldAfter]);
    let old = ask(&shop, id).await;
    shop.sql(BUSY_IS_OVER).await;
    // It is told that the bank does not know the payment, and sends it again.
    let own = Arc::clone(&shop);
    let next = tokio::spawn(async move { own.state(id).await });
    while shop.bank.requests.lock().unwrap().len() < 3 {
        assert!(!next.is_finished(), "it did not ask the bank twice");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    shop.bank.release.add_permits(1);
    // The old one waits longest, so it goes first.
    assert_eq!(old.await.unwrap(), "sent");
    assert_eq!(shop.bank.requests(), "pay find pay");
    assert_eq!(shop.state(id).await, "sent");
    assert_eq!(shop.bank.requests(), "", "the provider was asked twice");
    shop.bank.release.add_permits(1);
    assert_eq!(next.await.unwrap(), "approved");
}

#[sqlx::test]
async fn a_payment_stays_open_without_its_provider(db: PgPool) {
    let before = shop(&db).await;
    let id = before.buy(new("a", "ok")).await.unwrap();
    // Staff take the method away. The payment goes on.
    let (_, now) = before.get("/markets/1").await;
    let none = serde_json::json!({"version": now["version"], "methods": []});
    assert_eq!(before.put("/markets/1", &none).await.0, 200);
    before.bank.fail(&[LostAnswer]);
    assert_eq!(before.state(id).await, "sent");
    // The next version of the shop is without the module.
    let after = shop_with(&db, |_| Vec::new()).await;
    let error = settle(&after.database, id).await.unwrap_err();
    assert!(matches!(error, CommandError::Internal(_)), "{error:?}");
    let sql = "SELECT count(*) FROM payment.payment WHERE state = 'sent' AND busy_until IS NULL";
    assert_eq!(after.number(sql).await, 1);
    assert_eq!(before.state(id).await, "approved");
}
