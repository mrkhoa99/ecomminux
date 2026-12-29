//! Staff set up a phone and sign in with it. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::time::Duration;

use access::api::{SignInStep, add_step};
use ecomminux_kernel::Module;
use ecomminux_kernel::access::Answering;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::hook::Hook;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, App, OLGA, Shop, problem, session, shop, shop_with, shop_with_keys};

#[sqlx::test(migrations = false)]
async fn a_phone_protects_the_sign_in(db: PgPool) {
    let shop = shop(&db).await;
    let olga = shop.sign_in(OLGA).await;
    let state = async || {
        let answer = shop.send(Some(&olga), "GET", "second_step/phone", Value::Null);
        answer.await.1
    };
    let none = json!({"active": false, "spare_codes": 0, "needed": false});
    assert_eq!(state().await, none);
    let begun = shop.setup(&olga, json!({})).await;
    let url = begun.1["url"].as_str().unwrap();
    let app = App::of(begun.clone());
    let start = "otpauth://totp/Shop:olga%40example.com?secret=";
    assert_eq!(url, format!("{start}{}&issuer=Shop", app.secret));
    assert_eq!(app.spares.len(), 10);

    // It does not count before the first code, so a picture that nobody has scanned locks nobody out.
    assert_eq!(state().await, none);
    shop.sign_in(OLGA).await;
    let wrong = shop.phone(&olga, "PUT", &app.wrong()).await;
    assert_eq!(problem(&wrong), ("code", "wrong"));
    assert_eq!(
        problem(&shop.phone(&olga, "PUT", &app.spares[0]).await).1,
        "wrong"
    );
    assert_eq!(shop.phone(&olga, "PUT", &app.code(0)).await.0, 200);
    let all = json!({"active": true, "spare_codes": 10, "needed": true});
    assert_eq!(state().await, all);

    let open = shop.password(OLGA).await;
    assert!(open.get("session").is_none(), "{open}");
    // The code of the setup was used, too.
    let used = shop.answer(&open, &app.code(0)).await;
    assert_eq!(problem(&used), ("answer", "wrong"));
    shop.forget_used_codes().await;
    let code = app.code(0);
    let typed = format!(" {} {}", &code[..3], &code[3..]);
    session(shop.answer(&open, &typed).await);
    let again = shop.password(OLGA).await;
    assert_eq!(problem(&shop.answer(&again, &code).await).1, "wrong");
    // The next one works before its time, for a phone whose clock is a little early.
    session(shop.answer(&again, &app.code(1)).await);
}

#[sqlx::test(migrations = false)]
async fn the_same_code_at_once_lets_one_in(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let olga = shop.sign_in(OLGA).await;
    let app = shop.add_phone(&olga).await;
    for code in [app.code(0), app.spares[0].clone()] {
        let mut opens = Vec::new();
        for _ in 0..10 {
            opens.push(shop.password(OLGA).await);
        }
        let tries: Vec<_> = opens
            .into_iter()
            .map(|open| {
                let (shop, code) = (Arc::clone(&shop), code.clone());
                tokio::spawn(async move { shop.answer(&open, &code).await })
            })
            .collect();
        let mut inside = 0;
        for one in tries {
            inside += u32::from(one.await.unwrap().0 == 200);
        }
        assert_eq!(inside, 1);
    }
}

/// The one before only makes it likely that two of them meet. Here they do.
#[sqlx::test(migrations = false)]
async fn two_checks_of_a_code_wait_for_each_other(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let olga = shop.sign_in(OLGA).await;
    let app = shop.add_phone(&olga).await;
    let opens = [shop.password(OLGA).await, shop.password(OLGA).await];
    let mut other = db.begin().await.unwrap();
    sqlx::query("SELECT FROM second_step.phone FOR UPDATE")
        .execute(&mut *other)
        .await
        .unwrap();
    let tries = opens.map(|open| {
        let (shop, code) = (Arc::clone(&shop), app.code(0));
        tokio::spawn(async move { shop.answer(&open, &code).await.0 })
    });
    let waiting = "SELECT count(*) FROM pg_stat_activity
         WHERE datname = current_database() AND wait_event_type = 'Lock'";
    for _ in 0..500 {
        let count: i64 = sqlx::query_scalar(waiting).fetch_one(&db).await.unwrap();
        if count == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    other.rollback().await.unwrap();
    let mut answers = Vec::new();
    for one in tries {
        answers.push(one.await.unwrap());
    }
    answers.sort_unstable();
    assert_eq!(answers, [200, 422]);
}

#[sqlx::test(migrations = false)]
async fn a_spare_code_works_once(db: PgPool) {
    let shop = shop(&db).await;
    let olga = shop.sign_in(OLGA).await;
    let app = shop.add_phone(&olga).await;
    let open = shop.password(OLGA).await;
    // People type it in small letters and without lines.
    let typed = app.spares[3].to_lowercase().replace('-', " ");
    session(shop.answer(&open, &typed).await);
    let open = shop.password(OLGA).await;
    assert_eq!(
        problem(&shop.answer(&open, &app.spares[3]).await).1,
        "wrong"
    );
    session(shop.answer(&open, &app.spares[4]).await);
    let audit = "SELECT c::text FROM audit.entry_change c WHERE c::text LIKE '%spare_code_used%'";
    assert_eq!(shop.texts(audit).await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn an_open_laptop_is_not_enough_to_change_the_phone(db: PgPool) {
    let shop = shop(&db).await;
    let olga = shop.sign_in(OLGA).await;
    let old = shop.add_phone(&olga).await;
    let without = shop.setup(&olga, json!({})).await;
    assert_eq!(problem(&without), ("code", "required"));
    let wrong = shop.setup(&olga, json!({"code": old.wrong()})).await;
    assert_eq!(problem(&wrong), ("code", "wrong"));
    let remove = shop.send(Some(&olga), "DELETE", "second_step/phone", json!({}));
    assert_eq!(problem(&remove.await), ("code", "required"));

    let new = App::of(shop.setup(&olga, json!({"code": old.code(0)})).await);
    // Until the new phone has shown a code, the old one counts, also with its spare codes.
    let open = shop.password(OLGA).await;
    assert_eq!(problem(&shop.answer(&open, &new.code(0)).await).1, "wrong");
    assert_eq!(
        problem(&shop.answer(&open, &new.spares[0]).await).1,
        "wrong"
    );
    session(shop.answer(&open, &old.spares[0]).await);
    assert_eq!(shop.phone(&olga, "PUT", &new.code(0)).await.0, 200);
    shop.forget_used_codes().await;
    let open = shop.password(OLGA).await;
    for gone in [&old.code(0), &old.spares[1]] {
        assert_eq!(problem(&shop.answer(&open, gone).await).1, "wrong");
    }
    session(shop.answer(&open, &new.code(0)).await);

    let removed = shop.phone(&olga, "DELETE", &new.spares[0]).await;
    assert_eq!(removed, (200, Value::Null));
    shop.sign_in(OLGA).await;
    assert_eq!(shop.phone(&olga, "DELETE", &new.spares[1]).await.0, 404);
}

#[sqlx::test(migrations = false)]
async fn guesses_count_together(db: PgPool) {
    let shop = shop(&db).await;
    let olga = shop.sign_in(OLGA).await;
    let app = shop.add_phone(&olga).await;
    // The right password in between does not begin again.
    for _ in 0..4 {
        let open = shop.password(OLGA).await;
        assert_eq!(problem(&shop.answer(&open, &app.wrong()).await).1, "wrong");
    }
    let open = shop.password(OLGA).await;
    for _ in 0..3 {
        let wrong = shop.setup(&olga, json!({"code": app.wrong()})).await;
        assert_eq!(problem(&wrong).1, "wrong");
        let wrong = shop.phone(&olga, "DELETE", &app.wrong()).await;
        assert_eq!(problem(&wrong).1, "wrong");
    }
    let right = app.code(0);
    let blocked = [
        shop.answer(&open, &right).await,
        shop.phone(&olga, "DELETE", &right).await,
        shop.setup(&olga, json!({"code": right})).await,
    ];
    for answer in &blocked {
        assert_eq!(problem(answer).1, "blocked");
    }
    shop.sql("UPDATE access.login SET failed_at = now() - interval '15 minutes'")
        .await;
    let open = shop.password(OLGA).await;
    session(shop.answer(&open, &right).await);
}

/// SC-001: `Some` is whether the person must set up a phone first, `None` if the password is enough.
async fn asks(shop: &Shop, email: &str) -> Option<bool> {
    let open = shop.password(email).await;
    if open.get("session").is_some() {
        return None;
    }
    let begin = json!({"continue": open["continue"]});
    let setup = shop.send(None, "POST", "second_step/setups", begin).await;
    assert!([200, 409].contains(&setup.0), "{setup:?}");
    Some(setup.0 == 200)
}

#[sqlx::test(migrations = false)]
async fn the_setting_says_who_needs_it(db: PgPool) {
    let shop = shop(&db).await;
    let olga = shop.sign_in(OLGA).await;
    shop.add_phone(&olga).await;
    let (_, role) = shop.colleague(ANNA, &[]).await;
    shop.colleague("ben@example.com", &[]).await;
    let all = async || {
        [
            asks(&shop, OLGA).await,
            asks(&shop, ANNA).await,
            asks(&shop, "ben@example.com").await,
        ]
    };
    assert_eq!(all().await, [Some(false), None, None]);
    shop.set("needed_for", "nobody").await;
    assert_eq!(all().await, [None, None, None]);
    shop.set("needed_for", "roles").await;
    assert_eq!(all().await, [Some(false), None, None]);
    shop.set("roles", &format!("77, {role}")).await;
    assert_eq!(all().await, [Some(false), Some(true), None]);
    shop.set("needed_for", "everybody").await;
    assert_eq!(all().await, [Some(false), Some(true), Some(true)]);
    shop.set("needed_for", "free").await;
    assert_eq!(all().await, [Some(false), None, None]);
}

#[sqlx::test(migrations = false)]
async fn whoever_needs_a_phone_sets_it_up_while_signing_in(db: PgPool) {
    let shop = shop(&db).await;
    shop.set("needed_for", "everybody").await;
    let open = shop.password(OLGA).await;
    // Without a setup, no answer is right.
    for guess in ["000000", ""] {
        assert_eq!(problem(&shop.answer(&open, guess).await).1, "wrong");
    }
    let begin = async |go_on: &Value| {
        let body = json!({"continue": go_on});
        shop.send(None, "POST", "second_step/setups", body).await
    };
    let app = App::of(begin(&open["continue"]).await);
    assert_eq!(
        problem(&shop.answer(&open, &app.spares[0]).await).1,
        "wrong"
    );
    let signed_in = session(shop.answer(&open, &app.code(0)).await);
    assert_eq!(shop.phone(&signed_in, "DELETE", "x").await.0, 422);

    // Whoever knows the password later cannot bring another phone.
    let open = shop.password(OLGA).await;
    assert_eq!(begin(&open["continue"]).await.0, 409);
    for wrong in [json!("ecomminux_step_unknown"), json!(signed_in)] {
        assert_eq!(problem(&begin(&wrong).await), ("continue", "invalid"));
    }
    shop.sql("UPDATE access.open_step SET expires_at = now()")
        .await;
    assert_eq!(problem(&begin(&open["continue"]).await).1, "invalid");
    // A guest cannot begin at all.
    let guest = shop.send(None, "POST", "second_step/setups", json!({}));
    assert_eq!(guest.await.0, 401);
}

#[sqlx::test(migrations = false)]
async fn a_setup_ends_after_10_minutes(db: PgPool) {
    let shop = shop(&db).await;
    let olga = shop.sign_in(OLGA).await;
    let first = App::of(shop.setup(&olga, json!({})).await);
    let second = App::of(shop.setup(&olga, json!({})).await);
    // Only the last picture counts.
    assert_eq!(shop.phone(&olga, "PUT", &first.code(0)).await.0, 422);
    shop.sql("UPDATE second_step.phone SET new_until = now()")
        .await;
    assert_eq!(shop.phone(&olga, "PUT", &second.code(0)).await.0, 422);
}

#[sqlx::test(migrations = false)]
async fn only_somebody_who_may_do_as_much_removes_a_phone(db: PgPool) {
    let shop = shop(&db).await;
    let olga = shop.sign_in(OLGA).await;
    shop.add_phone(&olga).await;
    let (anna, _) = shop
        .colleague(ANNA, &["access.manage", "setting.view"])
        .await;
    let (ben, _) = shop.colleague("ben@example.com", &["access.manage"]).await;
    let anna_in = shop.sign_in(ANNA).await;
    let ben_in = shop.sign_in("ben@example.com").await;
    shop.add_phone(&anna_in).await;
    shop.add_phone(&ben_in).await;
    let remove = async |who: &str, staff: i64| {
        let address = format!("second_step/staff/{staff}/phone");
        shop.send(Some(who), "DELETE", &address, json!({})).await.0
    };
    assert_eq!(remove(&ben_in, anna).await, 403);
    assert_eq!(remove(&ben_in, 1).await, 403);
    assert_eq!(remove(&anna_in, 1).await, 403);
    assert_eq!(remove(&anna_in, ben).await, 200);
    assert_eq!(remove(&anna_in, ben).await, 404);
    assert_eq!(remove(&olga, anna).await, 200);
    assert_eq!(remove(&olga, 99).await, 404);
    shop.sign_in(ANNA).await;
    shop.colleague("cleo@example.com", &["setting.view"]).await;
    let cleo = shop.sign_in("cleo@example.com").await;
    assert_eq!(remove(&cleo, 1).await, 403);
}

#[sqlx::test(migrations = false)]
async fn the_setting_needs_its_own_permission(db: PgPool) {
    let shop = shop(&db).await;
    let both = ["setting.edit", "second_step.manage"];
    shop.colleague(ANNA, &both[..1]).await;
    shop.colleague("ben@example.com", &both).await;
    for (email, name, value, status) in [
        (ANNA, "needed_for", "nobody", 403),
        (ANNA, "roles", "1", 403),
        (ANNA, "shop_name", "Tea", 200),
        ("ben@example.com", "needed_for", "nobody", 200),
        ("ben@example.com", "needed_for", "some", 422),
        ("ben@example.com", "roles", "Marketing", 422),
    ] {
        let who = shop.sign_in(email).await;
        let address = format!("setting/settings/second_step.{name}");
        let set = json!({"value": value});
        let answer = shop.send(Some(&who), "PUT", &address, set).await;
        assert_eq!(answer.0, status, "{email} {name} {value} {}", answer.1);
    }
}

#[sqlx::test(migrations = false)]
async fn without_the_key_nobody_gets_in_who_needs_a_code(db: PgPool) {
    let shop = shop(&db).await;
    let olga = shop.sign_in(OLGA).await;
    let app = shop.add_phone(&olga).await;
    let other = shop_with_keys(&db, "").await;
    let open = other.password(OLGA).await;
    assert_eq!(other.answer(&open, &app.code(0)).await.0, 409);
    // Spare codes need no key.
    session(other.answer(&open, &app.spares[0]).await);
    shop.colleague(ANNA, &[]).await;
    let anna = other.sign_in(ANNA).await;
    let setup = other.setup(&anna, json!({})).await;
    assert_eq!(setup.0, 409);
    assert!(setup.1.to_string().contains("ECOMMINUX_ENCRYPTION_KEYS"));
}

/// Everybody needs a word, too.
struct Word;

impl Module for Word {
    fn name(&self) -> &'static str {
        "word"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["access"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![add_step(Arc::new(Self))]
    }
}

impl SignInStep for Word {
    fn name(&self) -> &'static str {
        "word"
    }
    fn is_needed<'a>(&'a self, _: &'a Database, _: i64) -> Answering<'a, bool> {
        Box::pin(async { Ok(true) })
    }
    fn check<'a>(&'a self, _: &'a Database, _: i64, answer: &'a str) -> Answering<'a, bool> {
        Box::pin(async move { Ok(answer == "word") })
    }
}

#[sqlx::test(migrations = false)]
async fn a_phone_cannot_be_set_up_at_the_step_of_another_module(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(Word)]).await;
    let open = shop.password(OLGA).await;
    assert_eq!(open["step"], "word");
    let begin = json!({"continue": open["continue"]});
    let refused = shop.send(None, "POST", "second_step/setups", begin).await;
    assert_eq!(problem(&refused), ("continue", "invalid"));
}
