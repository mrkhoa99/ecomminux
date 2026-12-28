//! SC-001: notices that are lost, late, repeated, in the wrong order and forged. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::HashMap;

use payment::api::{Answer, Reason};
use serde_json::json;
use sqlx::postgres::PgPool;
use support::Fault::{LostAnswer, LostRequest, Nothing};
use support::{new, shop};

/// A simple generator, so that a failure can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(limit).unwrap()).unwrap()
    }
}

#[sqlx::test]
async fn every_result_is_the_one_of_the_bank(db: PgPool) {
    let shop = shop(&db).await;
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    // What the bank has decided, by key.
    let mut decided: HashMap<String, &str> = HashMap::new();
    let mut ids = HashMap::new();
    let (mut open, mut on_the_way) = (Vec::new(), Vec::new());
    let mut counts = [0; 5];
    let mut by_notice = 0;
    while ids.len() < 1000 || !open.is_empty() || !on_the_way.is_empty() {
        match random.below(10) {
            0..=2 if ids.len() < 1000 => {
                let purpose = format!("a/{}", ids.len());
                let id = shop.buy(new(&purpose, "wait")).await.unwrap();
                shop.settle(id).await;
                let key = shop.key_of(id).await;
                ids.insert(key.clone(), id);
                open.push(key);
            }
            3..=5 if !open.is_empty() => {
                let key = open.swap_remove(random.below(open.len()));
                let word = ["approved", "declined"][random.below(2)];
                shop.bank.change(|ask, answer| {
                    if ask.key != key {
                        return;
                    }
                    let Answer::Waiting { reference, .. } = answer else {
                        return;
                    };
                    let reference = reference.clone();
                    *answer = match word {
                        "approved" => Answer::Approved {
                            reference,
                            amount: ask.amount,
                        },
                        _ => Answer::Declined {
                            reference: Some(reference),
                            reason: Reason::NotConfirmed,
                        },
                    };
                });
                // One in four is lost, others come up to three times, with an old one that says something else.
                let copies = random.below(4);
                counts[copies] += 1;
                for _ in 0..copies {
                    on_the_way.push((key.clone(), word));
                    on_the_way.push((key.clone(), "waiting"));
                }
                decided.insert(key, word);
            }
            6..=8 if !on_the_way.is_empty() => {
                let (key, says) = on_the_way.swap_remove(random.below(on_the_way.len()));
                let body = json!({"key": key, "state": says});
                assert_eq!(shop.notice(&body).await.0, 200);
            }
            9 => {
                // Anybody can send this.
                if let Some(key) = open.first() {
                    let body = json!({"key": key, "state": "approved"}).to_string();
                    assert_eq!(shop.message("bank", &body, "secret").await.0, 422);
                    counts[4] += 1;
                }
                let fault = [Nothing, Nothing, LostRequest, LostAnswer][random.below(4)];
                shop.bank.fail(&[fault]);
                shop.work_now().await;
                shop.bank.faults.lock().unwrap().clear();
            }
            _ => {}
        }
    }
    let finals = "SELECT count(*) FROM payment.payment WHERE state IN ('approved', 'declined')";
    by_notice += shop.number(finals).await;
    // The usual jobs find those whose notices were lost.
    for _ in 0..3 {
        shop.work().await;
    }
    println!(
        "{} payments, copies of notices and forged ones: {counts:?}, {by_notice} by notices",
        ids.len()
    );
    assert!(counts.iter().all(|count| *count > 100) && by_notice > 500);
    for (key, id) in &ids {
        let sql = format!("SELECT state FROM payment.payment WHERE id = {id}");
        assert_eq!(shop.text(&sql).await.as_deref(), Some(decided[key]));
    }
    let results = "SELECT count(*) FROM kernel.change WHERE action IN ('approved', 'declined')";
    assert_eq!(shop.number(results).await, 1000);
    let left = "SELECT count(*) FROM kernel.job";
    assert_eq!(shop.number(left).await, 0);
}
