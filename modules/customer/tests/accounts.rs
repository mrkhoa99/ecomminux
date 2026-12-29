//! Register, sign in, and reset a password. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use customer::Customers;
use customer::api::VIEW;
use ecomminux_kernel::Module;
use ecomminux_kernel::access::SessionOwner;
use ecomminux_kernel::command::CommandError;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{PASSWORD, mistake, session, shop, shop_with};
use tokio::task::JoinSet;

const ANNA: &str = "anna@example.com";
const NEW: &str = "another password";
const FAILURES: &str = "SELECT failures::bigint FROM customer.account WHERE id = 1";

// Story 1

#[sqlx::test(migrations = false)]
async fn a_shopper_registers_and_is_signed_in(db: PgPool) {
    let shop = shop(&db).await;
    let new = json!({"name": " Anna ", "email": " Anna@Example.com ", "password": PASSWORD});
    let (status, answer) = shop.send(None, "POST", "customer/accounts", new).await;
    assert_eq!((status, &answer["customer"]), (200, &json!("1")));
    let me = json!({"customer": "1", "name": "Anna", "email": ANNA});
    let own = session((status, answer));
    assert_eq!(shop.me(&own).await, (200, me));
    let log = "SELECT concat_ws(' ', kind, record_id, action) FROM kernel.change
         WHERE kind LIKE 'customer%'";
    assert_eq!(shop.texts(log).await, ["customer.account 1 created"]);
}

#[sqlx::test(migrations = false)]
async fn an_address_has_one_account(db: PgPool) {
    let shop = shop(&db).await;
    let own = session(shop.register(ANNA).await);
    let again = json!({"name": "Eve", "email": "ANNA@example.com", "password": NEW});
    let again = shop.send(None, "POST", "customer/accounts", again).await;
    assert_eq!(mistake(&again), "email taken");
    assert_eq!(shop.me(&own).await.1["name"], "Anna");
    session(shop.sign_in(ANNA, PASSWORD).await);
    assert_eq!(mistake(&shop.sign_in(ANNA, NEW).await), "password wrong");
}

#[sqlx::test(migrations = false)]
async fn many_registrations_at_once_make_one_account(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let mut work = JoinSet::new();
    for _ in 0..20 {
        let shop = Arc::clone(&shop);
        work.spawn(async move { shop.register(ANNA).await });
    }
    let answers = work.join_all().await;
    let (good, bad): (Vec<_>, Vec<_>) = answers.into_iter().partition(|one| one.0 == 200);
    assert_eq!((good.len(), bad.len()), (1, 19));
    assert!(bad.iter().all(|one| mistake(one) == "email taken"));
    let count = shop.number("SELECT count(*) FROM customer.account").await;
    assert_eq!(count, 1);
    let sessions = shop.number("SELECT count(*) FROM customer.session").await;
    assert_eq!(sessions, 1);
}

#[sqlx::test(migrations = false)]
async fn wrong_input_is_refused(db: PgPool) {
    let shop = shop(&db).await;
    let long = |count: usize| "x".repeat(count);
    let emails = [
        "",
        "anna",
        "@example.com",
        "anna@",
        "anna@example",
        "anna@example..com",
        "a@b@example.com",
        "an na@example.com",
        "anna@example.com\nBcc: all@example.com",
        "Anna <anna@example.com>",
        "a@example.com,b@example.com",
        &format!("{}@example.com", long(243)),
    ];
    for email in emails {
        assert_eq!(
            mistake(&shop.register(email).await),
            "email invalid",
            "{email}"
        );
    }
    let good = json!({"name": "Anna", "email": ANNA, "password": PASSWORD});
    let wrong = [
        ("name", " ".to_owned()),
        ("name", long(101)),
        ("name", "Anna\r\nHello".to_owned()),
        ("password", long(7)),
        ("password", long(201)),
    ];
    for (field, value) in wrong {
        let mut input = good.clone();
        input[field] = json!(value);
        let answer = shop.send(None, "POST", "customer/accounts", input).await;
        assert_eq!(mistake(&answer), format!("{field} invalid"));
    }
    for length in [8, 200] {
        let email = format!("anna{length}@example.com");
        // Letters count, and not bytes.
        let input = json!({"name": "Anna", "email": email, "password": "é".repeat(length)});
        session(shop.send(None, "POST", "customer/accounts", input).await);
        session(shop.sign_in(&email, &"é".repeat(length)).await);
    }
}

#[sqlx::test(migrations = false)]
async fn a_customer_has_one_cart_on_all_devices(db: PgPool) {
    let shop = shop(&db).await;
    let phone = session(shop.register(ANNA).await);
    let laptop = session(shop.sign_in(ANNA, PASSWORD).await);
    let ben = session(shop.register("ben@example.com").await);
    let line = json!({"variant": "1", "quantity": 2});
    let add = shop.send(Some(&phone), "POST", "cart/channels/web/lines", line);
    assert_eq!(add.await.0, 200);
    let lines = async |who: Option<&str>| {
        let (status, cart) = shop
            .send(who, "GET", "cart/channels/web", Value::Null)
            .await;
        assert_eq!(status, 200, "{cart}");
        cart["lines"].as_array().unwrap().len()
    };
    assert_eq!(lines(Some(&phone)).await, 1);
    assert_eq!(lines(Some(&laptop)).await, 1);
    assert_eq!(lines(Some(&ben)).await, 0);
    assert_eq!(lines(None).await, 0);
    // What shoppers do is not in the audit record.
    let audit = "SELECT caller FROM audit.entry WHERE command = 'cart.add_line'";
    assert!(shop.texts(audit).await.is_empty());
}

// Story 2

#[sqlx::test(migrations = false)]
async fn a_wrong_password_and_an_unknown_address_look_the_same(db: PgPool) {
    let shop = shop(&db).await;
    shop.register(ANNA).await;
    let mut wrong = shop.sign_in(ANNA, NEW).await;
    let mut unknown = shop.sign_in("ben@example.com", PASSWORD).await;
    let mut empty = shop.sign_in("not an address", "").await;
    assert_eq!(mistake(&wrong), "password wrong");
    for answer in [&mut wrong, &mut unknown, &mut empty] {
        answer.1["request_id"] = Value::Null;
    }
    assert_eq!(wrong, unknown);
    assert_eq!(wrong, empty);
}

#[sqlx::test(migrations = false)]
async fn an_unknown_address_takes_as_long(db: PgPool) {
    let shop = shop(&db).await;
    shop.register(ANNA).await;
    let mut times = [Vec::new(), Vec::new()];
    for _ in 0..9 {
        for (email, times) in [ANNA, "ben@example.com"].iter().zip(&mut times) {
            let begin = std::time::Instant::now();
            shop.sign_in(email, NEW).await;
            times.push(begin.elapsed());
        }
    }
    let [known, unknown] = times.map(|mut times| {
        times.sort();
        times[4]
    });
    // Without the hash, it would be a small part. The known one also counts the wrong password.
    assert!(unknown * 2 > known, "{unknown:?} and {known:?}");
}

#[sqlx::test(migrations = false)]
async fn many_wrong_passwords_block_an_account(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    let own = session(shop.register(ANNA).await);
    let mut work = JoinSet::new();
    for number in 0..100 {
        let shop = Arc::clone(&shop);
        work.spawn(async move { mistake(&shop.sign_in(ANNA, &format!("guess {number}")).await) });
    }
    let answers = work.join_all().await;
    let wrong = answers
        .iter()
        .filter(|one| *one == "password wrong")
        .count();
    let blocked = answers
        .iter()
        .filter(|one| *one == "password blocked")
        .count();
    assert_eq!((wrong, blocked), (10, 90));
    assert_eq!(shop.number(FAILURES).await, 10);
    let right = shop.sign_in(ANNA, PASSWORD).await;
    assert_eq!(mistake(&right), "password blocked");
    // Somebody who is signed in does not notice it.
    assert_eq!(shop.me(&own).await.0, 200);

    let later = |minutes: u8| {
        format!("UPDATE customer.account SET failed_at = now() - interval '{minutes} minutes'")
    };
    shop.sql(&later(14)).await;
    let right = shop.sign_in(ANNA, PASSWORD).await;
    assert_eq!(mistake(&right), "password blocked");
    shop.sql(&later(16)).await;
    assert_eq!(mistake(&shop.sign_in(ANNA, NEW).await), "password wrong");
    assert_eq!(shop.number(FAILURES).await, 1);
    session(shop.sign_in(ANNA, PASSWORD).await);
    assert_eq!(shop.number(FAILURES).await, 0);
}

/// The right password was checked before the block, and arrives after it.
#[sqlx::test(migrations = false)]
async fn a_block_counts_also_for_a_password_that_is_checked_now(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    shop.register(ANNA).await;
    let mut other = db.begin().await.unwrap();
    let block = "UPDATE customer.account SET failures = 10, failed_at = clock_timestamp()";
    sqlx::raw_sql(block).execute(&mut *other).await.unwrap();
    let own = Arc::clone(&shop);
    let right = tokio::spawn(async move { own.sign_in(ANNA, PASSWORD).await });
    wait_for_locks(&db, 1).await;
    other.commit().await.unwrap();
    assert_eq!(mistake(&right.await.unwrap()), "password blocked");
}

/// Waits until so many commands stand before the lock of an account.
async fn wait_for_locks(db: &PgPool, count: i64) {
    let sql = "SELECT count(*) FROM pg_stat_activity
         WHERE datname = current_database() AND wait_event_type = 'Lock'";
    for _ in 0..1000 {
        let waiting: i64 = sqlx::query_scalar(sql).fetch_one(db).await.unwrap();
        if waiting >= count {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("nobody waits");
}

#[sqlx::test(migrations = false)]
async fn signing_out_ends_one_session(db: PgPool) {
    let shop = shop(&db).await;
    let phone = session(shop.register(ANNA).await);
    let laptop = session(shop.sign_in(ANNA, PASSWORD).await);
    let out = async |who| {
        let address = "customer/sessions";
        shop.send(who, "DELETE", address, json!({})).await
    };
    assert_eq!(out(Some(&phone)).await, (200, Value::Null));
    assert_eq!(shop.me(&phone).await.0, 401);
    assert_eq!(shop.me(&phone).await.1["code"], "unknown_caller");
    assert_eq!(out(Some(&phone)).await.0, 401);
    // An old session never becomes a guest.
    let cart = shop.send(Some(&phone), "GET", "cart/channels/web", Value::Null);
    assert_eq!(cart.await.0, 401);
    assert_eq!(shop.me(&laptop).await.0, 200);
    assert_eq!(out(None).await, (200, Value::Null));
    assert_eq!(shop.me(&laptop).await.0, 200);
    let guest = shop.send(None, "GET", "customer/me", Value::Null).await;
    assert_eq!(guest.0, 401);
}

#[sqlx::test(migrations = false)]
async fn a_session_ends_after_90_days(db: PgPool) {
    let shop = shop(&db).await;
    let (_, answer) = shop.register(ANNA).await;
    let days = "SELECT round(extract(epoch FROM expires_at - now()) / 86400)::bigint
         FROM customer.session";
    assert_eq!(shop.number(days).await, 90);
    assert!(answer["expires_at"].as_str().unwrap().ends_with('Z'));
    let own = session((200, answer));
    shop.sql("UPDATE customer.session SET expires_at = now()")
        .await;
    assert_eq!(shop.me(&own).await.0, 401);
    // A new one deletes the old ones, and leaves those of others.
    let ben = session(shop.register("ben@example.com").await);
    let new = session(shop.sign_in(ANNA, PASSWORD).await);
    let sessions = shop.number("SELECT count(*) FROM customer.session").await;
    assert_eq!(sessions, 2);
    for one in [ben, new] {
        assert_eq!(shop.me(&one).await.0, 200);
    }
}

#[sqlx::test(migrations = false)]
async fn a_session_is_checked_again_after_the_customer_is_known(db: PgPool) {
    let shop = shop(&db).await;
    let phone = session(shop.register(ANNA).await);
    let laptop = session(shop.sign_in(ANNA, PASSWORD).await);
    let known = |error| matches!(error, Err(CommandError::NotAllowed(_)));
    let unknown = Err(CommandError::UnknownCaller);
    let phone = shop.database.caller_of(&phone).await.unwrap();
    let laptop = shop.database.caller_of(&laptop).await.unwrap();
    assert!(known(shop.database.check(&phone, &VIEW).await));
    let end = "UPDATE customer.session SET expires_at = now() WHERE id = 1";
    shop.sql(end).await;
    assert_eq!(shop.database.check(&phone, &VIEW).await, unknown);
    assert!(known(shop.database.check(&laptop, &VIEW).await));
    shop.sql("DELETE FROM customer.session WHERE id = 2").await;
    assert_eq!(shop.database.check(&laptop, &VIEW).await, unknown);
}

#[sqlx::test(migrations = false)]
async fn a_session_is_open_only_for_its_customer(db: PgPool) {
    let shop = shop(&db).await;
    session(shop.register(ANNA).await);
    session(shop.register("ben@example.com").await);
    let sessions = Customers.sessions().unwrap();
    let mut connection = shop.db.acquire().await.unwrap();
    for (customer, session, open) in [(1, 1, true), (2, 2, true), (1, 2, false), (2, 1, false)] {
        let owner = SessionOwner { customer, session };
        let answer = sessions.is_open(&mut connection, owner).await;
        assert_eq!(answer, Ok(open), "{owner:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_changed_text_is_nobody(db: PgPool) {
    let shop = shop(&db).await;
    let text = session(shop.register(ANNA).await);
    let wrong = [
        "ecomminux_customer_".to_owned(),
        text.replace("customer_", ""),
        format!("{text}0"),
        text.to_uppercase(),
    ];
    for wrong in wrong {
        assert_eq!(shop.me(&wrong).await.0, 401, "{wrong}");
    }
    assert_eq!(shop.me(&text).await.0, 200);
}

#[sqlx::test(migrations = false)]
async fn a_customer_has_no_permission(db: PgPool) {
    let shop = shop(&db).await;
    let own = session(shop.register(ANNA).await);
    let audit = shop.send(Some(&own), "GET", "admin/audit/entries", Value::Null);
    let (status, answer) = audit.await;
    assert_eq!((status, &answer["code"]), (403, &json!("not_allowed")));
    let market = json!({"code": "us", "name": "US", "currency": "USD", "countries": ["US"]});
    let change = shop.send(Some(&own), "POST", "admin/catalog/markets", market);
    assert_eq!(change.await.0, 403);
}

// Story 3

#[sqlx::test(migrations = false)]
async fn a_customer_chooses_a_new_password(db: PgPool) {
    let shop = shop(&db).await;
    let old = session(shop.register(ANNA).await);
    let ben = session(shop.register("ben@example.com").await);
    let code = shop.code("Anna@Example.com").await;
    {
        let mails = shop.mailbox.messages.lock().unwrap();
        let mail = &mails[0];
        assert_eq!((&*mail.email, &*mail.name), (ANNA, "Anna"));
        assert_eq!((mail.channel, mails.len()), (1, 1));
    }
    let short = shop.choose(&code, "short").await;
    assert_eq!(mistake(&short), "password invalid");
    // Asking changes nothing.
    assert_eq!(shop.me(&old).await.0, 200);
    let new = session(shop.choose(&code, NEW).await);
    assert_eq!(shop.me(&new).await.1["email"], ANNA);
    assert_eq!(shop.me(&old).await.0, 401);
    assert_eq!(shop.me(&ben).await.0, 200);
    let wrong = shop.sign_in(ANNA, PASSWORD).await;
    assert_eq!(mistake(&wrong), "password wrong");
    session(shop.sign_in(ANNA, NEW).await);
    session(shop.sign_in("ben@example.com", PASSWORD).await);
    let log = "SELECT action FROM kernel.change WHERE kind = 'customer.account'
         AND record_id = 1 ORDER BY id";
    assert_eq!(shop.texts(log).await, ["created", "password_reset"]);
}

#[sqlx::test(migrations = false)]
async fn an_unknown_address_gets_no_message(db: PgPool) {
    let shop = shop(&db).await;
    shop.register(ANNA).await;
    let known = shop.ask_reset(ANNA).await;
    assert_eq!(shop.ask_reset("ben@example.com").await, known);
    assert_eq!(known, (200, Value::Null));
    shop.worker.run_waiting_jobs().await;
    assert_eq!(shop.mails(), 1);
    assert_eq!(mistake(&shop.ask_reset("ben").await), "email invalid");
    let elsewhere = json!({"email": ANNA, "channel": "9"});
    let elsewhere = shop.send(None, "POST", "customer/password-resets", elsewhere);
    assert_eq!(elsewhere.await.0, 404);
}

#[sqlx::test(migrations = false)]
async fn an_old_used_or_unknown_code_does_nothing(db: PgPool) {
    let shop = shop(&db).await;
    shop.register(ANNA).await;
    let used = shop.code(ANNA).await;
    let other = shop.code(ANNA).await;
    session(shop.choose(&used, NEW).await);
    let old = shop.code(ANNA).await;
    let minutes = "SELECT round(extract(epoch FROM expires_at - now()) / 60)::bigint
         FROM customer.reset";
    assert_eq!(shop.number(minutes).await, 60);
    shop.sql("UPDATE customer.reset SET expires_at = now()")
        .await;
    let mut answers = Vec::new();
    // Also the second one, which nobody has used.
    for code in [&used, &other, &old, "", "unknown"] {
        let mut answer = shop.choose(code, PASSWORD).await;
        assert_eq!(mistake(&answer), "code invalid");
        answer.1["request_id"] = Value::Null;
        answers.push(answer);
    }
    assert!(answers.iter().all(|one| *one == answers[0]));
    session(shop.sign_in(ANNA, NEW).await);
}

#[sqlx::test(migrations = false)]
async fn one_of_many_uses_of_a_code_wins(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    shop.register(ANNA).await;
    let code = shop.code(ANNA).await;
    let mut work = JoinSet::new();
    for number in 0..10 {
        let (shop, code) = (Arc::clone(&shop), code.clone());
        work.spawn(async move {
            let password = format!("password {number}");
            (shop.choose(&code, &password).await, password)
        });
    }
    let answers = work.join_all().await;
    let good: Vec<_> = answers.iter().filter(|one| one.0.0 == 200).collect();
    assert_eq!(good.len(), 1);
    let bad = answers.iter().filter(|one| one.0.0 != 200);
    assert!(bad.into_iter().all(|one| mistake(&one.0) == "code invalid"));
    session(shop.sign_in(ANNA, &good[0].1).await);
}

/// Both have found the code before one of them gets the lock.
#[sqlx::test(migrations = false)]
async fn a_code_that_two_requests_have_found_works_once(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    shop.register(ANNA).await;
    let code = shop.code(ANNA).await;
    let mut other = db.begin().await.unwrap();
    let lock = "SELECT FROM customer.account FOR UPDATE";
    sqlx::raw_sql(lock).execute(&mut *other).await.unwrap();
    let mut work = JoinSet::new();
    for _ in 0..2 {
        let (shop, code) = (Arc::clone(&shop), code.clone());
        work.spawn(async move { shop.choose(&code, NEW).await });
    }
    wait_for_locks(&db, 2).await;
    other.commit().await.unwrap();
    let answers = work.join_all().await;
    let good = answers.iter().filter(|one| one.0 == 200).count();
    assert_eq!(good, 1);
}

#[sqlx::test(migrations = false)]
async fn an_address_gets_three_messages_in_an_hour(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    shop.register(ANNA).await;
    let mut work = JoinSet::new();
    for _ in 0..20 {
        let shop = Arc::clone(&shop);
        work.spawn(async move { shop.ask_reset(ANNA).await });
    }
    assert!(work.join_all().await.iter().all(|one| one.0 == 200));
    shop.worker.run_waiting_jobs().await;
    assert_eq!(shop.mails(), 3);
    shop.sql("UPDATE customer.reset SET asked_at = now() - interval '61 minutes'")
        .await;
    shop.code(ANNA).await;
    assert_eq!(shop.mails(), 4);
    shop.sql("UPDATE customer.reset SET asked_at = now() - interval '25 hours'")
        .await;
    shop.code(ANNA).await;
    let left = shop.number("SELECT count(*) FROM customer.reset").await;
    assert_eq!(left, 1, "old ones are deleted");
}

#[sqlx::test(migrations = false)]
async fn a_reset_opens_a_blocked_account(db: PgPool) {
    let shop = shop(&db).await;
    shop.register(ANNA).await;
    shop.sql("UPDATE customer.account SET failures = 10, failed_at = now()")
        .await;
    let blocked = shop.sign_in(ANNA, PASSWORD).await;
    assert_eq!(mistake(&blocked), "password blocked");
    let code = shop.code(ANNA).await;
    session(shop.choose(&code, NEW).await);
    session(shop.sign_in(ANNA, NEW).await);
}

#[sqlx::test(migrations = false)]
async fn a_message_that_fails_is_sent_again(db: PgPool) {
    let shop = shop(&db).await;
    shop.register(ANNA).await;
    shop.mailbox.fails.store(true, Ordering::Relaxed);
    let first = shop.code(ANNA).await;
    shop.mailbox.fails.store(false, Ordering::Relaxed);
    shop.sql("UPDATE kernel.job SET next_at = now()").await;
    shop.worker.run_waiting_jobs().await;
    assert_eq!(shop.mails(), 2);
    let second = shop.mailbox.messages.lock().unwrap()[1].code.clone();
    // Only the last message has a code that works.
    assert_eq!(mistake(&shop.choose(&first, NEW).await), "code invalid");
    session(shop.choose(&second, NEW).await);
    assert_eq!(shop.number("SELECT count(*) FROM kernel.job").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_message_is_not_sent_after_a_new_password(db: PgPool) {
    let shop = shop(&db).await;
    shop.register(ANNA).await;
    let code = shop.code(ANNA).await;
    shop.ask_reset(ANNA).await;
    session(shop.choose(&code, NEW).await);
    shop.worker.run_waiting_jobs().await;
    assert_eq!(shop.mails(), 1);
    assert_eq!(shop.number("SELECT count(*) FROM kernel.job").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_shop_without_messages_keeps_the_job(db: PgPool) {
    let shop = shop_with(&db, false).await;
    shop.register(ANNA).await;
    assert_eq!(shop.ask_reset(ANNA).await, (200, Value::Null));
    shop.worker.run_waiting_jobs().await;
    assert_eq!(shop.number("SELECT count(*) FROM kernel.job").await, 1);
}

/// SC-003. A sign-in that has checked the old password must not win against a new one.
#[sqlx::test(migrations = false)]
async fn no_sign_in_with_an_old_password_stays(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    shop.register(ANNA).await;
    let mut old = PASSWORD.to_owned();
    for round in 0..10 {
        shop.sql("DELETE FROM customer.reset").await;
        let code = shop.code(ANNA).await;
        let mut work = JoinSet::new();
        for _ in 0..6 {
            let (shop, old) = (Arc::clone(&shop), old.clone());
            work.spawn(async move { shop.sign_in(ANNA, &old).await });
        }
        let new = format!("password {round}");
        let own = session(shop.choose(&code, &new).await);
        for answer in work.join_all().await {
            if answer.0 == 200 {
                assert_eq!(shop.me(&session(answer)).await.0, 401);
            }
        }
        assert_eq!(shop.me(&own).await.0, 200);
        old = new;
    }
}

/// The same, but the new password comes exactly between the check and the command.
#[sqlx::test(migrations = false)]
async fn a_password_that_changes_during_the_check_is_refused(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    shop.register(ANNA).await;
    let mut other = db.begin().await.unwrap();
    let change = "UPDATE customer.account SET password = 'another hash'";
    sqlx::raw_sql(change).execute(&mut *other).await.unwrap();
    let own = Arc::clone(&shop);
    let right = tokio::spawn(async move { own.sign_in(ANNA, PASSWORD).await });
    wait_for_locks(&db, 1).await;
    other.commit().await.unwrap();
    assert_eq!(mistake(&right.await.unwrap()), "password wrong");
}
