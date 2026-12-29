//! Addresses, codes and passwords must not be in the log or in a job. This test has its own file, because `tracing` shares settings
//! between the tests of one program. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::io::Write;
use std::sync::{Arc, Mutex};

use serde_json::json;
use sqlx::postgres::PgPool;
use support::{ANNA, MAIL_PASSWORD, Mood, shop};

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[sqlx::test]
async fn nothing_personal_is_kept(db: PgPool) {
    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing_subscriber::filter::LevelFilter::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let shop = shop(&db).await;
    let key = shop.key(&["email.send_trial"]).await;
    let mut texts = Vec::new();
    // The server repeats the address or the password in its answers.
    for mood in [
        Mood::Refuses(451),
        Mood::RefusesPassword,
        Mood::Works,
        Mood::Refuses(550),
    ] {
        shop.server.becomes(mood);
        match mood {
            Mood::Refuses(451) => shop.ask("web").await,
            Mood::Refuses(_) => shop.ask("fr").await,
            _ => shop.try_again().await,
        }
        let trial = shop
            .send(Some(&key), "POST", "admin/email/trials", json!({}))
            .await;
        texts.push(trial.1.to_string());
        let jobs: Vec<String> = sqlx::query_scalar("SELECT j::text FROM kernel.job j")
            .fetch_all(&db)
            .await
            .unwrap();
        texts.extend(jobs);
    }
    // The last one is a trial.
    let mails = shop.server.mails.lock().unwrap();
    let start = mails[0].split_once("password#").unwrap().1;
    let code = &start[..20];
    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("an email was not sent") && log.contains("(550)"));
    texts.push(log);
    // "\0shop\0the-mail-password" in base64, as it goes to the server.
    let sent = "AHNob3AAdGhlLW1haWwtcGFzc3dvcmQ=";
    assert!(shop.server.heard(sent));
    for text in &texts {
        for secret in [ANNA, code, MAIL_PASSWORD, sent] {
            let found: Vec<_> = text.lines().filter(|line| line.contains(secret)).collect();
            assert!(found.is_empty(), "{secret}: {found:?}");
        }
    }
}
