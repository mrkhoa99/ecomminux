//! A shop with accounts, and a small mail server.

#![allow(dead_code, reason = "not every test file needs everything")]
#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use access::AccessControl;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use access::api::{AddApp, AddOwner, AddRole, CreateKey, GiveRole};
use axum::body::Body;
use axum::http::Request;
use catalog::Catalog;
use catalog::api::{AddChannel, AddMarket, EditChannel, EditMarket};
use customer::Customers;
use ecomminux_http::Api;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::api::Input;
use ecomminux_kernel::command::{Command, Database};
use ecomminux_kernel::encryption::new_key;
use ecomminux_kernel::{Module, Registry, Status, set_up};
use ecomminux_worker::Worker;
use email::Emails;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use setting::Settings;
use setting::api::{SetSecret, SetSetting};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tower::ServiceExt;

pub(crate) static TEST: Caller = Caller::system("test");
pub(crate) const GUEST: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(crate) const MAIL_PASSWORD: &str = "the-mail-password";
pub(crate) const ANNA: &str = "anna@example.com";

/// What the mail server does with the next emails.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mood {
    Works,
    /// Says this instead of taking the address. It repeats the address, as real ones do.
    Refuses(u16),
    RefusesPassword,
    Silent,
}

pub(crate) struct MailServer {
    pub(crate) port: u16,
    pub(crate) mood: Arc<Mutex<Mood>>,
    /// Every line from the shop, and the emails.
    pub(crate) lines: Arc<Mutex<Vec<String>>>,
    pub(crate) mails: Arc<Mutex<Vec<String>>>,
}

impl MailServer {
    pub(crate) async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = Self {
            port: listener.local_addr().unwrap().port(),
            mood: Arc::new(Mutex::new(Mood::Works)),
            lines: Arc::default(),
            mails: Arc::default(),
        };
        let (mood, lines, mails) = (
            Arc::clone(&server.mood),
            Arc::clone(&server.lines),
            Arc::clone(&server.mails),
        );
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let mood = *mood.lock().unwrap();
                tokio::spawn(talk(stream, mood, Arc::clone(&lines), Arc::clone(&mails)));
            }
        });
        server
    }

    pub(crate) fn becomes(&self, mood: Mood) {
        *self.mood.lock().unwrap() = mood;
    }

    pub(crate) fn count(&self) -> usize {
        self.mails.lock().unwrap().len()
    }

    /// The headers and the text of the last email.
    pub(crate) fn last(&self) -> (String, String) {
        let mails = self.mails.lock().unwrap();
        let (headers, text) = mails.last().unwrap().split_once("\r\n\r\n").unwrap();
        let text = if headers.contains("quoted-printable") {
            decode(text)
        } else {
            text.to_owned()
        };
        (headers.to_owned(), text.replace("\r\n", "\n"))
    }

    pub(crate) fn heard(&self, text: &str) -> bool {
        self.lines
            .lock()
            .unwrap()
            .iter()
            .any(|line| line.contains(text))
    }
}

/// Undoes "quoted-printable": `=3D` is `=`, and a `=` at the end of a line joins two lines.
fn decode(text: &str) -> String {
    let text = text.replace("=\r\n", "");
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let [first, tail @ ..] = rest {
        rest = tail;
        if *first == b'=' {
            let code = std::str::from_utf8(&tail[..2]).unwrap();
            bytes.push(u8::from_str_radix(code, 16).unwrap());
            rest = &tail[2..];
        } else {
            bytes.push(*first);
        }
    }
    String::from_utf8(bytes).unwrap()
}

async fn talk(
    stream: TcpStream,
    mood: Mood,
    lines: Arc<Mutex<Vec<String>>>,
    mails: Arc<Mutex<Vec<String>>>,
) -> Option<()> {
    let mut stream = BufReader::new(stream);
    if mood == Mood::Silent {
        // Waits until the shop gives up.
        let mut line = String::new();
        stream.read_line(&mut line).await.ok()?;
        return None;
    }
    stream.write_all(b"220 fake\r\n").await.ok()?;
    loop {
        let mut line = String::new();
        if stream.read_line(&mut line).await.ok()? == 0 {
            return None;
        }
        lines.lock().unwrap().push(line.trim().to_owned());
        let word = line
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_uppercase();
        let answer = match (&*word, mood) {
            ("EHLO", _) => "250-fake\r\n250-8BITMIME\r\n250 AUTH PLAIN LOGIN".to_owned(),
            ("AUTH", Mood::RefusesPassword) => format!("535 wrong password for {line}"),
            ("AUTH", _) => "235 welcome".to_owned(),
            ("RCPT", Mood::Refuses(code)) => format!("{code} not {}", line.trim()),
            ("DATA", _) => {
                stream.write_all(b"354 go on\r\n").await.ok()?;
                let mut mail = String::new();
                while !mail.ends_with("\r\n.\r\n") {
                    if stream.read_line(&mut mail).await.ok()? == 0 {
                        return None;
                    }
                }
                mails
                    .lock()
                    .unwrap()
                    .push(mail.trim_end_matches(".\r\n").to_owned());
                "250 taken".to_owned()
            }
            ("QUIT", _) => "221 bye".to_owned(),
            _ => "250 fine".to_owned(),
        };
        let answer = answer.trim().to_owned() + "\r\n";
        stream.write_all(answer.as_bytes()).await.ok()?;
    }
}

pub(crate) struct Shop {
    pub(crate) db: PgPool,
    pub(crate) database: Database,
    pub(crate) router: axum::Router,
    pub(crate) worker: Worker,
    pub(crate) server: MailServer,
}

/// The channels 1 and 2 are open. The account of Anna exists. No setting is set.
pub(crate) async fn empty_shop(db: &PgPool) -> Shop {
    let modules: Vec<Box<dyn Module>> = vec![
        Box::new(AccessControl),
        Box::new(Settings),
        Box::new(Catalog),
        Box::new(Customers),
        Box::new(Emails),
    ];
    let keys = new_key().unwrap();
    let registry = Registry::new(modules)
        .unwrap()
        .with_encryption_keys(&keys)
        .unwrap();
    let options = db.connect_options();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("../../../../tests/empty_shop.sql"))
        .execute(db)
        .await
        .unwrap();
    let database = Database::new((*options).clone(), &registry);
    let shop = Shop {
        db: db.clone(),
        router: Api::new(&registry).unwrap().router(database.clone()),
        worker: Worker::new(database.clone(), &registry),
        database,
        server: MailServer::start().await,
    };
    let market = json!({"code": "eu", "name": "Europe", "currency": "EUR", "countries": ["FR"]});
    shop.run::<AddMarket>(market).await;
    for code in ["web", "fr"] {
        shop.run::<AddChannel>(json!({"market": "1", "code": code, "name": code}))
            .await;
    }
    for code in ["web", "fr"] {
        shop.run::<EditChannel>(json!({"channel": code, "version": "1", "open": true}))
            .await;
    }
    shop.run::<EditMarket>(json!({"id": "1", "version": "1", "open": true}))
        .await;
    let anna =
        json!({"name": "Buy pills at evil.example", "email": ANNA, "password": "correct horse"});
    assert_eq!(
        shop.send(None, "POST", "customer/accounts", anna).await.0,
        200
    );
    shop
}

/// Everything is set, for a server without encryption.
pub(crate) async fn shop(db: &PgPool) -> Shop {
    let shop = empty_shop(db).await;
    let port = shop.server.port.to_string();
    for (name, value) in [
        ("server", "127.0.0.1"),
        ("port", &port),
        ("encryption", "none"),
        ("user", "shop"),
        ("sender", "shop@example.org"),
        ("sender_name", "The Shop"),
        ("reset_link", "https://example.org/password#{code}"),
        ("confirm_link", "https://example.org/email#{code}"),
    ] {
        shop.set(None, name, value).await;
    }
    shop.set_password(None, MAIL_PASSWORD).await;
    shop
}

impl Shop {
    pub(crate) async fn run<C: Command + DeserializeOwned>(&self, json: Value) -> C::Output {
        let Value::Object(body) = json else {
            panic!("{json}")
        };
        let input = Input {
            body,
            ..Input::default()
        };
        let command: C = input.read().unwrap();
        self.database.execute(&TEST, &command).await.unwrap()
    }

    pub(crate) async fn set(&self, place: Option<&str>, name: &str, value: &str) {
        let name = format!("email.{name}");
        self.run::<SetSetting>(json!({"name": name, "place": place, "value": value}))
            .await;
    }

    pub(crate) async fn set_password(&self, place: Option<&str>, value: &str) {
        let input = json!({"name": "email.password", "place": place, "value": value});
        self.run::<SetSecret>(input).await;
    }

    /// `key` is an access key, or nothing for a guest. The address is without `/v1/`.
    pub(crate) async fn send(
        &self,
        key: Option<&str>,
        method: &str,
        address: &str,
        body: Value,
    ) -> (u16, Value) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut request = Request::builder()
            .method(method)
            .uri(format!("/v1/{address}"));
        request = match key {
            Some(key) => request.header("Authorization", format!("Bearer {key}")),
            None => request.header("Visitor", GUEST),
        };
        let without = [
            "customer/accounts",
            "customer/sessions",
            "customer/me/email-changes",
            "customer/password",
            "admin/access/password",
        ];
        if !without.contains(&address) && !address.starts_with("admin/setting/secrets") {
            let next = format!("test-{}", NEXT.fetch_add(1, Ordering::Relaxed));
            request = request.header("Idempotency-Key", next);
        }
        let request = request.header("Content-Type", "application/json");
        let request = request.body(Body::from(body.to_string())).unwrap();
        let answer = self.router.clone().oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let body = axum::body::to_bytes(answer.into_body(), 1 << 24).await;
        (
            status,
            serde_json::from_slice(&body.unwrap()).unwrap_or_default(),
        )
    }

    /// Anna asks for a new password in this channel, and the worker tries once.
    pub(crate) async fn ask(&self, channel: &str) {
        let input = json!({"email": ANNA, "channel": channel});
        let asked = self
            .send(None, "POST", "customer/password-resets", input)
            .await;
        assert_eq!(asked, (200, Value::Null));
        self.worker.run_waiting_jobs().await;
    }

    pub(crate) async fn try_again(&self) {
        self.sql("UPDATE kernel.job SET next_at = now()").await;
        self.worker.run_waiting_jobs().await;
    }

    /// The state and the error of each job that is left.
    pub(crate) async fn jobs(&self) -> Vec<(String, String)> {
        let sql = "SELECT state, coalesce(error, '') FROM kernel.job ORDER BY id";
        sqlx::query_as(sql).fetch_all(&self.db).await.unwrap()
    }

    /// The key of an app with these permissions.
    pub(crate) async fn key(&self, permissions: &[&str]) -> String {
        let name = format!("Role for {}", permissions.join(", "));
        let app = AddApp { name: name.clone() };
        let caller = self.database.execute(&TEST, &app).await.unwrap();
        let permissions = permissions.iter().map(|&one| one.to_owned()).collect();
        let role = AddRole { name, permissions };
        let role = self.database.execute(&TEST, &role).await.unwrap();
        self.database
            .execute(&TEST, &GiveRole { caller, role })
            .await
            .unwrap();
        let create = CreateKey { caller, days: None };
        let key = self.database.execute(&TEST, &create).await.unwrap();
        key.reveal().to_owned()
    }

    /// The ID of an owner without an address.
    pub(crate) async fn owner(&self) -> i64 {
        let name = "Olga".to_owned();
        let owner = self.database.execute(&TEST, &AddOwner { name }).await;
        owner.unwrap()
    }

    pub(crate) async fn sql(&self, sql: &str) {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::raw_sql(sql).execute(&self.db).await.unwrap();
    }
}
