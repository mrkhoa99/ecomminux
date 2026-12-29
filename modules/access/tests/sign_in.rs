//! Signing in over HTTP. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use access::api::{StaffMessageKind, SwitchOff, SwitchOn};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, OWNER, PASSWORD, TEST, problem, session, shop};

const NEW: &str = "another long password";

#[sqlx::test(migrations = false)]
async fn every_request_counts_as_the_staff_member(db: PgPool) {
    let shop = shop(&db).await;
    let role = shop.role("Roles", &["access.manage"]).await;
    let (anna, first) = shop.colleague(ANNA, &[role]).await;
    let (status, answer) = shop.sign_in(" Anna@Example.com ", PASSWORD).await;
    assert_eq!(answer["staff"], json!(anna.to_string()), "{status}");
    let second = session((status, answer));
    let new = json!({"name": "Helpers", "permissions": []});
    assert_eq!(shop.ask(&second, "POST", "roles", new).await.0, 200);
    let sql = "SELECT caller FROM audit.entry WHERE command = 'access.add_role' ORDER BY id DESC";
    assert_eq!(shop.texts(sql).await[0], format!("staff {anna}"));

    // Each device has its own sign-in.
    let out = shop.ask(&first, "DELETE", "sessions", json!({})).await;
    assert_eq!(out, (200, Value::Null));
    assert_eq!(shop.ask(&first, "GET", "me", Value::Null).await.0, 401);
    assert_eq!(shop.ask(&second, "GET", "me", Value::Null).await.0, 200);
}

#[sqlx::test(migrations = false)]
async fn a_sign_in_ends_at_once(db: PgPool) {
    let shop = shop(&db).await;
    let (anna, old) = shop.colleague(ANNA, &[]).await;
    let me = async |who: &str| shop.ask(who, "GET", "me", Value::Null).await.0;
    assert_eq!(me(&old).await, 200);
    // A new password.
    let code = shop.reset(ANNA).await;
    let new = session(shop.choose(&code, NEW).await);
    assert_eq!((me(&old).await, me(&new).await), (401, 200));
    assert_eq!(problem(&shop.sign_in(ANNA, PASSWORD).await).1, "wrong");
    // Switching off, and nothing comes back later. A code of before does not work any more.
    let code = shop.reset(ANNA).await;
    let caller = anna;
    let off = SwitchOff { caller };
    shop.database.execute(&TEST, &off).await.unwrap();
    assert_eq!(me(&new).await, 401);
    assert_eq!(problem(&shop.sign_in(ANNA, NEW).await).1, "wrong");
    let mails = shop.mails().len();
    shop.ask_reset(ANNA).await;
    assert_eq!(shop.mails().len(), mails);
    let on = SwitchOn { caller };
    shop.database.execute(&TEST, &on).await.unwrap();
    assert_eq!(me(&new).await, 401);
    assert_eq!(shop.choose(&code, PASSWORD).await.0, 422);
    // After 12 hours.
    let late = session(shop.sign_in(ANNA, NEW).await);
    let sql = "SELECT count(*) FROM access.session WHERE caller_id = 2 AND expires_at
             BETWEEN now() + interval '11 hours 59 minutes' AND now() + interval '12 hours'";
    assert_eq!(shop.number(sql).await, 1);
    shop.sql("UPDATE access.session SET expires_at = now()")
        .await;
    assert_eq!(me(&late).await, 401);
    // The next sign-in removes it.
    session(shop.sign_in(ANNA, NEW).await);
    let sql = "SELECT count(*) FROM access.session";
    assert_eq!(shop.number(sql).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_wrong_password_and_an_unknown_address_look_the_same(db: PgPool) {
    let shop = shop(&db).await;
    let (_, _) = shop.colleague(ANNA, &[]).await;
    let mut answers = Vec::new();
    let mut times = [Duration::MAX; 2];
    for _ in 0..5 {
        for (email, time) in [ANNA, "nobody@example.com"].into_iter().zip(&mut times) {
            let begin = Instant::now();
            let (status, mut answer) = shop.sign_in(email, "wrong password").await;
            *time = begin.elapsed().min(*time);
            answer["request_id"] = Value::Null;
            answers.push((status, answer));
        }
    }
    assert!(answers.iter().all(|answer| *answer == answers[0]));
    assert_eq!(
        problem(&answers[0]),
        ("password".to_owned(), "wrong".to_owned())
    );
    // Without the check of a password that belongs to nobody, it would be a small part of the time.
    assert!(times[1] * 2 > times[0], "{times:?}");
    // The right password forgets the wrong ones.
    session(shop.sign_in(ANNA, PASSWORD).await);
    for _ in 0..10 {
        assert_eq!(problem(&shop.sign_in(ANNA, "x").await).1, "wrong");
    }
    let blocked = shop.sign_in(ANNA, PASSWORD).await;
    assert_eq!(problem(&blocked).1, "blocked");
    shop.sql("UPDATE access.login SET failed_at = now() - interval '15 minutes'")
        .await;
    session(shop.sign_in(ANNA, PASSWORD).await);
}

#[sqlx::test(migrations = false)]
async fn a_new_password_ends_the_block(db: PgPool) {
    let shop = shop(&db).await;
    shop.colleague(ANNA, &[]).await;
    for _ in 0..11 {
        shop.sign_in(ANNA, "x").await;
    }
    let code = shop.reset(ANNA).await;
    session(shop.choose(&code, NEW).await);
    session(shop.sign_in(ANNA, NEW).await);
}

#[sqlx::test(migrations = false)]
async fn many_wrong_passwords_at_once_are_all_counted(db: PgPool) {
    let shop = shop(&db).await;
    shop.colleague(ANNA, &[]).await;
    let tries = (0..12).map(|_| shop.sign_in(ANNA, "x"));
    let mut codes = Vec::new();
    for answer in join(tries).await {
        codes.push(problem(&answer).1);
    }
    let wrong = codes.iter().filter(|code| *code == "wrong").count();
    assert_eq!(wrong, 10, "{codes:?}");
    let sql = "SELECT failures::bigint FROM access.login WHERE caller_id = 2";
    assert_eq!(shop.number(sql).await, 10);
}

/// Runs them at the same time.
async fn join<F: Future>(all: impl Iterator<Item = F>) -> Vec<F::Output> {
    let mut all: Vec<_> = all.map(|one| (Box::pin(one), None)).collect();
    std::future::poll_fn(move |context| {
        for (work, output) in &mut all {
            if output.is_none()
                && let std::task::Poll::Ready(value) = work.as_mut().poll(context)
            {
                *output = Some(value);
            }
        }
        if all.iter().any(|(_, output)| output.is_none()) {
            return std::task::Poll::Pending;
        }
        let outputs = all.iter_mut().filter_map(|(_, output)| output.take());
        std::task::Poll::Ready(outputs.collect())
    })
    .await
}

#[sqlx::test(migrations = false)]
async fn a_code_works_once_and_not_for_long(db: PgPool) {
    let shop = shop(&db).await;
    shop.colleague(ANNA, &[]).await;
    let kinds: Vec<_> = shop.mails().iter().map(|mail| mail.kind).collect();
    assert_eq!(kinds[1], StaffMessageKind::Invitation);
    let code = shop.reset(ANNA).await;
    assert_eq!(shop.mails()[2].kind, StaffMessageKind::Reset);
    // A password that is not allowed does not use it up.
    for wrong in ["eleven char", &"x".repeat(201)] {
        let answer = shop.choose(&code, wrong).await;
        assert_eq!(problem(&answer).0, "password");
    }
    session(shop.choose(&code, NEW).await);
    let again = shop.choose(&code, NEW).await;
    assert_eq!(problem(&again), ("code".to_owned(), "invalid".to_owned()));
    // An hour for a new password.
    let late = shop.reset(ANNA).await;
    let within = |kind: &str, time: &str| {
        format!(
            "SELECT count(*) FROM access.code WHERE kind = '{kind}' AND expires_at
             BETWEEN now() + interval '{time}' - interval '1 minute' AND now() + interval '{time}'"
        )
    };
    assert_eq!(shop.number(&within("reset", "1 hour")).await, 1);
    shop.sql("UPDATE access.code SET expires_at = now()").await;
    assert_eq!(problem(&shop.choose(&late, NEW).await).0, "code");
    // 3 days for an invitation.
    let owner = shop.owner().await;
    let ben = json!({"name": "Ben", "email": "ben@example.com"});
    shop.ask(&owner, "POST", "staff", ben).await;
    shop.worker.run_waiting_jobs().await;
    assert_eq!(shop.number(&within("invitation", "3 days")).await, 1);
}

#[sqlx::test(migrations = false)]
async fn asking_for_a_new_password_says_nothing_and_has_a_limit(db: PgPool) {
    let shop = shop(&db).await;
    shop.colleague(ANNA, &[]).await;
    shop.sql("DELETE FROM access.code").await;
    let before = shop.mails().len();
    for _ in 0..5 {
        shop.ask_reset(ANNA).await;
    }
    shop.ask_reset("nobody@example.com").await;
    assert_eq!(shop.mails().len(), before + 3);
    // Each of them works, until one is used.
    let codes: Vec<_> = shop.mails()[before..]
        .iter()
        .map(|mail| mail.code.clone())
        .collect();
    session(shop.choose(&codes[0], NEW).await);
    assert_eq!(shop.choose(&codes[1], PASSWORD).await.0, 422);
}

#[sqlx::test(migrations = false)]
async fn a_message_that_was_not_sent_gets_a_new_code(db: PgPool) {
    let shop = shop(&db).await;
    shop.colleague(ANNA, &[]).await;
    shop.mailbox.fails.store(true, Ordering::Relaxed);
    let first = shop.reset(ANNA).await;
    shop.mailbox.fails.store(false, Ordering::Relaxed);
    shop.sql("UPDATE kernel.job SET next_at = now()").await;
    shop.worker.run_waiting_jobs().await;
    let second = shop.last_code();
    assert_ne!(first, second);
    assert_eq!(shop.choose(&first, NEW).await.0, 422);
    session(shop.choose(&second, NEW).await);
}

#[sqlx::test(migrations = false)]
async fn a_customer_with_the_same_address_is_somebody_else(db: PgPool) {
    let shop = shop(&db).await;
    let (_, staff) = shop.colleague(ANNA, &[]).await;
    let new = json!({"name": "Anna", "email": ANNA, "password": "as a customer"});
    let customer = shop.send(None, "POST", "customer/accounts", new).await;
    let customer = session(customer);
    assert_eq!(shop.sign_in(ANNA, "as a customer").await.0, 422);
    let body = json!({"email": ANNA, "password": PASSWORD});
    let wrong = shop.send(None, "POST", "customer/sessions", body).await;
    assert_eq!(wrong.0, 422);
    let get = async |who, address| shop.send(Some(who), "GET", address, Value::Null).await.0;
    assert_eq!(get(&customer, "admin/access/me").await, 401);
    assert_eq!(get(&staff, "customer/me").await, 401);
    // A role is only for the staff member.
    assert_eq!(get(&customer, "admin/access/staff").await, 403);
}

/// SC-002.
#[sqlx::test(migrations = false)]
async fn no_sign_in_with_the_old_password_works_after_a_new_one(db: PgPool) {
    let shop = shop(&db).await;
    shop.colleague(ANNA, &[]).await;
    let (mut old, mut signed_in) = (PASSWORD.to_owned(), 0);
    for round in 0..6 {
        shop.sql("DELETE FROM access.code; UPDATE access.login SET failures = 0")
            .await;
        let code = shop.reset(ANNA).await;
        let new = format!("password number {round}");
        let sign_ins = join((0..6).map(|_| shop.sign_in(ANNA, &old)));
        let (answers, chosen) = tokio::join!(sign_ins, async {
            // Not always at the same moment.
            tokio::time::sleep(Duration::from_millis(round * 12)).await;
            shop.choose(&code, &new).await
        });
        let chosen = session(chosen);
        for (status, answer) in answers {
            if status == 200 {
                signed_in += 1;
                let who = answer["session"].as_str().unwrap();
                assert_eq!(shop.ask(who, "GET", "me", Value::Null).await.0, 401);
            }
        }
        assert_eq!(shop.ask(&chosen, "GET", "me", Value::Null).await.0, 200);
        old = new;
    }
    // Otherwise the test has shown nothing.
    assert!(signed_in > 0);
}

#[sqlx::test(migrations = false)]
async fn a_code_for_two_at_once_works_for_one(db: PgPool) {
    let shop = shop(&db).await;
    shop.colleague(ANNA, &[]).await;
    let code = shop.reset(ANNA).await;
    let new: Vec<_> = (0..4).map(|n| format!("password number {n}")).collect();
    let answers = join(new.iter().map(|new| shop.choose(&code, new))).await;
    let good = answers.iter().filter(|(status, _)| *status == 200);
    assert_eq!(good.count(), 1);
    // The owner has one from the start.
    let sql = "SELECT count(*) FROM access.session WHERE caller_id = 2";
    assert_eq!(shop.number(sql).await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_owner_is_not_known_by_a_text_for_something_else(db: PgPool) {
    let shop = shop(&db).await;
    let text = shop.owner().await;
    for wrong in [
        text.replace("ecomminux_staff_", "ecomminux_"),
        text.replace("ecomminux_staff_", "ecomminux_customer_"),
        text.replace("ecomminux_staff_", "ecomminux_step_"),
        text[..text.len() - 1].to_owned(),
        "ecomminux_staff_".to_owned(),
    ] {
        assert_eq!(shop.ask(&wrong, "GET", "me", Value::Null).await.0, 401);
    }
    assert_eq!(shop.sign_in(OWNER, "").await.0, 422);
}
