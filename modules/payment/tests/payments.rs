//! Stories 1 and 2 with good providers. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use ecomminux_kernel::command::CommandError;
use payment::api::{NewPayment, Token, payment};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Bank, Buy, TEST, WithBank, euro, mistakes, money, new, shop, shop_with, word};

fn trial(token: &str) -> Value {
    json!({"market": "1", "provider": "test", "token": token, "amount": money("12.00", "EUR")})
}

/// Trials work without any method in the market.
#[sqlx::test]
async fn the_token_says_what_the_test_provider_does(db: PgPool) {
    let shop = shop_with(&db, |_| Vec::new()).await;
    let cases = [
        ("approve", json!(["approved", null])),
        ("decline", json!(["declined", "declined"])),
        ("not_enough_money", json!(["declined", "not_enough_money"])),
        ("wrong_details", json!(["declined", "wrong_details"])),
        ("expired", json!(["declined", "expired"])),
        ("anything", json!(["declined", "wrong_details"])),
    ];
    for (place, (token, expected)) in cases.into_iter().enumerate() {
        let id = (place + 1).to_string();
        assert_eq!(shop.try_it(&trial(token)).await, (200, json!({"id": id})));
        let address = format!("/payments/{id}");
        let (_, before) = shop.get(&address).await;
        assert_eq!(before["state"], "new");
        // Without waiting, because nobody else asks for a trial.
        assert_eq!(shop.worker.run_waiting_jobs().await, 1);
        let (status, answer) = shop.get(&address).await;
        assert_eq!(status, 200);
        assert_eq!(json!([answer["state"], answer["reason"]]), expected);
        let sql = format!("SELECT 'test_' || key FROM payment.payment WHERE id = {id}");
        let reference = shop.text(&sql).await;
        let expected = json!({
            "id": id, "purpose": null, "market": "1", "provider": "test", "test": true,
            "amount": money("12.00", "EUR"), "state": expected[0], "reference": reference,
            "reason": expected[1], "url": null, "later": null, "instructions": null, "until": null,
            "cancelled_at": null, "created_at": before["created_at"], "changed_at": answer["changed_at"],
            "until_local": null, "cancelled_at_local": null, "created_at_local": before["created_at_local"],
            "changed_at_local": answer["changed_at_local"], "time_zone": "UTC",
        });
        assert_eq!(answer, expected);
        assert!(answer["changed_at"].as_str() > before["changed_at"].as_str());
    }
    assert_eq!(shop.number("SELECT count(*) FROM kernel.job").await, 0);
}

#[sqlx::test]
async fn the_test_provider_can_wait_for_the_buyer(db: PgPool) {
    let shop = shop_with(&db, |_| Vec::new()).await;
    shop.try_it(&trial("confirm")).await;
    shop.worker.run_waiting_jobs().await;
    let (_, answer) = shop.get("/payments/1").await;
    assert_eq!(answer["state"], "waiting");
    assert_eq!(shop.work().await, 1);
    let (_, answer) = shop.get("/payments/1").await;
    assert_eq!(answer["state"], "approved");
    assert_eq!(
        shop.changes().await,
        [
            "payment 1 created",
            "payment 1 waiting",
            "payment 1 approved"
        ]
    );
}

/// Takes the 20 seconds that a provider may take.
#[sqlx::test]
async fn a_lost_answer_is_found_later(db: PgPool) {
    let shop = shop_with(&db, |_| Vec::new()).await;
    shop.try_it(&trial("timeout")).await;
    let begin = Instant::now();
    assert_eq!(shop.worker.run_waiting_jobs().await, 1);
    let waited = begin.elapsed();
    assert!((20.0..23.0).contains(&waited.as_secs_f32()), "{waited:?}");
    let (_, answer) = shop.get("/payments/1").await;
    assert_eq!(answer["state"], "sent");
    // The provider is not busy any more, so the next attempt can ask at once.
    assert_eq!(shop.work().await, 1);
    let (_, answer) = shop.get("/payments/1").await;
    assert_eq!(answer["state"], "approved");
    let sql = "SELECT count(*) FROM payment.test_payment";
    assert_eq!(shop.number(sql).await, 1);
    assert_eq!(
        shop.changes().await,
        ["payment 1 created", "payment 1 approved"]
    );
}

#[sqlx::test]
async fn wrong_trials(db: PgPool) {
    let shop = shop(&db).await;
    let long = "x".repeat(501);
    for (field, value, expected) in [
        ("market", json!("9"), "market unknown"),
        ("provider", json!("nobody"), "provider unknown"),
        ("provider", json!("bank"), "provider not_a_test"),
        ("amount", money("0.00", "EUR"), "amount invalid"),
        ("amount", money("-1.00", "EUR"), "amount invalid"),
        ("amount", money("12", "JPY"), "amount wrong_currency"),
        ("token", json!(""), "token invalid"),
        ("token", json!(long), "token invalid"),
        ("token", json!("a\nb"), "token invalid"),
        ("token", json!("4242424242424242"), "token card_number"),
        ("token", json!("4242 4242-4242 4242"), "token card_number"),
        // 13 and 19 digits.
        ("token", json!("4222222222222"), "token card_number"),
        ("token", json!("6304000000000000000"), "token card_number"),
        ("token", json!("630400000000"), "token card_number"),
    ] {
        let mut trial = trial("approve");
        trial[field] = value;
        let (status, answer) = shop.try_it(&trial).await;
        assert_eq!(status, 422, "{trial}");
        assert_eq!(mistakes(&answer), [expected], "{trial}");
        assert!(!answer.to_string().contains("4242"));
    }
    // Several at once.
    let wrong =
        json!({"market": "1", "provider": "bank", "token": "", "amount": money("0.00", "EUR")});
    let (_, answer) = shop.try_it(&wrong).await;
    assert_eq!(
        mistakes(&answer),
        ["provider not_a_test", "amount invalid", "token invalid"]
    );
    let long = "x".repeat(500);
    for token in [
        // Wrong check digit, and too short or too long for a card.
        "4242424242424241",
        "42424242426",
        "00000000000000000000",
        "tok_4242424242424242",
        &long,
    ] {
        let (status, answer) = shop.try_it(&trial(token)).await;
        assert_eq!(status, 200, "{answer}");
    }
    let sql = "SELECT count(*) FROM payment.payment";
    assert_eq!(shop.number(sql).await, 5);
}

#[sqlx::test]
async fn a_payment_belongs_to_the_change_that_needs_it(db: PgPool) {
    let shop = shop(&db).await;
    let buy = Buy {
        new: new("sales.order/1", "ok"),
        fail: true,
    };
    shop.database.execute(&TEST, &buy).await.unwrap_err();
    for table in ["payment.payment", "kernel.job"] {
        let sql = format!("SELECT count(*) FROM {table}");
        assert_eq!(shop.number(&sql).await, 0);
    }
    let id = shop.buy(new("sales.order/1", "ok")).await.unwrap();
    // Nobody was asked yet, and the worker leaves it alone for a minute.
    assert_eq!(shop.worker.run_waiting_jobs().await, 0);
    let sql = "SELECT round(extract(epoch FROM next_at - added_at))::bigint FROM kernel.job";
    assert_eq!(shop.number(sql).await, 60);
    assert_eq!(shop.bank.requests(), "");
    let saved = payment(&shop.database, id).await.unwrap();
    assert_eq!(word(&saved), "new");
    assert_eq!(saved.purpose.as_deref(), Some("sales.order/1"));
    assert_eq!(
        (saved.market, saved.test, saved.amount),
        (1, false, euro(1200))
    );

    let done = shop.settle(id).await;
    assert_eq!(word(&done), "approved");
    assert_eq!(done, payment(&shop.database, id).await.unwrap());
    assert!(done.changed_at > saved.changed_at);
    assert!(done.reference.unwrap().starts_with("b-"));
    assert_eq!(shop.bank.requests(), "pay");
    // Nothing is left to do.
    assert_eq!(shop.work().await, 1);
    assert_eq!(shop.number("SELECT count(*) FROM kernel.job").await, 0);
    assert_eq!(shop.bank.requests(), "");
}

/// So that nobody sends goods for it.
#[sqlx::test]
async fn an_order_without_real_money_says_so(db: PgPool) {
    let shop = shop(&db).await;
    let methods = [("bank", "Card"), ("test", "Test")];
    let methods = methods.map(|(provider, name)| json!({"provider": provider, "name": name}));
    let both = json!({"version": "1", "methods": methods});
    assert_eq!(shop.put("/markets/1", &both).await.0, 200);
    for (provider, test) in [("bank", false), ("test", true)] {
        let new = NewPayment {
            provider: provider.to_owned(),
            ..new(provider, "approve")
        };
        let id = shop.buy(new).await.unwrap();
        let done = shop.settle(id).await;
        assert_eq!((word(&done).as_str(), done.test), ("approved", test));
    }
}

#[sqlx::test]
async fn nobody_pays_twice_for_the_same(db: PgPool) {
    let shop = shop(&db).await;
    let conflict = async |purpose: &str| {
        let error = shop.buy(new(purpose, "ok")).await.unwrap_err();
        assert!(matches!(error, CommandError::Conflict(_)), "{error:?}");
    };
    let id = shop.buy(new("sales.order/1", "no")).await.unwrap();
    conflict("sales.order/1").await;
    assert_eq!(shop.state(id).await, "declined not_enough_money");
    // The buyer takes another card.
    let id = shop.buy(new("sales.order/1", "wait")).await.unwrap();
    conflict("sales.order/1").await;
    assert_eq!(shop.state(id).await, "waiting");
    conflict("sales.order/1").await;
    shop.bank.change(|ask, answer| {
        if ask.token.reveal() == "wait" {
            *answer = support::first_answer(&{
                let mut ask = ask.clone();
                ask.token = Token::new("ok");
                ask
            });
        }
    });
    assert_eq!(shop.state(id).await, "approved");
    conflict("sales.order/1").await;
    shop.buy(new("sales.order/2", "ok")).await.unwrap();
    // Trials have no purpose, so there can be many.
    for _ in 0..2 {
        assert_eq!(shop.try_it(&trial("approve")).await.0, 200);
    }
}

#[sqlx::test]
async fn what_an_order_cannot_do(db: PgPool) {
    let shop = shop(&db).await;
    let base = || new("sales.order/1", "ok");
    let cases: [(NewPayment, &str); 6] = [
        (
            NewPayment {
                market: 9,
                ..base()
            },
            "market unknown",
        ),
        // It exists, but the market does not offer it.
        (
            NewPayment {
                provider: "test".to_owned(),
                ..base()
            },
            "provider not_offered",
        ),
        (
            NewPayment {
                market: 2,
                ..base()
            },
            "provider not_offered",
        ),
        (
            NewPayment {
                amount: euro(0),
                ..base()
            },
            "amount invalid",
        ),
        (
            NewPayment {
                amount: "JPY"
                    .parse()
                    .map(|yen| ecomminux_kernel::money::Amount::from_minor(5, yen))
                    .unwrap(),
                ..base()
            },
            "amount wrong_currency",
        ),
        (
            NewPayment {
                token: Some(Token::new("4242424242424242")),
                ..base()
            },
            "token card_number",
        ),
    ];
    for (new, expected) in cases {
        let Err(CommandError::Invalid(problems)) = shop.buy(new).await else {
            panic!("{expected}")
        };
        let found: Vec<_> = problems
            .iter()
            .map(|one| format!("{} {}", one.field, one.code))
            .collect();
        assert!(found.contains(&expected.to_owned()), "{found:?}");
    }
    for purpose in ["", &"x".repeat(201)] {
        let error = shop.buy(new(purpose, "ok")).await.unwrap_err();
        assert!(matches!(error, CommandError::Internal(_)), "{error:?}");
    }
    for error in [
        payment(&shop.database, 9).await.unwrap_err(),
        payment::api::settle(&shop.database, 9).await.unwrap_err(),
    ] {
        assert_eq!(error, CommandError::NotFound("payment"));
    }
}

#[sqlx::test]
async fn a_token_goes_after_the_result(db: PgPool) {
    let shop = shop(&db).await;
    let token = "SELECT token FROM payment.payment ORDER BY id DESC LIMIT 1";
    for (place, last) in ["ok", "no", "wait"].into_iter().enumerate() {
        let new = new(&format!("sales.order/{place}"), last);
        assert_eq!(format!("{:?}", new.token), "Some(Token(hidden))");
        assert!(!format!("{new:?}").contains(&format!("\"{last}\"")));
        let id = shop.buy(new).await.unwrap();
        assert_eq!(shop.text(token).await.as_deref(), Some(last));
        shop.settle(id).await;
        let left = shop.text(token).await;
        assert_eq!(left.as_deref(), (last == "wait").then_some("wait"));
    }
    shop.try_it(&trial("secret-token")).await;
    let sql = "SELECT string_agg(input::text, '') FROM kernel.job";
    assert!(!shop.text(sql).await.unwrap().contains("secret"));
    for address in ["/payments/4", "/payments"] {
        let (_, answer) = shop.get(address).await;
        assert!(!answer.to_string().contains("secret"), "{answer}");
    }
}

#[sqlx::test]
async fn staff_read_the_newest_first(db: PgPool) {
    let shop = shop(&db).await;
    for n in 1..=5 {
        shop.buy(new(&format!("sales.order/{n}"), "ok"))
            .await
            .unwrap();
    }
    let ids = |answer: &Value| {
        let items = answer["items"].as_array().unwrap().iter();
        items
            .map(|one| one["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let (status, first) = shop.get("/payments?limit=3").await;
    assert_eq!(
        (status, ids(&first)),
        (200, vec!["5".into(), "4".into(), "3".into()])
    );
    let next = first["next"].as_str().unwrap();
    let (_, second) = shop.get(&format!("/payments?limit=3&after={next}")).await;
    assert_eq!(ids(&second), ["2", "1"]);
    assert_eq!(shop.get("/payments/9").await.0, 404);

    let viewer = shop.app(&["payment.view"]).await;
    let editor = shop.app(&["payment.edit"]).await;
    for address in ["/payments", "/payments/1", "/providers", "/markets/1"] {
        assert_eq!(shop.send(&viewer, "GET", address, None).await.0, 200);
        assert_eq!(shop.send(&editor, "GET", address, None).await.0, 403);
        assert_eq!(shop.send("", "GET", address, None).await.0, 401);
    }
    let body = trial("approve");
    let (status, _) = shop.send(&viewer, "POST", "/trials", Some(&body)).await;
    assert_eq!(status, 403);
}

/// A provider that a module adds twice would get the payments of the other one.
#[sqlx::test]
async fn two_providers_cannot_have_one_code(db: PgPool) {
    struct Again(WithBank);
    impl ecomminux_kernel::Module for Again {
        fn name(&self) -> &'static str {
            "again"
        }
        fn hooks(&self) -> Vec<ecomminux_kernel::hook::Hook> {
            self.0.hooks()
        }
    }
    let shop = shop_with(&db, |bank| {
        vec![
            Box::new(WithBank(bank)),
            Box::new(Again(WithBank(Bank::new()))),
        ]
    })
    .await;
    assert_eq!(shop.get("/providers").await.0, 500);
    let begin = Instant::now();
    assert_eq!(shop.try_it(&trial("approve")).await.0, 500);
    assert!(begin.elapsed() < Duration::from_secs(5));
}
