//! Emails for customers, and the trial for staff. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, Mood, empty_shop, shop};

const TRIAL: &str = "admin/email/trials";

#[sqlx::test]
async fn a_customer_chooses_a_new_password_with_the_email(db: PgPool) {
    let shop = shop(&db).await;
    shop.ask("web").await;
    assert_eq!(shop.server.count(), 1);
    let (headers, text) = shop.server.last();
    for header in [
        "From: \"The Shop\" <shop@example.org>",
        "To: anna@example.com",
        "Subject: Choose a new password",
        "Auto-Submitted: auto-generated",
        "@example.org>",
    ] {
        assert!(headers.contains(header), "{header} is not in {headers}");
    }
    // A stranger can have chosen the name.
    assert!(!headers.contains("evil") && !text.contains("evil"));
    let (_, code) = text.split_once("https://example.org/password#").unwrap();
    let code = code.split_whitespace().next().unwrap();
    let new = json!({"code": code, "password": "another password"});
    let (status, answer) = shop.send(None, "PUT", "customer/password", new).await;
    assert_eq!(status, 200, "{answer}");
    assert!(shop.jobs().await.is_empty());
    assert!(shop.server.heard("AUTH"));
}

/// The new address gets a link, and the old one a warning without it.
#[sqlx::test]
async fn a_customer_wants_another_address(db: PgPool) {
    let shop = shop(&db).await;
    let who = json!({"email": ANNA, "password": "correct horse"});
    let (_, answer) = shop.send(None, "POST", "customer/sessions", who).await;
    let anna = answer["session"].as_str().unwrap();
    let change = json!({"email": "new@example.com", "password": "correct horse", "channel": "web"});
    let address = "customer/me/email-changes";
    let asked = shop.send(Some(anna), "POST", address, change).await;
    assert_eq!(asked, (200, Value::Null));
    shop.worker.run_waiting_jobs().await;
    assert_eq!((shop.server.count(), shop.jobs().await.len()), (2, 0));
    let mails = shop.server.mails.lock().unwrap();
    let to = |address: &str| {
        let to = format!("To: {address}");
        let mut mails = mails.iter().filter(|mail| mail.contains(&to));
        (mails.next().unwrap(), mails.count())
    };
    let ((link, more), (warning, _)) = (to("new@example.com"), to(ANNA));
    assert_eq!(more, 0);
    assert!(link.contains("Subject: Confirm your new email address"));
    assert!(link.contains("https://example.org/email#"), "{link}");
    assert!(warning.contains("Subject: Your email address will change"));
    assert!(!warning.contains("https://") && !warning.contains("new@example.com"));
    // The new address can belong to a stranger.
    assert!(!link.contains(ANNA) && !link.contains("evil"), "{link}");
}

#[sqlx::test]
async fn a_failure_that_can_pass_is_tried_again(db: PgPool) {
    let shop = shop(&db).await;
    shop.server.becomes(Mood::Refuses(451));
    shop.ask("web").await;
    assert_eq!(shop.jobs().await[0].0, "waiting");
    shop.server.becomes(Mood::RefusesPassword);
    shop.try_again().await;
    let (state, error) = shop.jobs().await.remove(0);
    assert_eq!(state, "waiting");
    assert!(error.contains("password (535)"), "{error}");
    assert_eq!(shop.server.count(), 0);
    shop.server.becomes(Mood::Works);
    shop.try_again().await;
    assert_eq!((shop.server.count(), shop.jobs().await.len()), (1, 0));
}

#[sqlx::test]
async fn an_address_that_does_not_exist_is_given_up(db: PgPool) {
    let shop = shop(&db).await;
    shop.server.becomes(Mood::Refuses(550));
    shop.ask("web").await;
    assert_eq!(shop.jobs().await[0].0, "given_up");
}

#[sqlx::test]
async fn an_error_names_the_missing_setting(db: PgPool) {
    let shop = empty_shop(&db).await;
    let port = shop.server.port.to_string();
    shop.ask("web").await;
    for (name, value) in [
        ("server", "127.0.0.1"),
        ("sender", "shop@example.org"),
        ("reset_link", "https://example.org/{code}"),
    ] {
        let (state, error) = shop.jobs().await.remove(0);
        assert_eq!(state, "waiting");
        assert!(error.contains(&format!("email.{name} ")), "{name}: {error}");
        shop.set(None, name, value).await;
        shop.try_again().await;
    }
    shop.set(None, "port", &port).await;
    shop.set(None, "encryption", "none").await;
    shop.set(None, "user", "shop").await;
    shop.try_again().await;
    let error = shop.jobs().await.remove(0).1;
    assert!(error.contains("email.password "), "{error}");
    shop.set_password(None, "x").await;
    shop.try_again().await;
    assert_eq!((shop.server.count(), shop.jobs().await.len()), (1, 0));
}

#[sqlx::test]
async fn a_channel_has_its_own_text_and_account(db: PgPool) {
    let shop = shop(&db).await;
    let french = Some("catalog.channel:2");
    shop.set(french, "sender", "boutique@example.fr").await;
    shop.set(french, "reset_subject", "Nouveau mot de passe")
        .await;
    shop.set(french, "reset_text", "Voilà un été :\n{link}\nÀ bientôt")
        .await;
    shop.set(french, "reset_link", "https://example.fr/{code}")
        .await;
    shop.set(french, "user", "boutique").await;
    shop.set_password(french, "secret").await;
    shop.set(Some("catalog.market:1"), "sender_name", "Europe")
        .await;
    let market = Some("catalog.market:1");
    shop.set(market, "reset_subject", "For all of Europe").await;
    shop.ask("fr").await;
    let (headers, text) = shop.server.last();
    assert!(
        headers.contains("Europe <boutique@example.fr>"),
        "{headers}"
    );
    assert!(headers.contains("Subject: Nouveau mot de passe"));
    assert!(
        text.starts_with("Voilà un été :\nhttps://example.fr/"),
        "{text}"
    );
    // "\0boutique\0secret" in base64.
    assert!(shop.server.heard("AUTH PLAIN AGJvdXRpcXVlAHNlY3JldA=="));
    shop.ask("web").await;
    let (headers, text) = shop.server.last();
    assert!(headers.contains("Europe <shop@example.org>"), "{headers}");
    assert!(text.contains("https://example.org/password#"));
    assert!(headers.contains("Subject: For all of Europe"), "{headers}");
}

#[sqlx::test]
async fn staff_send_a_trial_to_the_shop(db: PgPool) {
    let shop = shop(&db).await;
    let other = shop.key(&["setting.edit", "setting.view"]).await;
    let refused = shop.send(Some(&other), "POST", TRIAL, json!({})).await;
    assert_eq!(
        (refused.0, shop.server.lines.lock().unwrap().len()),
        (403, 0)
    );
    let key = shop.key(&["email.send_trial"]).await;
    for body in [json!({}), json!({"channel": "fr"})] {
        let sent = shop.send(Some(&key), "POST", TRIAL, body).await;
        assert_eq!(sent, (200, Value::Null));
    }
    assert_eq!(shop.server.count(), 2);
    let (headers, text) = shop.server.last();
    assert!(
        headers.contains("To: shop@example.org") && headers.contains("Subject: [Trial] Choose")
    );
    assert!(text.contains("https://example.org/password#trial"));
    // Nobody can write to somebody else with it.
    let body = json!({"to": ANNA});
    let _ = shop.send(Some(&key), "POST", TRIAL, body).await;
    assert!(!shop.server.heard(ANNA));

    shop.server.becomes(Mood::RefusesPassword);
    let (status, answer) = shop.send(Some(&key), "POST", TRIAL, json!({})).await;
    assert_eq!(status, 422);
    assert!(answer.to_string().contains("password (535)"), "{answer}");
    let (status, _) = shop
        .send(Some(&key), "POST", TRIAL, json!({"channel": "9"}))
        .await;
    assert_eq!(status, 404);
}

/// The server offers no encryption. A thief between the shop and the server can also hide the offer.
#[sqlx::test]
async fn without_encryption_nothing_is_sent(db: PgPool) {
    let shop = shop(&db).await;
    let key = shop.key(&["email.send_trial"]).await;
    let market = Some("catalog.market:1");
    shop.set(market, "encryption", "starttls").await;
    let (status, answer) = shop
        .send(Some(&key), "POST", TRIAL, json!({"channel": "web"}))
        .await;
    assert_eq!(status, 422);
    assert!(answer.to_string().contains("does not offer"), "{answer}");
    shop.set(Some("catalog.channel:2"), "encryption", "tls")
        .await;
    let (status, _) = shop
        .send(Some(&key), "POST", TRIAL, json!({"channel": "fr"}))
        .await;
    assert_eq!(status, 422);
    assert!(!shop.server.heard("AUTH") && !shop.server.heard("MAIL"));
    assert_eq!(shop.server.count(), 0);
}

/// Ends the program with the test.
struct Encrypted(Child, std::path::PathBuf);

impl Drop for Encrypted {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

/// A server with a certificate that it has made itself. Needs the program `openssl`.
fn server_with_own_certificate(port: u16) -> Encrypted {
    let folder = std::env::temp_dir().join(format!("ecomminux-email-{port}"));
    std::fs::create_dir_all(&folder).unwrap();
    let made = Command::new("openssl")
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
        ])
        .args([
            "-subj",
            "/CN=localhost",
            "-keyout",
            "key.pem",
            "-out",
            "certificate.pem",
        ])
        .current_dir(&folder)
        .stderr(Stdio::null())
        .status();
    assert!(made.unwrap().success());
    let server = Command::new("openssl")
        .args([
            "s_server",
            "-quiet",
            "-key",
            "key.pem",
            "-cert",
            "certificate.pem",
        ])
        .args(["-accept", &port.to_string()])
        .current_dir(&folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    Encrypted(server.unwrap(), folder)
}

#[sqlx::test]
async fn a_certificate_that_nobody_knows_is_refused(db: PgPool) {
    let shop = shop(&db).await;
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let _server = server_with_own_certificate(port);
    let begin = Instant::now();
    while tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .is_err()
    {
        assert!(
            begin.elapsed() < Duration::from_secs(10),
            "openssl did not start"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let french = Some("catalog.channel:2");
    shop.set(french, "server", "localhost").await;
    shop.set(french, "port", &port.to_string()).await;
    shop.set(french, "encryption", "tls").await;
    let key = shop.key(&["email.send_trial"]).await;
    let (status, answer) = shop
        .send(Some(&key), "POST", TRIAL, json!({"channel": "fr"}))
        .await;
    assert_eq!(status, 422);
    assert!(
        answer.to_string().contains("certificate is not valid"),
        "{answer}"
    );
}

#[sqlx::test]
async fn a_silent_server_does_not_hold_a_job(db: PgPool) {
    let shop = shop(&db).await;
    shop.server.becomes(Mood::Silent);
    let begin = Instant::now();
    shop.ask("web").await;
    assert!(
        begin.elapsed() < Duration::from_secs(30),
        "{:?}",
        begin.elapsed()
    );
    assert_eq!(shop.jobs().await[0].0, "waiting");
}

#[sqlx::test]
async fn a_channel_that_has_closed_sends_nothing(db: PgPool) {
    let shop = shop(&db).await;
    shop.server.becomes(Mood::Refuses(451));
    shop.ask("web").await;
    assert_eq!(shop.jobs().await[0].0, "waiting");
    let tried = shop.server.count();
    shop.sql("UPDATE catalog.channel SET open = false WHERE code = 'web'")
        .await;
    shop.server.becomes(Mood::Works);
    shop.try_again().await;
    assert_eq!(shop.server.count(), tried);
}
