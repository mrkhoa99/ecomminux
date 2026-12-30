//! A shop with accounts and carts, and a mailbox instead of a mail server.

#![allow(dead_code, reason = "not every test file needs everything")]
#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use access::AccessControl;
use audit::Audit;
use axum::body::Body;
use axum::http::Request;
use cart::Carts;
use catalog::Catalog;
use catalog::api::{
    AddChannel, AddMarket, CreateProduct, EditChannel, EditMarket, SetProductState,
};
use customer::Customers;
use customer::api::{ConfirmMessage, MESSENGER, Messenger, ResetMessage, Sending, WarnMessage};
use ecomminux_http::{Api, Limits};
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::api::Input;
use ecomminux_kernel::command::{Command, CommandError, Database, Temporary};
use ecomminux_kernel::service::Replacement;
use ecomminux_kernel::{Module, Registry, Status, set_up};
use ecomminux_worker::Worker;
use inventory::Inventory;
use pricing::Pricing;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use tower::ServiceExt;

pub(crate) static TEST: Caller = Caller::system("test");

/// The text of a guest, as from `POST /v1/kernel/visitors`.
pub(crate) const GUEST: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(crate) const PASSWORD: &str = "correct horse";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mail {
    pub(crate) email: String,
    pub(crate) name: String,
    pub(crate) channel: i64,
    pub(crate) code: String,
}

/// Keeps every message, also when it says that it has failed.
#[derive(Default)]
pub(crate) struct Mailbox {
    pub(crate) messages: Mutex<Vec<Mail>>,
    /// Links to new addresses with their code, and warnings without one.
    pub(crate) changes: Mutex<Vec<(String, Option<String>)>>,
    pub(crate) fails: AtomicBool,
}

impl Messenger for Mailbox {
    fn reset_password<'a>(&'a self, _: &'a Database, message: &'a ResetMessage) -> Sending<'a> {
        let mail = Mail {
            email: message.email.clone(),
            name: message.name.clone(),
            channel: message.channel,
            code: message.code.clone(),
        };
        self.messages.lock().unwrap().push(mail);
        self.answer()
    }
    fn confirm_email<'a>(&'a self, _: &'a Database, message: &'a ConfirmMessage) -> Sending<'a> {
        let mail = (message.email.clone(), Some(message.code.clone()));
        self.changes.lock().unwrap().push(mail);
        self.answer()
    }
    fn warn_old_email<'a>(&'a self, _: &'a Database, message: &'a WarnMessage) -> Sending<'a> {
        let mail = (message.email.clone(), None);
        self.changes.lock().unwrap().push(mail);
        self.answer()
    }
}

impl Mailbox {
    fn answer<'a>(&self) -> Sending<'a> {
        let answer = match self.fails.load(Ordering::Relaxed) {
            true => Err(CommandError::Temporary(Temporary::Outside)),
            false => Ok(()),
        };
        Box::pin(async move { answer })
    }
}

struct Mails(Arc<Mailbox>);

impl Module for Mails {
    fn name(&self) -> &'static str {
        "mails"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["customer"]
    }
    fn replacements(&self) -> Vec<Replacement> {
        vec![MESSENGER.replace(Arc::<Mailbox>::clone(&self.0))]
    }
}

pub(crate) struct Shop {
    pub(crate) db: PgPool,
    pub(crate) database: Database,
    pub(crate) router: axum::Router,
    /// Knows who sends a request. It needs an address of the sender.
    pub(crate) limited: axum::Router,
    pub(crate) worker: Worker,
    pub(crate) mailbox: Arc<Mailbox>,
}

/// The channel 1 is open, and offers the variant 1.
pub(crate) async fn shop(db: &PgPool) -> Shop {
    shop_with(db, true).await
}

pub(crate) async fn shop_with(db: &PgPool, sends: bool) -> Shop {
    let mailbox = Arc::<Mailbox>::default();
    let mut modules: Vec<Box<dyn Module>> = vec![
        Box::new(AccessControl),
        Box::new(Audit),
        Box::new(Catalog),
        Box::new(Inventory),
        Box::new(Pricing),
        Box::new(Carts),
        Box::new(Customers),
    ];
    if sends {
        modules.push(Box::new(Mails(Arc::clone(&mailbox))));
    }
    let registry = Registry::new(modules).unwrap();
    let options = db.connect_options();
    let status = Status::new(&registry);
    set_up(&registry, &options, &status).await.unwrap();
    sqlx::raw_sql(include_str!("../../../../tests/empty_shop.sql"))
        .execute(db)
        .await
        .unwrap();
    let database = Database::new((*options).clone(), &registry);
    let shop = Shop {
        db: db.clone(),
        router: Api::new(&registry).unwrap().router(database.clone()),
        limited: Api::new(&registry)
            .unwrap()
            .with_limits(Limits::new(0, 0, Vec::new()))
            .router(database.clone()),
        worker: Worker::new(database.clone(), &registry),
        database,
        mailbox,
    };
    let market = json!({"code": "eu", "name": "Europe", "currency": "EUR", "countries": ["FR"]});
    shop.run::<AddMarket>(market).await;
    let channel = json!({"market": "1", "code": "web", "name": "Web"});
    shop.run::<AddChannel>(channel).await;
    let open = json!({"id": "1", "version": "1", "open": true});
    shop.run::<EditMarket>(open).await;
    let open = json!({"channel": "web", "version": "1", "open": true});
    shop.run::<EditChannel>(open).await;
    let product = json!({"name": "Shirt", "options": [], "variants": [{"sku": "S", "values": {}}]});
    shop.run::<CreateProduct>(product).await;
    let active = json!({"id": "1", "version": "1", "state": "active"});
    shop.run::<SetProductState>(active).await;
    shop
}

impl Shop {
    /// Runs a command with the same JSON as over HTTP.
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

    /// `who` is the text of a session, or nothing for a guest. The address is without `/v1/`.
    pub(crate) async fn send(
        &self,
        who: Option<&str>,
        method: &str,
        address: &str,
        body: Value,
    ) -> (u16, Value) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut request = Request::builder().method(method);
        request = request.uri(format!("/v1/{address}"));
        request = match who {
            Some(session) => request.header("Authorization", format!("Bearer {session}")),
            None => request.header("Visitor", GUEST),
        };
        if method != "GET" {
            request = request.header("Content-Type", "application/json");
            // Their answers have a secret.
            let without = ["accounts", "sessions", "password"].map(|one| format!("customer/{one}"));
            let own = [
                "DELETE customer/me",
                "PUT customer/me/password",
                "POST customer/me/email-changes",
            ];
            let has_password = own.contains(&&*format!("{method} {address}"));
            if !has_password && !without.iter().any(|one| one == address) {
                let next = format!("test-{}", NEXT.fetch_add(1, Ordering::Relaxed));
                request = request.header("Idempotency-Key", next);
            }
        }
        let body = match method {
            "GET" => Body::empty(),
            _ => Body::from(body.to_string()),
        };
        let request = request.body(body).unwrap();
        let answer = self.router.clone().oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let body = axum::body::to_bytes(answer.into_body(), 1 << 24).await;
        let body = serde_json::from_slice(&body.unwrap());
        (status, body.unwrap_or_default())
    }

    pub(crate) async fn register(&self, email: &str) -> (u16, Value) {
        let new = json!({"name": "Anna", "email": email, "password": PASSWORD});
        self.send(None, "POST", "customer/accounts", new).await
    }

    pub(crate) async fn sign_in(&self, email: &str, password: &str) -> (u16, Value) {
        let input = json!({"email": email, "password": password});
        self.send(None, "POST", "customer/sessions", input).await
    }

    /// The status of `GET /me` says whether a session works.
    pub(crate) async fn me(&self, session: &str) -> (u16, Value) {
        self.send(Some(session), "GET", "customer/me", Value::Null)
            .await
    }

    pub(crate) async fn ask_reset(&self, email: &str) -> (u16, Value) {
        let input = json!({"email": email, "channel": "web"});
        self.send(None, "POST", "customer/password-resets", input)
            .await
    }

    /// Asks, lets the worker send the message, and gives the code.
    pub(crate) async fn code(&self, email: &str) -> String {
        assert_eq!(self.ask_reset(email).await, (200, Value::Null));
        self.worker.run_waiting_jobs().await;
        let messages = self.mailbox.messages.lock().unwrap();
        messages.last().unwrap().code.clone()
    }

    pub(crate) async fn choose(&self, code: &str, password: &str) -> (u16, Value) {
        let input = json!({"code": code, "password": password});
        self.send(None, "PUT", "customer/password", input).await
    }

    pub(crate) fn mails(&self) -> usize {
        self.mailbox.messages.lock().unwrap().len()
    }

    pub(crate) async fn sql(&self, sql: &str) {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::raw_sql(sql).execute(&self.db).await.unwrap();
    }

    pub(crate) async fn number(&self, sql: &str) -> i64 {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::query_scalar(sql).fetch_one(&self.db).await.unwrap()
    }

    pub(crate) async fn texts(&self, sql: &str) -> Vec<String> {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::query_scalar(sql).fetch_all(&self.db).await.unwrap()
    }
}

/// The secret text in the answer to somebody who is signed in now.
pub(crate) fn session((status, answer): (u16, Value)) -> String {
    assert_eq!(status, 200, "{answer}");
    answer["session"].as_str().unwrap().to_owned()
}

/// The status, and the field and code of the only mistake.
pub(crate) fn mistake((status, answer): &(u16, Value)) -> String {
    let problems = answer["problems"].as_array();
    let problems = problems.unwrap_or_else(|| panic!("{status} {answer}"));
    assert_eq!((*status, problems.len()), (422, 1), "{answer}");
    let text = |name: &str| problems[0][name].as_str().unwrap().to_owned();
    format!("{} {}", text("field"), text("code"))
}
