//! Notices of a provider. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::time::Duration;

use ecomminux_kernel::api::Message;
use payment::api::Answer;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::Fault::{HoldAfter, LostAnswer, LostRequest};
use support::{Shop, first_answer, mistakes, new, shop};

/// Something that a new job would find.
const JOBS: &str = "SELECT count(*) FROM kernel.job WHERE kind = 'payment.notice'";

/// The buyers have confirmed everything at the bank.
fn confirm(shop: &Shop) {
    shop.bank.change(|ask, answer| {
        if let Answer::Waiting { reference, .. } = answer {
            let (reference, amount) = (reference.clone(), ask.amount);
            *answer = Answer::Approved { reference, amount };
        }
    });
}

/// A payment that waits for its buyer, and its key.
async fn waiting(shop: &Shop, purpose: &str) -> (i64, String) {
    let id = shop.buy(new(purpose, "wait")).await.unwrap();
    assert_eq!(shop.state(id).await, "waiting");
    let key = shop.key_of(id).await;
    shop.bank.requests();
    (id, key)
}

/// The state as it is saved, without a question.
async fn saved(shop: &Shop, id: i64) -> String {
    let sql = format!("SELECT state FROM payment.payment WHERE id = {id}");
    shop.text(&sql).await.unwrap()
}

#[sqlx::test]
async fn the_result_is_there_at_once(db: PgPool) {
    let shop = shop(&db).await;
    for (place, by_key) in [true, false].into_iter().enumerate() {
        let (id, key) = waiting(&shop, &format!("a/{place}")).await;
        confirm(&shop);
        // The usual job is still in its pause.
        shop.work_now().await;
        assert_eq!(saved(&shop, id).await, "waiting");
        let body = match by_key {
            true => json!({"key": key}),
            false => json!({"reference": format!("b-{key}")}),
        };
        assert_eq!(shop.notice(&body).await, (200, json!({})));
        // Nobody was asked before the answer.
        assert_eq!(shop.bank.requests(), "");
        assert_eq!(saved(&shop, id).await, "waiting");
        assert_eq!(shop.work_now().await, 1);
        assert_eq!(
            (
                saved(&shop, id).await.as_str(),
                shop.bank.requests().as_str()
            ),
            ("approved", "find")
        );
        assert_eq!(shop.number(JOBS).await, 0);
    }
}

/// What the notice says does not count.
#[sqlx::test]
async fn a_notice_is_only_a_hint(db: PgPool) {
    let shop = shop(&db).await;
    let (id, key) = waiting(&shop, "a/1").await;
    let paid = json!({"key": key, "state": "approved", "amount": "12.00"});
    assert_eq!(shop.notice(&paid).await.0, 200);
    shop.work_now().await;
    assert_eq!(saved(&shop, id).await, "waiting");
    // The question was asked, so nothing waits any more.
    assert_eq!(shop.number(JOBS).await, 0);
    confirm(&shop);
    let failed = json!({"key": key, "state": "declined"});
    for round in 0..3 {
        assert_eq!(shop.notice(&failed).await.0, 200);
        // Only the first one needs a job. After it, there is a result.
        assert_eq!(shop.number(JOBS).await, i64::from(round == 0));
        shop.work_now().await;
        assert_eq!(saved(&shop, id).await, "approved");
    }
    // A payment with a result is not asked about again.
    assert_eq!(shop.bank.requests(), "find find");
    assert_eq!(shop.number(JOBS).await, 0);
    let results = "SELECT count(*) FROM kernel.change WHERE action = 'approved'";
    assert_eq!(shop.number(results).await, 1);
}

#[sqlx::test]
async fn who_is_refused(db: PgPool) {
    let shop = shop(&db).await;
    let (id, key) = waiting(&shop, "a/1").await;
    confirm(&shop);
    let body = json!({"key": key}).to_string();
    let right = support::signature(body.as_bytes());
    for (body, signature) in [
        (body.as_str(), "secret-1"),
        (body.as_str(), ""),
        (&format!("{body} "), right.as_str()),
    ] {
        let (status, answer) = shop.message("bank", body, signature).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec![" not_genuine".to_owned()])
        );
    }
    assert_eq!(shop.message("test", "no JSON", "").await.0, 422);
    // Without such a provider, or if it takes no notices.
    for provider in ["nobody", "cash_on_delivery"] {
        assert_eq!(shop.message(provider, &body, &right).await.0, 404);
    }
    let touched =
        "SELECT count(*) FROM payment.payment WHERE notices > 0 OR noticed_at IS NOT NULL";
    assert_eq!(
        (shop.number(JOBS).await, shop.number(touched).await),
        (0, 0)
    );
    shop.work_now().await;
    assert_eq!(
        (
            saved(&shop, id).await.as_str(),
            shop.bank.requests().as_str()
        ),
        ("waiting", "")
    );
}

/// Nobody learns which payments the shop has.
#[sqlx::test]
async fn unknown_payments_look_the_same(db: PgPool) {
    let shop = shop(&db).await;
    let (_, key) = waiting(&shop, "a/1").await;
    for body in [
        json!({"key": "00000000-0000-4000-8000-000000000000"}),
        json!({"key": "no key"}),
        json!({"key": ""}),
        // 36 characters, but not a key.
        json!({"key": "0".repeat(36)}),
        json!({"key": "0000000000000-4000-8000-0000000000-0"}),
        json!({"reference": "nobody"}),
        json!({"reference": "a\u{0}b"}),
        json!({}),
        // Payments of the test provider are not those of the bank.
        json!({"reference": format!("test_{key}")}),
    ] {
        assert_eq!(shop.notice(&body).await, (200, json!({})), "{body}");
    }
    // Another provider cannot speak for the bank.
    let body = json!({"reference": format!("b-{key}")}).to_string();
    assert_eq!(shop.message("test", &body, "").await, (200, json!({})));
    assert_eq!(shop.number(JOBS).await, 0);
    // Something unknown does not hide what is known.
    let both = json!({"key": key, "reference": "nobody"});
    shop.notice(&both).await;
    assert_eq!(shop.number(JOBS).await, 1);
}

/// SC-002, and a notice that knows more than the answer that is on its way.
#[sqlx::test]
async fn many_notices_during_a_question(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let (id, key) = waiting(&shop, "a/1").await;
    shop.bank.fail(&[HoldAfter]);
    let own = Arc::clone(&shop);
    let slow = tokio::spawn(async move { own.state(id).await });
    while !shop.bank.faults.lock().unwrap().is_empty() {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    // The bank has said "waiting", but nobody has heard it. Now the buyer confirms it.
    confirm(&shop);
    let body = Arc::new(json!({"key": key}));
    let send = |count: usize| {
        let notices = (0..count).map(|_| {
            let (own, body) = (Arc::clone(&shop), Arc::clone(&body));
            tokio::spawn(async move { own.notice(&body).await.0 })
        });
        notices.collect::<Vec<_>>()
    };
    for one in send(200) {
        assert_eq!(one.await.unwrap(), 200);
    }
    assert_eq!(
        shop.number("SELECT notices FROM payment.payment").await,
        200
    );
    assert_eq!(shop.number(JOBS).await, 1);
    // The job comes while the question is still open, so it tries again later.
    shop.work_now().await;
    assert_eq!(shop.number(JOBS).await, 1);
    shop.bank.release.add_permits(1);
    assert_eq!(slow.await.unwrap(), "waiting");
    shop.work().await;
    assert_eq!(saved(&shop, id).await, "approved");
    assert_eq!(shop.bank.requests(), "find find");
}

#[sqlx::test]
async fn a_bank_that_fails_after_its_notice(db: PgPool) {
    let shop = shop(&db).await;
    let (id, key) = waiting(&shop, "a/1").await;
    confirm(&shop);
    // Without the usual job.
    shop.sql("DELETE FROM kernel.job").await;
    shop.bank.fail(&[LostRequest, LostAnswer, LostRequest]);
    shop.notice(&json!({"key": key})).await;
    for _ in 0..3 {
        shop.work().await;
        assert_eq!(saved(&shop, id).await, "waiting");
        // More notices need no more jobs.
        shop.notice(&json!({"key": key})).await;
        assert_eq!(shop.number(JOBS).await, 1);
    }
    shop.work().await;
    assert_eq!(saved(&shop, id).await, "approved");

    // Its job was given up two days ago, so a new notice needs a new one.
    let (id, key) = waiting(&shop, "a/2").await;
    let old = |hours: u32| {
        format!(
            "DELETE FROM kernel.job; UPDATE payment.payment SET notices = 1, noticed_at = now() - interval '{hours} hours' WHERE id = {id}"
        )
    };
    shop.sql(&old(47)).await;
    shop.notice(&json!({"key": key})).await;
    assert_eq!(shop.number(JOBS).await, 0);
    shop.sql(&old(49)).await;
    for _ in 0..2 {
        shop.notice(&json!({"key": key})).await;
        assert_eq!(shop.number(JOBS).await, 1);
    }
}

#[sqlx::test]
async fn an_answer_with_a_mistake_is_not_enough(db: PgPool) {
    let shop = shop(&db).await;
    let (id, key) = waiting(&shop, "a/1").await;
    shop.sql("DELETE FROM kernel.job").await;
    let reference = format!("b-{key}");
    shop.bank.change(|ask, answer| {
        let mut other = ask.clone();
        other.token = payment::api::Token::new("less");
        *answer = first_answer(&other);
    });
    shop.notice(&json!({"reference": reference})).await;
    shop.work().await;
    assert_eq!(
        (saved(&shop, id).await.as_str(), shop.number(JOBS).await),
        ("waiting", 1)
    );
    shop.bank.change(|ask, answer| {
        let (reference, amount) = (reference.clone(), ask.amount);
        *answer = Answer::Approved { reference, amount };
    });
    shop.work().await;
    assert_eq!(
        (saved(&shop, id).await.as_str(), shop.number(JOBS).await),
        ("approved", 0)
    );
}

/// The bank can be faster than its own answer. The shop knows only the key then.
#[sqlx::test]
async fn a_notice_before_the_answer(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.buy(new("a/1", "ok")).await.unwrap();
    shop.bank.fail(&[LostAnswer]);
    assert_eq!(shop.state(id).await, "sent");
    shop.bank.requests();
    let key = shop.key_of(id).await;
    let unknown = json!({"reference": format!("b-{key}")});
    assert_eq!(shop.notice(&unknown).await, (200, json!({})));
    assert_eq!(shop.number(JOBS).await, 0);
    shop.notice(&json!({"key": key})).await;
    shop.work_now().await;
    assert_eq!(
        (
            saved(&shop, id).await.as_str(),
            shop.bank.requests().as_str()
        ),
        ("approved", "find")
    );
    assert_eq!(shop.bank.paid().len(), 1);
}

/// Everybody can try it, as the guide says.
#[sqlx::test]
async fn the_test_provider_takes_notices(db: PgPool) {
    let shop = shop(&db).await;
    let trial = json!({"market": "1", "provider": "test", "token": "confirm", "amount": support::money("1.00", "EUR")});
    assert_eq!(shop.try_it(&trial).await.0, 200);
    shop.work_now().await;
    assert_eq!(saved(&shop, 1).await, "waiting");
    let (_, payment) = shop.get("/payments/1").await;
    let body = json!({"reference": payment["reference"]}).to_string();
    assert_eq!(
        shop.message("test", &body, "").await,
        (200, Value::Object(serde_json::Map::new()))
    );
    shop.work_now().await;
    assert_eq!(saved(&shop, 1).await, "approved");
}

/// The answer on its way is the result already. A notice that comes meanwhile must not keep a job.
#[sqlx::test]
async fn a_notice_during_the_last_question(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let (id, key) = waiting(&shop, "a/1").await;
    shop.sql("DELETE FROM kernel.job").await;
    confirm(&shop);
    shop.bank.fail(&[HoldAfter]);
    let own = Arc::clone(&shop);
    let slow = tokio::spawn(async move { own.state(id).await });
    while !shop.bank.faults.lock().unwrap().is_empty() {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    shop.notice(&json!({"key": key})).await;
    shop.bank.release.add_permits(1);
    assert_eq!(slow.await.unwrap(), "approved");
    assert_eq!(shop.number(JOBS).await, 1);
    shop.work_now().await;
    assert_eq!(shop.number(JOBS).await, 0);
    assert_eq!(shop.bank.requests(), "find");
}

/// Nobody can be asked about money that staff receive.
#[sqlx::test]
async fn a_payment_that_comes_later(db: PgPool) {
    let shop = shop(&db).await;
    let (id, key) = waiting(&shop, "a/1").await;
    let later = "UPDATE payment.payment SET later = 'transfer', token = NULL, due_at = now() + interval '1 day' WHERE id = ";
    shop.sql(&format!("{later}{id}")).await;
    assert_eq!(shop.notice(&json!({"key": key})).await, (200, json!({})));
    assert_eq!(shop.number(JOBS).await, 0);
}

/// It can have personal data.
#[test]
fn a_log_never_shows_a_message() {
    let headers = [("Bank-Signature".to_owned(), "hidden".to_owned())];
    let message = Message::new(headers, b"Anna".to_vec());
    assert_eq!(format!("{message:?}"), "Message(4 bytes)");
}

/// The job asks already when the next notice comes. Its answer is too old, so it must ask again.
#[sqlx::test]
async fn a_notice_during_the_question_of_a_job(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let (id, key) = waiting(&shop, "a/1").await;
    // Without the usual job.
    shop.sql("DELETE FROM kernel.job").await;
    let body = json!({"key": key});
    shop.notice(&body).await;
    shop.bank.fail(&[HoldAfter]);
    let own = Arc::clone(&shop);
    let job = tokio::spawn(async move { own.work_now().await });
    while !shop.bank.faults.lock().unwrap().is_empty() {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    confirm(&shop);
    shop.notice(&body).await;
    shop.bank.release.add_permits(1);
    job.await.unwrap();
    assert_eq!(saved(&shop, id).await, "waiting");
    assert_eq!(shop.number(JOBS).await, 1);
    shop.work().await;
    assert_eq!(saved(&shop, id).await, "approved");
    assert_eq!(shop.number(JOBS).await, 0);
}
