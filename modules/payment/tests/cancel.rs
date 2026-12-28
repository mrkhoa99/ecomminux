//! Payments that the shop does not want any more. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx};
use payment::api::{MoneyBack, MoveAnswer, NewPayment, cancel};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::Fault::{HoldAfter, LostAnswer, LostRequest};
use support::{Shop, TEST, euro, money, new, shop};

/// Does what cancelling an order does.
struct Cancel(i64);

impl Command for Cancel {
    const NAME: &'static str = "test.cancel";
    const ACCESS: Access = Access::Public;
    type Output = MoneyBack;

    async fn run(&self, tx: &mut Tx) -> Result<MoneyBack, CommandError> {
        tx.nothing_to_record();
        cancel(tx, self.0).await
    }
}

async fn stop(shop: &Shop, id: i64) -> MoneyBack {
    shop.database.execute(&TEST, &Cancel(id)).await.unwrap()
}

/// The payments whose money is not back yet.
async fn owed(shop: &Shop) -> Vec<i64> {
    let (status, answer) = shop.get("/owed-payments").await;
    assert_eq!(status, 200, "{answer}");
    let items = answer["items"].as_array().unwrap().iter();
    items
        .map(|one| one["id"].as_str().unwrap().parse().unwrap())
        .collect()
}

async fn held(shop: &Shop, purpose: &str) -> i64 {
    shop.bank.holds_first.store(true, Ordering::Relaxed);
    shop.paid(purpose).await
}

async fn capture(shop: &Shop, id: i64, amount: &str) -> u16 {
    let body = json!({"amount": money(amount, "EUR")});
    shop.move_with(id, "capture", &body).await.0
}

async fn later(shop: &Shop, purpose: &str, provider: &str) -> i64 {
    let methods = json!({"version": "1", "methods": [
        {"provider": "bank", "name": "Card"},
        {"provider": "cash_on_delivery", "name": "Door"},
        {"provider": "bank_transfer", "name": "Transfer", "instructions": "IBAN"},
    ]});
    // Only the first time.
    shop.put("/markets/1", &methods).await;
    let new = NewPayment {
        provider: provider.to_owned(),
        token: None,
        ..new(purpose, "")
    };
    shop.buy(new).await.unwrap()
}

async fn receive(shop: &Shop, id: i64) -> (u16, Value) {
    let body = json!({"amount": money("12.00", "EUR")});
    shop.move_with(id, "receive", &body).await
}

const ALL_BACK: &str = "0.00 held, 12.00 taken, 0.00 refunding, 12.00 refunded, 0.00 refundable";

#[sqlx::test]
async fn taken_money_goes_back(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.paid("a/1").await;
    shop.refund(id, "2.00").await;
    assert_eq!(stop(&shop, id).await, MoneyBack::GoesBack);
    assert_eq!(owed(&shop).await, [id]);
    shop.work().await;
    assert_eq!(
        shop.moves(id).await,
        ["refund 2.00 done", "refund 10.00 done"]
    );
    assert_eq!(shop.sums(id).await, ALL_BACK);
    assert_eq!(owed(&shop).await, [0; 0]);
    // A second time changes nothing.
    assert_eq!(stop(&shop, id).await, MoneyBack::Nothing);
    assert_eq!(shop.moves(id).await.len(), 2);
    let cancelled = format!("payment {id} cancelled");
    let changes = shop.changes().await;
    assert_eq!(changes.iter().filter(|one| **one == cancelled).count(), 1);
}

#[sqlx::test]
async fn held_money_is_let_go(db: PgPool) {
    let shop = shop(&db).await;
    let id = held(&shop, "a/1").await;
    shop.bank.fail(&[LostAnswer]);
    assert_eq!(stop(&shop, id).await, MoneyBack::GoesBack);
    assert_eq!(capture(&shop, id, "12.00").await, 409);
    shop.work().await;
    assert_eq!(owed(&shop).await, [id]);
    shop.work().await;
    assert_eq!(shop.moves(id).await, ["release 12.00 done"]);
    assert_eq!(shop.bank.requests(), "move find_move");
    let nothing = "0.00 held, 0.00 taken, 0.00 refunding, 0.00 refunded, 0.00 refundable";
    assert_eq!(shop.sums(id).await, nothing);
    assert_eq!(owed(&shop).await, [0; 0]);
    assert_eq!(shop.refund(id, "1.00").await.0, 409);
    let changes = shop.changes().await;
    for action in ["created", "done"] {
        assert!(changes.contains(&format!("release 1 {action}")));
    }
}

#[sqlx::test]
async fn a_refused_release(db: PgPool) {
    let shop = shop(&db).await;
    let id = held(&shop, "a/1").await;
    let release = async || shop.move_with(id, "release", &json!({})).await.0;
    // Only for a cancelled payment.
    assert_eq!(release().await, 409);
    let refuse = MoveAnswer::Refused;
    shop.bank.next.lock().unwrap().push_back(refuse);
    stop(&shop, id).await;
    assert_eq!(release().await, 409);
    shop.work().await;
    shop.work().await;
    assert_eq!(shop.moves(id).await, ["release 12.00 refused"]);
    assert_eq!(owed(&shop).await, [id]);
    assert_eq!(stop(&shop, id).await, MoneyBack::ByHand);
    // It is held, but nobody may take it.
    assert_eq!(capture(&shop, id, "12.00").await, 409);
    let viewer = shop.app(&["payment.view", "payment.capture"]).await;
    let address = format!("/payments/{id}/release");
    let (status, _) = shop.send(&viewer, "POST", &address, Some(&json!({}))).await;
    assert_eq!(status, 403);
    assert_eq!(release().await, 200);
    shop.work().await;
    assert_eq!(owed(&shop).await, [0; 0]);
}

/// The capture was asked for before. Its result decides.
#[sqlx::test]
async fn a_capture_on_its_way(db: PgPool) {
    let shop = shop(&db).await;
    let taken = held(&shop, "a/1").await;
    assert_eq!(capture(&shop, taken, "5.00").await, 200);
    assert_eq!(stop(&shop, taken).await, MoneyBack::GoesBack);
    assert_eq!(shop.moves(taken).await, ["capture 5.00 new"]);
    shop.work().await;
    shop.work().await;
    let expected = ["capture 5.00 done", "refund 5.00 done"];
    assert_eq!(shop.moves(taken).await, expected);

    let refused = held(&shop, "a/2").await;
    capture(&shop, refused, "5.00").await;
    stop(&shop, refused).await;
    shop.bank
        .next
        .lock()
        .unwrap()
        .push_back(MoveAnswer::Refused);
    shop.work().await;
    shop.work().await;
    let expected = ["capture 5.00 refused", "release 12.00 done"];
    assert_eq!(shop.moves(refused).await, expected);
    assert_eq!(owed(&shop).await, [0; 0]);
}

/// Whoever comes first, nothing stays with the shop.
#[sqlx::test]
async fn a_result_at_the_same_moment(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    for round in 0..30 {
        let id = held(&shop, &format!("a/{round}")).await;
        capture(&shop, id, "12.00").await;
        let own = Arc::clone(&shop);
        let job = tokio::spawn(async move { own.work_now().await });
        tokio::time::sleep(Duration::from_millis(round)).await;
        stop(&shop, id).await;
        job.await.unwrap();
        shop.work().await;
        assert_eq!(shop.sums(id).await, ALL_BACK, "{round}");
        // A refund ends at the same moment.
        shop.bank.holds_first.store(false, Ordering::Relaxed);
        let id = shop.paid(&format!("b/{round}")).await;
        shop.refund(id, "12.00").await;
        let own = Arc::clone(&shop);
        let job = tokio::spawn(async move { own.work_now().await });
        tokio::time::sleep(Duration::from_millis(round)).await;
        stop(&shop, id).await;
        job.await.unwrap();
        assert_eq!(shop.sums(id).await, ALL_BACK, "{round}");
    }
    assert_eq!(owed(&shop).await, [0; 0]);
}

#[sqlx::test]
async fn a_payment_that_nobody_has_asked_for(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.buy(new("a/1", "ok")).await.unwrap();
    assert_eq!(stop(&shop, id).await, MoneyBack::Nothing);
    assert_eq!(shop.state(id).await, "declined cancelled");
    shop.work().await;
    assert_eq!(shop.bank.requests(), "");
    // One that was declined before stays as it is.
    let id = shop.buy(new("a/2", "no")).await.unwrap();
    shop.settle(id).await;
    assert_eq!(stop(&shop, id).await, MoneyBack::Nothing);
    assert_eq!(shop.state(id).await, "declined not_enough_money");
    assert_eq!(owed(&shop).await, [0; 0]);
}

#[sqlx::test]
async fn the_money_comes_after_all(db: PgPool) {
    let shop = shop(&db).await;
    // The bank has the money, and nobody has heard of it.
    let id = shop.buy(new("a/1", "ok")).await.unwrap();
    shop.bank.fail(&[LostAnswer]);
    assert_eq!(shop.state(id).await, "sent");
    assert_eq!(stop(&shop, id).await, MoneyBack::NotKnown);
    assert_eq!(owed(&shop).await, [id]);
    shop.work().await;
    shop.work().await;
    assert_eq!(shop.sums(id).await, ALL_BACK);
    // The buyer confirms it at the bank later.
    let id = shop.buy(new("a/2", "wait")).await.unwrap();
    assert_eq!(shop.state(id).await, "waiting");
    assert_eq!(stop(&shop, id).await, MoneyBack::NotKnown);
    // The usual job gives up after a day and a half.
    shop.sql("DELETE FROM kernel.job WHERE kind = 'payment.finish'")
        .await;
    shop.work().await;
    assert_eq!(owed(&shop).await, [id]);
    shop.bank.change(|ask, answer| {
        *answer = payment::api::Answer::Approved {
            reference: format!("b-{}", ask.key),
            amount: ask.amount,
        };
    });
    shop.work().await;
    shop.work().await;
    assert_eq!(shop.sums(id).await, ALL_BACK);
    assert_eq!(owed(&shop).await, [0; 0]);
}

/// The answer is on its way while the payment is cancelled.
#[sqlx::test]
async fn an_answer_at_the_same_moment(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let id = shop.buy(new("a/1", "ok")).await.unwrap();
    shop.bank.fail(&[HoldAfter]);
    let own = Arc::clone(&shop);
    let asking = tokio::spawn(async move { own.state(id).await });
    while shop.bank.requests.lock().unwrap().is_empty() {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    assert_eq!(stop(&shop, id).await, MoneyBack::NotKnown);
    shop.bank.release.add_permits(1);
    assert_eq!(asking.await.unwrap(), "approved");
    shop.work().await;
    assert_eq!(shop.sums(id).await, ALL_BACK);
}

/// The request was lost, so the bank does not know the payment. It must not be sent again.
#[sqlx::test]
async fn a_cancelled_payment_is_never_sent_again(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.buy(new("a/1", "ok")).await.unwrap();
    shop.bank.fail(&[LostRequest]);
    shop.settle(id).await;
    stop(&shop, id).await;
    // It may still be on its way.
    assert_eq!(shop.state(id).await, "sent");
    assert_eq!(owed(&shop).await, [id]);
    shop.sql("UPDATE payment.payment SET cancelled_at = now() - interval '61 minutes'")
        .await;
    assert_eq!(shop.state(id).await, "declined cancelled");
    assert_eq!(shop.bank.requests(), "pay find find");
    assert_eq!(owed(&shop).await, [0; 0]);
    assert!(shop.bank.paid().is_empty());
}

#[sqlx::test]
async fn cash_and_transfers(db: PgPool) {
    let shop = shop(&db).await;
    for provider in ["cash_on_delivery", "bank_transfer"] {
        let open = later(&shop, &format!("a/{provider}"), provider).await;
        assert_eq!(stop(&shop, open).await, MoneyBack::Nothing);
        assert_eq!(shop.state(open).await, "declined cancelled");
        let (status, answer) = receive(&shop, open).await;
        assert_eq!(status, 409);
        assert!(answer.to_string().contains("cancelled"), "{answer}");

        let received = later(&shop, &format!("b/{provider}"), provider).await;
        assert_eq!(receive(&shop, received).await.0, 200);
        assert_eq!(stop(&shop, received).await, MoneyBack::ByHand);
        // Nobody says that it was sent before somebody has sent it.
        assert_eq!(shop.moves(received).await, [""; 0]);
        shop.refund(received, "5.00").await;
        assert_eq!(owed(&shop).await, [received]);
        shop.refund(received, "7.00").await;
        assert_eq!(owed(&shop).await, [0; 0]);
    }
}

#[sqlx::test]
async fn a_refused_refund_is_not_forgotten(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.paid("a/1").await;
    shop.bank
        .next
        .lock()
        .unwrap()
        .push_back(MoveAnswer::Refused);
    stop(&shop, id).await;
    for _ in 0..3 {
        shop.work().await;
    }
    assert_eq!(shop.moves(id).await, ["refund 12.00 refused"]);
    assert_eq!(owed(&shop).await, [id]);
    let (_, answer) = shop.get("/owed-payments").await;
    let one = &answer["items"][0];
    assert_eq!(one["purpose"], "a/1");
    assert_eq!(one["money"]["refundable"], money("12.00", "EUR"));
    shop.refund(id, "12.00").await;
    shop.work().await;
    assert_eq!(owed(&shop).await, [0; 0]);

    // The oldest first, in pages. Only for those who may see payments.
    for place in 0..3 {
        let id = shop.paid(&format!("b/{place}")).await;
        stop(&shop, id).await;
    }
    let (_, first) = shop.get("/owed-payments?limit=2").await;
    assert_eq!(first["items"].as_array().unwrap().len(), 2);
    assert_eq!(first["items"][0]["purpose"], "b/0");
    assert_eq!(shop.send("", "GET", "/owed-payments", None).await.0, 401);
}

#[sqlx::test]
async fn a_provider_that_cannot_refund(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.paid("a/1").await;
    shop.bank.can_refund.store(false, Ordering::Relaxed);
    let by_hand = json!({"amount": euro(1200), "reference": "website 7"});
    // Not as long as the shop wants the money.
    assert_eq!(shop.move_with(id, "refunds", &by_hand).await.0, 409);
    assert_eq!(stop(&shop, id).await, MoneyBack::ByHand);
    assert_eq!(owed(&shop).await, [id]);
    let (status, answer) = shop.move_with(id, "refunds", &by_hand).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(shop.moves(id).await, ["refund 12.00 done"]);
    assert_eq!(shop.bank.requests(), "");
    assert_eq!(owed(&shop).await, [0; 0]);
}
