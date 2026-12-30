//! Payments that come later: at the door, or with a bank transfer. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use ecomminux_kernel::api::TimeZone;
use ecomminux_kernel::command::CommandError;
use payment::api::{NewPayment, unpaid};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, WithBank, mistakes, money, new, shop_with, word};

const CASH: &str = "cash_on_delivery";
const TRANSFER: &str = "bank_transfer";

fn method(provider: &str, instructions: Value, days: Value) -> Value {
    json!({"provider": provider, "name": "A name", "instructions": instructions, "days": days})
}

/// Europe offers the bank, cash and transfers.
async fn shop(db: &PgPool) -> Shop {
    let shop = shop_with(db, |bank| vec![Box::new(WithBank(bank))]).await;
    let null = Value::Null;
    let methods = json!([
        method("bank", null.clone(), null.clone()),
        method(CASH, null.clone(), null),
        method(TRANSFER, json!("IBAN 1"), json!(10)),
    ]);
    let (status, answer) = shop.put("/markets/1", &json!({"methods": methods})).await;
    assert_eq!(status, 200, "{answer}");
    shop
}

fn later(purpose: &str, provider: &str) -> NewPayment {
    NewPayment {
        provider: provider.to_owned(),
        token: None,
        ..new(purpose, "")
    }
}

async fn receive(shop: &Shop, id: i64, body: Value) -> (u16, Value) {
    let address = format!("/payments/{id}/receive");
    shop.send(&shop.key, "POST", &address, Some(&body)).await
}

fn exact() -> Value {
    json!({"amount": money("12.00", "EUR")})
}

#[sqlx::test]
async fn what_a_market_can_offer(db: PgPool) {
    let shop = shop(&db).await;
    let (_, saved) = shop.get("/markets/1").await;
    assert_eq!(
        saved["methods"][2],
        method(TRANSFER, json!("IBAN 1"), json!(10))
    );
    let offered = shop.offered("eu").await;
    let expected = [json!(null), json!("on_delivery"), json!("transfer")];
    assert_eq!(
        [0, 1, 2].map(|place| offered[place]["later"].clone()),
        expected
    );
    assert!(!offered.to_string().contains("IBAN"), "{offered}");

    let null = Value::Null;
    let long = json!("x".repeat(1001));
    for (method, expected) in [
        (
            method(TRANSFER, null.clone(), null.clone()),
            vec!["methods[0].instructions required"],
        ),
        (
            method(TRANSFER, json!(" \n "), null.clone()),
            vec!["methods[0].instructions required"],
        ),
        (
            method(TRANSFER, long.clone(), null.clone()),
            vec!["methods[0].instructions invalid"],
        ),
        (
            method(TRANSFER, json!("a\tb"), null.clone()),
            vec!["methods[0].instructions invalid"],
        ),
        (
            method(TRANSFER, json!("a"), json!(0)),
            vec!["methods[0].days out_of_range"],
        ),
        (
            method(TRANSFER, json!("a"), json!(91)),
            vec!["methods[0].days out_of_range"],
        ),
        (
            method(CASH, json!("a"), json!(5)),
            vec!["methods[0].days not_used"],
        ),
        (
            method("bank", json!("a"), json!(5)),
            vec![
                "methods[0].instructions not_used",
                "methods[0].days not_used",
            ],
        ),
    ] {
        let body = json!({"version": "1", "methods": [method]});
        let (status, answer) = shop.put("/markets/1", &body).await;
        let expected: Vec<_> = expected.into_iter().map(str::to_owned).collect();
        assert_eq!((status, mistakes(&answer)), (422, expected), "{body}");
    }
    // The longest text, the usual time, and other ends of lines.
    let text = format!(" {}\r\nb ", "x".repeat(998));
    let body = json!({"version": "1", "methods": [method(TRANSFER, json!(text), null)]});
    assert_eq!(shop.put("/markets/1", &body).await.0, 200);
    let (_, saved) = shop.get("/markets/1").await;
    let text = json!(format!("{}\nb", "x".repeat(998)));
    assert_eq!(
        saved["methods"],
        json!([method(TRANSFER, text.clone(), json!(7))])
    );
    // The usual time is no change.
    let body = json!({"version": "2", "methods": [method(TRANSFER, text, Value::Null)]});
    assert_eq!(
        shop.put("/markets/1", &body).await,
        (200, json!({"version": "2"}))
    );
}

/// Nobody is asked, and only staff change something.
#[sqlx::test]
async fn staff_have_the_money(db: PgPool) {
    let shop = shop(&db).await;
    let mut log = vec!["market 1 created".to_owned()];
    for (provider, first) in [(CASH, "to_collect"), (TRANSFER, "waiting")] {
        let purpose = format!("sales.order/{provider}");
        let id = shop.buy(later(&purpose, provider)).await.unwrap();
        log.extend(["created", "received"].map(|action| format!("payment {id} {action}")));
        assert_eq!(shop.state(id).await, first);
        let twice = shop.buy(later(&purpose, CASH)).await.unwrap_err();
        assert!(matches!(twice, CommandError::Conflict(_)), "{twice:?}");
        let (_, payment) = shop.get(&format!("/payments/{id}")).await;
        assert_eq!(payment["until"].is_null(), provider == CASH);

        for (body, expected) in [
            (json!({}), "amount required"),
            (json!({"amount": money("11.99", "EUR")}), "amount wrong"),
            (json!({"amount": money("12.01", "EUR")}), "amount wrong"),
            (json!({"amount": money("1200", "JPY")}), "amount wrong"),
            (
                json!({"amount": money("12.00", "EUR"), "reference": " "}),
                "reference invalid",
            ),
            (
                json!({"amount": money("12.00", "EUR"), "reference": "x".repeat(201)}),
                "reference invalid",
            ),
        ] {
            let (status, answer) = receive(&shop, id, body).await;
            assert_eq!(
                (status, mistakes(&answer)),
                (422, vec![expected.to_owned()])
            );
        }
        assert_eq!(shop.state(id).await, first);
        let mut body = exact();
        body["reference"] = json!(" No. 1 ");
        assert_eq!(
            receive(&shop, id, body).await,
            (200, json!({"id": id.to_string()}))
        );
        assert_eq!(shop.state(id).await, "received");
        let (_, payment) = shop.get(&format!("/payments/{id}")).await;
        assert_eq!(payment["reference"], "No. 1");
        assert_eq!(receive(&shop, id, exact()).await.0, 409);
        let twice = shop.buy(later(&purpose, CASH)).await.unwrap_err();
        assert!(matches!(twice, CommandError::Conflict(_)), "{twice:?}");
    }
    // The same line of the bank account does not pay twice, but the cash book has its own numbers.
    let id = shop.buy(later("sales.order/3", TRANSFER)).await.unwrap();
    log.push(format!("payment {id} created"));
    let mut body = exact();
    body["reference"] = json!("No. 1");
    let (status, answer) = receive(&shop, id, body).await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec!["reference taken".to_owned()])
    );
    assert_eq!(receive(&shop, 999, exact()).await.0, 404);
    assert_eq!(shop.bank.requests(), "");
    assert_eq!(shop.changes().await, log);
    // The audit record knows who it was.
    let staff = "SELECT count(*) FROM audit.entry WHERE command = 'payment.receive' AND caller LIKE 'app %' AND result = 'saved'";
    assert_eq!(shop.number(staff).await, 2);
}

#[sqlx::test]
async fn the_end_of_the_time(db: PgPool) {
    let shop = shop(&db).await;
    shop.buy(later("sales.order/1", TRANSFER)).await.unwrap();
    shop.buy(later("sales.order/2", CASH)).await.unwrap();
    let days = "SELECT round(extract(epoch FROM due_at - created_at) / 86400)::bigint FROM payment.payment WHERE id = 1";
    assert_eq!(shop.number(days).await, 10);
    // One job, and it does not run before the end.
    let jobs = "SELECT count(*) FROM kernel.job WHERE next_at > now() + interval '10 days'";
    assert_eq!(
        (
            shop.number(jobs).await,
            shop.number("SELECT count(*) FROM kernel.job").await
        ),
        (1, 1)
    );
    shop.sql("UPDATE payment.payment SET due_at = now() + interval '1 minute' WHERE id = 1")
        .await;
    shop.work().await;
    assert_eq!(shop.state(1).await, "waiting");
    shop.sql("UPDATE payment.payment SET due_at = now() WHERE id = 1")
        .await;
    shop.work().await;
    assert_eq!(shop.state(1).await, "declined not_paid");
    assert_eq!(shop.state(2).await, "to_collect");
    let (status, answer) = receive(&shop, 1, exact()).await;
    assert_eq!(status, 409, "{answer}");
    assert_eq!(shop.state(1).await, "declined not_paid");
    assert_eq!(shop.changes().await[3..], ["payment 1 declined"]);
    // Something that is received does not end.
    shop.buy(later("sales.order/3", TRANSFER)).await.unwrap();
    assert_eq!(receive(&shop, 3, exact()).await.0, 200);
    shop.sql("UPDATE payment.payment SET due_at = now() WHERE id = 3")
        .await;
    shop.work().await;
    assert_eq!(shop.state(3).await, "received");
}

/// Staff can be a little late, as long as nobody has ended the payment.
#[sqlx::test]
async fn the_first_one_decides(db: PgPool) {
    let shop = shop(&db).await;
    shop.buy(later("sales.order/1", TRANSFER)).await.unwrap();
    shop.sql("UPDATE payment.payment SET due_at = now()").await;
    assert_eq!(receive(&shop, 1, exact()).await.0, 200);
    assert_eq!(shop.state(1).await, "received");
}

#[sqlx::test]
async fn what_does_not_fit(db: PgPool) {
    let shop = shop(&db).await;
    let digital = NewPayment {
        is_shipped: false,
        time_zone: TimeZone::default(),
        ..later("sales.order/1", CASH)
    };
    let without = NewPayment {
        token: None,
        ..new("sales.order/1", "")
    };
    let elsewhere = NewPayment {
        market: 2,
        ..later("sales.order/1", CASH)
    };
    for (new, expected) in [
        (digital, "provider not_shipped"),
        (without, "token required"),
        (elsewhere, "provider not_offered"),
    ] {
        let Err(CommandError::Invalid(problems)) = shop.buy(new).await else {
            panic!("{expected}")
        };
        let found: Vec<_> = problems
            .iter()
            .map(|one| format!("{} {}", one.field, one.code))
            .collect();
        assert!(found.contains(&expected.to_owned()), "{found:?}");
        assert!(
            expected == "token required" || !found.contains(&"token required".to_owned()),
            "{found:?}"
        );
    }
    // A transfer is fine for everything, and a token that nobody needs is not saved.
    let extra = NewPayment {
        is_shipped: false,
        time_zone: TimeZone::default(),
        ..new("sales.order/1", "4242424242424242")
    };
    let extra = NewPayment {
        provider: TRANSFER.to_owned(),
        ..extra
    };
    let id = shop.buy(extra).await.unwrap();
    assert_eq!(shop.text("SELECT token FROM payment.payment").await, None);
    assert_eq!(shop.state(id).await, "waiting");
    let cash = NewPayment {
        provider: CASH.to_owned(),
        ..new("sales.order/3", "4242424242424242")
    };
    let id = shop.buy(cash).await.unwrap();
    assert_eq!(shop.state(id).await, "to_collect");
    let tokens = "SELECT count(token) FROM payment.payment";
    assert_eq!(shop.number(tokens).await, 0);
    // Only a company can say that it has the money of a card.
    let card = shop.buy(new("sales.order/2", "wait")).await.unwrap();
    assert_eq!(receive(&shop, card, exact()).await.0, 409);
    assert_eq!(shop.state(card).await, "waiting");
    assert_eq!(receive(&shop, card, exact()).await.0, 409);
    // There is nothing to try.
    for provider in [CASH, TRANSFER] {
        let trial = json!({"market": "1", "provider": provider, "token": "a", "amount": money("1.00", "EUR")});
        let (status, answer) = shop.try_it(&trial).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec!["provider not_a_test".to_owned()])
        );
    }
    let editor = shop.app(&["payment.view", "payment.edit"]).await;
    let receive = shop
        .send(&editor, "POST", "/payments/1/receive", Some(&exact()))
        .await;
    assert_eq!(receive.0, 403);
}

#[sqlx::test]
async fn only_what_is_open_is_in_the_list(db: PgPool) {
    let shop = shop(&db).await;
    for (purpose, provider) in [
        ("sales.order/1", CASH),
        ("sales.order/2", TRANSFER),
        ("sales.order/3", CASH),
        ("other.thing/4", CASH),
        ("sales.orders/5", CASH),
        ("sales.order/6", TRANSFER),
    ] {
        shop.buy(later(purpose, provider)).await.unwrap();
    }
    shop.buy(new("sales.order/7", "wait")).await.unwrap();
    shop.settle(7).await;
    let list = async |after, limit| {
        let found = unpaid(&shop.database, "sales.order", after, limit)
            .await
            .unwrap();
        found
            .iter()
            .map(|one| (one.id, word(one)))
            .collect::<Vec<_>>()
    };
    let one = |id: i64, state: &str| (id, state.to_owned());
    let all = [
        one(1, "to_collect"),
        one(2, "waiting"),
        one(3, "to_collect"),
        one(6, "waiting"),
    ];
    assert_eq!(list(None, 9).await, all);
    assert_eq!(list(Some(1), 2).await, all[1..3]);
    receive(&shop, 1, exact()).await;
    shop.sql("UPDATE payment.payment SET due_at = now() WHERE id = 2")
        .await;
    shop.settle(2).await;
    assert_eq!(list(None, 9).await, all[2..]);
}

/// Methods and payments from before the version with this.
#[sqlx::test(migrations = false)]
async fn a_shop_from_before(db: PgPool) {
    let first = include_str!("../migrations/0001_payment.sql");
    let old = "INSERT INTO market VALUES (1, 3, '{test,bank}', '{A,B}'), (2, 1, '{}', '{}');
         INSERT INTO payment (market_id, provider, test, minor, currency, token, state, reference)
             VALUES (1, 'bank', false, 5, 'EUR', 'a', 'waiting', 'r'), (1, 'bank', false, 5, 'EUR', NULL, 'approved', 's');";
    let second = include_str!("../migrations/0002_pay_later.sql");
    let all = format!("CREATE SCHEMA old; SET search_path = old; {first}; {old} {second}");
    let mut own = db.acquire().await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(all))
        .execute(&mut *own)
        .await
        .unwrap();
    let kept: Vec<String> = sqlx::query_scalar(
        "SELECT concat_ws(' ', market_id, instructions::text, days::text) FROM old.market ORDER BY 1",
    )
    .fetch_all(&mut *own)
    .await
    .unwrap();
    assert_eq!(kept, ["1 {NULL,NULL} {NULL,NULL}", "2 {} {}"]);
}
