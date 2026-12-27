//! SC-001: random failures and crashes. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::time::Duration;

use payment::api::{Answer, Reason, State, payment};
use sqlx::postgres::PgPool;
use support::Fault::{HoldAfter, HoldBefore, LostAnswer, LostRequest, Nothing};
use support::{new, shop};

/// A simple generator, so that a failure can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }
}

#[sqlx::test]
async fn nobody_pays_twice_and_nothing_is_lost(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let (mut payments, mut crashes, mut losses, mut buyers) = (0, 0, 0, 0);
    let mut expected = Vec::new();
    while payments < 1000 {
        buyers += 1;
        let purpose = format!("order.order/{buyers}");
        // A buyer tries up to 3 cards.
        for _ in 0..3 {
            let token = ["ok", "no", "wait"][usize::try_from(random.below(3)).unwrap()];
            let id = shop.buy(new(&purpose, token)).await.unwrap();
            payments += 1;
            let mut steps = 0;
            let state = loop {
                steps += 1;
                assert!(steps < 100, "{purpose} never ends");
                // Failures become rare, so that each payment ends.
                let fault = match random.below(5 + steps) {
                    0 => LostRequest,
                    1 => LostAnswer,
                    2 => HoldBefore,
                    3 => HoldAfter,
                    _ => Nothing,
                };
                shop.bank.requests();
                shop.bank.faults.lock().unwrap().clear();
                if random.below(4) == 0 {
                    // The second request after `find` can fail too.
                    shop.bank.fail(&[Nothing]);
                }
                shop.bank.fail(&[fault]);
                if matches!(fault, HoldBefore | HoldAfter) {
                    let own = Arc::clone(&shop);
                    let task = tokio::spawn(async move { own.state(id).await });
                    // Either the bank holds the request, or the call ends without it.
                    while !task.is_finished() && !shop.bank.faults.lock().unwrap().is_empty() {
                        tokio::time::sleep(Duration::from_millis(1)).await;
                    }
                    if !task.is_finished() {
                        crashes += 1;
                    }
                    task.abort();
                    let _ = task.await;
                    shop.sql(
                        "UPDATE payment.payment SET busy_until = NULL WHERE busy_until IS NOT NULL",
                    )
                    .await;
                } else {
                    losses += u32::from(fault != Nothing);
                    shop.settle(id).await;
                }
                let state = payment(&shop.database, id).await.unwrap().state;
                if state.is_final() {
                    break state;
                }
                if random.below(3) == 0 {
                    // The buyer confirms it, or does not.
                    let confirms = random.below(2) == 0;
                    shop.bank.change(|ask, answer| {
                        let Answer::Waiting { reference, .. } = answer else {
                            return;
                        };
                        let reference = reference.clone();
                        *answer = if confirms {
                            let amount = ask.amount;
                            Answer::Approved { reference, amount }
                        } else {
                            let (reference, reason) = (Some(reference), Reason::NotConfirmed);
                            Answer::Declined { reference, reason }
                        };
                    });
                }
            };
            if state == State::Approved {
                expected.push(purpose);
                break;
            }
        }
    }
    println!(
        "{payments} payments of {buyers} buyers, {losses} lost, {crashes} crashes, {} paid",
        expected.len()
    );
    assert!(crashes > 200 && losses > 200 && expected.len() > 300);
    expected.sort();
    assert_eq!(shop.bank.paid(), expected);
    let sql = "SELECT count(*) FROM kernel.change WHERE kind = 'payment.payment'
         AND action IN ('approved', 'declined')";
    assert_eq!(shop.number(sql).await, payments);
}
