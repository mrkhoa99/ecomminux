//! SC-001: random orders that are paid, captured, refunded and cancelled, with failures. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use ecomminux_kernel::Module;
use ecomminux_kernel::command::{CommandError, Database, Temporary};
use ecomminux_kernel::hook::Hook;
use payment::api::{
    Answer, Answering, Ask, MoveAnswer, MoveAsk, MoveKind, Provider, Reason, SetMethods,
    add_provider,
};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, body, euro, follow, key, pay, place, shop_with, visitor, with, work};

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

/// What the bank knows about one payment, by its key.
#[derive(Default)]
struct Account {
    answer: Option<Answer>,
    held: i64,
    taken: i64,
    moves: HashMap<String, MoveAnswer>,
}

struct State {
    random: Random,
    accounts: HashMap<String, Account>,
    /// Requests and answers get lost.
    fails: bool,
}

/// A bank that counts real money, and loses requests and answers.
struct Bank {
    holds: bool,
    state: Arc<Mutex<State>>,
}

impl Bank {
    fn request<T>(&self, work: impl FnOnce(&mut State) -> T) -> Result<T, CommandError> {
        let mut state = self.state.lock().unwrap();
        let fault = if state.fails {
            state.random.below(8)
        } else {
            9
        };
        let lost = Err(CommandError::Temporary(Temporary::Outside));
        if fault == 0 {
            return lost;
        }
        let answer = work(&mut state);
        if fault == 1 { lost } else { Ok(answer) }
    }
}

impl Provider for Bank {
    fn code(&self) -> &'static str {
        if self.holds { "holds" } else { "takes" }
    }

    fn description(&self) -> &'static str {
        "A bank that counts"
    }

    fn holds_first(&self) -> bool {
        self.holds
    }

    fn can_refund(&self) -> bool {
        true
    }

    fn pay<'a>(&'a self, _: &'a Database, ask: &'a Ask) -> Answering<'a, Answer> {
        let answer = self.request(|state| {
            let account = state.accounts.entry(ask.key.clone()).or_default();
            if let Some(answer) = &account.answer {
                return answer.clone();
            }
            let reference = ask.key.clone();
            let answer = match ask.token.reveal() {
                "no" => Answer::Declined {
                    reference: None,
                    reason: Reason::Declined,
                },
                _ => Answer::Approved {
                    reference,
                    amount: ask.amount,
                },
            };
            if let Answer::Approved { amount, .. } = &answer {
                let place = if self.holds {
                    &mut account.held
                } else {
                    &mut account.taken
                };
                *place = amount.minor();
            }
            account.answer = Some(answer.clone());
            answer
        });
        Box::pin(async { answer })
    }

    fn find<'a>(&'a self, _: &'a Database, ask: &'a Ask) -> Answering<'a, Option<Answer>> {
        let answer = self.request(|state| {
            let account = state.accounts.get(&ask.key);
            account.and_then(|account| account.answer.clone())
        });
        Box::pin(async { answer })
    }

    fn move_money<'a>(&'a self, _: &'a Database, ask: &'a MoveAsk) -> Answering<'a, MoveAnswer> {
        let answer = self.request(|state| {
            let refuses =
                state.fails && ask.kind == MoveKind::Capture && state.random.below(4) == 0;
            let account = state.accounts.get_mut(&ask.payment_key).unwrap();
            if let Some(answer) = account.moves.get(&ask.key) {
                return answer.clone();
            }
            let minor = ask.amount.minor();
            let answer = if refuses {
                MoveAnswer::Refused
            } else {
                match ask.kind {
                    MoveKind::Capture => {
                        assert!(minor <= account.held);
                        // The rest is not held any more.
                        (account.held, account.taken) = (0, minor);
                    }
                    MoveKind::Release => {
                        assert_eq!(minor, account.held);
                        account.held = 0;
                    }
                    MoveKind::Refund => {
                        assert!(minor <= account.taken);
                        account.taken -= minor;
                    }
                }
                MoveAnswer::Done {
                    reference: ask.key.clone(),
                    amount: ask.amount,
                }
            };
            account.moves.insert(ask.key.clone(), answer.clone());
            answer
        });
        Box::pin(async { answer })
    }

    fn find_move<'a>(
        &'a self,
        _: &'a Database,
        ask: &'a MoveAsk,
    ) -> Answering<'a, Option<MoveAnswer>> {
        let answer = self.request(|state| {
            let account = state.accounts.get(&ask.payment_key);
            account.and_then(|account| account.moves.get(&ask.key).cloned())
        });
        Box::pin(async { answer })
    }
}

struct Banks(Arc<Mutex<State>>);

impl Module for Banks {
    fn name(&self) -> &'static str {
        "my_banks"
    }
    fn hooks(&self) -> Vec<Hook> {
        let bank = |holds| Bank {
            holds,
            state: Arc::clone(&self.0),
        };
        vec![
            add_provider(Arc::new(bank(false))),
            add_provider(Arc::new(bank(true))),
        ]
    }
}

async fn staff(shop: &Shop, key: &str, address: String, body: Value) -> u16 {
    let who = Some(("Authorization", key));
    shop.request(who, "POST", &address, None, &body).await.0
}

#[sqlx::test]
async fn the_shop_keeps_nothing_of_cancelled_orders(db: PgPool) {
    const ORDERS: i64 = 1000;
    let state = Arc::new(Mutex::new(State {
        random: Random(0x9E37_79B9_7F4A_7C15),
        accounts: HashMap::new(),
        fails: true,
    }));
    let banks = Banks(Arc::clone(&state));
    let shop = shop_with(&db, vec![Box::new(banks)], true).await;
    let methods =
        ["takes", "holds", "cash_on_delivery"].map(|one| json!({"provider": one, "name": one}));
    let methods = json!({"market": "1", "version": "1", "methods": methods});
    shop.run::<SetMethods>(methods).await.unwrap();
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    sqlx::raw_sql("UPDATE inventory.level SET quantity = 1000000")
        .execute(&db)
        .await
        .unwrap();
    shop.promotion("Winter", "10", &["WINTER"], None).await;
    let permissions = [
        "sales.cancel",
        "payment.capture",
        "payment.refund",
        "payment.receive",
    ];
    let staff_key = key(&shop, &permissions).await;
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    let mut cancelled = HashSet::new();
    let mut captures = 0;
    for id in 1..=ORDERS {
        let guest = visitor(u32::try_from(id).unwrap());
        shop.put_in(&guest, &shirt, 1).await;
        shop.to_paris(&guest).await;
        shop.choose(&guest, "codes", json!({"codes": ["WINTER"]}))
            .await;
        let payment = match random.below(10) {
            0 => json!({"provider": "cash_on_delivery"}),
            1 => json!({"provider": "takes", "token": "no"}),
            2..=5 => json!({"provider": "takes", "token": "ok"}),
            _ => json!({"provider": "holds", "token": "ok"}),
        };
        let body = with(body("32.00"), json!({"payment": payment}));
        let (status, answer) = place(&shop, &guest, body).await;
        assert_eq!(status, 200, "{answer}");
        assert_eq!(answer["id"], id.to_string());
        let number = answer["number"].as_str().unwrap().to_owned();
        // Something happens to this order and to some old ones.
        for step in 0..5 {
            let (order, is_new) = match step {
                0 | 1 => (id, true),
                _ => (
                    1 + i64::try_from(random.below(id.unsigned_abs())).unwrap(),
                    false,
                ),
            };
            let part = euro(["5.00", "10.00", "32.00"][usize::try_from(random.below(3)).unwrap()]);
            match random.below(6) {
                0 | 1 if is_new => {
                    pay(&shop, &guest, &number).await;
                }
                2 => {
                    let address = format!("admin/payment/payments/{order}/capture");
                    let status = staff(&shop, &staff_key, address, json!({"amount": part})).await;
                    assert!(matches!(status, 200 | 409), "{status}");
                    captures += i32::from(status == 200);
                }
                3 => {
                    let address = format!("admin/payment/payments/{order}/refunds");
                    let status = staff(&shop, &staff_key, address, json!({"amount": part})).await;
                    assert!(matches!(status, 200 | 409 | 422), "{status}");
                }
                4 => {
                    let address = format!("admin/sales/orders/{order}/cancel");
                    let status =
                        staff(&shop, &staff_key, address, json!({"reason": "other"})).await;
                    assert!(matches!(status, 200 | 409), "{status}");
                    if status == 200 {
                        cancelled.insert(order);
                    }
                }
                _ => {}
            }
        }
        if random.below(5) == 0 {
            follow(&shop).await;
            work(&shop).await;
        }
    }
    println!("{} cancelled, {captures} captures", cancelled.len());
    assert!(cancelled.len() > 300 && captures > 50);
    // Everything arrives now, and lost requests are not on their way any more.
    state.lock().unwrap().fails = false;
    sqlx::raw_sql("UPDATE payment.payment SET cancelled_at = cancelled_at - interval '2 hours'")
        .execute(&db)
        .await
        .unwrap();
    for _ in 0..6 {
        work(&shop).await;
        follow(&shop).await;
    }

    let sql = "SELECT p.id, p.state, p.cancel_reason, y.key::text FROM sales.purchase p JOIN payment.payment y ON y.id = p.payment_id";
    let rows: Vec<(i64, String, Option<String>, String)> =
        sqlx::query_as(sql).fetch_all(&db).await.unwrap();
    assert_eq!(rows.len(), usize::try_from(ORDERS).unwrap());
    let accounts = std::mem::take(&mut state.lock().unwrap().accounts);
    for (id, state, reason, key) in rows {
        let account = accounts.get(&key);
        let (held, taken) = account.map_or((0, 0), |own| (own.held, own.taken));
        let is_cancelled = reason.as_deref() == Some("other");
        assert_eq!(is_cancelled, cancelled.contains(&id), "{id}");
        assert_ne!(state, "pending", "{id}");
        if state == "cancelled" {
            assert_eq!((held, taken), (0, 0), "{id}");
        }
    }
    for (what, sql) in [
        (
            "is owed",
            "SELECT count(*) FROM payment.payment WHERE owes",
        ),
        (
            "wrong goods",
            "SELECT count(*) FROM sales.purchase p WHERE (state = 'confirmed')::int <> (
                 SELECT coalesce(sum(quantity), 0) FROM inventory.reservation WHERE order_id = p.id)",
        ),
        (
            "wrong codes",
            "SELECT count(*) FROM sales.purchase p WHERE (state = 'confirmed')::int <> (
                 SELECT count(*) FROM promotion.coupon_use WHERE order_id = p.id)",
        ),
        (
            "a counter of the stock",
            "SELECT count(*) FROM inventory.level l WHERE reserved <> (
                 SELECT coalesce(sum(quantity), 0) FROM inventory.reservation r WHERE r.variant_id = l.variant_id)",
        ),
        (
            "a counter of the code",
            "SELECT count(*) FROM promotion.coupon WHERE used <> (SELECT count(*) FROM promotion.coupon_use)",
        ),
        (
            "cancelled more than once",
            "SELECT count(*) FROM (SELECT FROM kernel.change WHERE kind = 'sales.order' AND action = 'cancelled'
                 GROUP BY record_id HAVING count(*) > 1) t",
        ),
    ] {
        assert_eq!(shop.number(sql).await, 0, "{what}");
    }
}
