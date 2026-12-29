//! A shop with staff who sign in over HTTP, and a mailbox instead of a mail server.

#![allow(dead_code, reason = "not every test file needs everything")]
#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use access::AccessControl;
use access::api::{
    AddApp, AddOwner, AddRole, CreateKey, GiveRole, MESSENGER, StaffMessage, StaffMessageKind,
    StaffMessenger,
};
use audit::Audit;
use axum::body::Body;
use axum::http::Request;
use catalog::Catalog;
use customer::Customers;
use ecomminux_http::{Api, Limits};
use ecomminux_kernel::access::{Answering, Caller};
use ecomminux_kernel::command::{CommandError, Database, Temporary};
use ecomminux_kernel::service::Replacement;
use ecomminux_kernel::{Module, Registry, Status, set_up};
use ecomminux_worker::Worker;
use pricing::Pricing;
use promotion::Promotions;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use tower::ServiceExt;

pub(crate) static TEST: Caller = Caller::system("test");
pub(crate) const GUEST: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(crate) const PASSWORD: &str = "correct horse battery";
pub(crate) const OWNER: &str = "olga@example.com";
pub(crate) const ANNA: &str = "anna@example.com";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mail {
    pub(crate) kind: StaffMessageKind,
    pub(crate) email: String,
    pub(crate) code: String,
}

/// Keeps every message, also when it says that it has failed.
#[derive(Default)]
pub(crate) struct Mailbox {
    pub(crate) messages: Mutex<Vec<Mail>>,
    pub(crate) fails: AtomicBool,
}

impl StaffMessenger for Mailbox {
    fn send<'a>(&'a self, _: &'a Database, message: &'a StaffMessage) -> Answering<'a, ()> {
        self.messages.lock().unwrap().push(Mail {
            kind: message.kind,
            email: message.email.clone(),
            code: message.code.clone(),
        });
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
        &["access"]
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

/// Olga is the owner, staff member 1, and has the password.
pub(crate) async fn shop(db: &PgPool) -> Shop {
    shop_with(db, Vec::new()).await
}

pub(crate) async fn shop_with(db: &PgPool, more: Vec<Box<dyn Module>>) -> Shop {
    let mailbox = Arc::<Mailbox>::default();
    let mut modules: Vec<Box<dyn Module>> = vec![
        Box::new(AccessControl),
        Box::new(Audit),
        Box::new(Catalog),
        Box::new(Customers),
        Box::new(Pricing),
        Box::new(Promotions),
        Box::new(Mails(Arc::clone(&mailbox))),
    ];
    modules.extend(more);
    let registry = Registry::new(modules).unwrap();
    let options = db.connect_options();
    let status = Status::new(&registry);
    set_up(&registry, &options, &status).await.unwrap();
    let database = Database::new((*options).clone(), &registry);
    let shop = Shop {
        db: db.clone(),
        router: Api::new(&registry).unwrap().router(database.clone()),
        limited: Api::new(&registry)
            .unwrap()
            .with_limits(Limits::new(6000, 0, Vec::new()))
            .router(database.clone()),
        worker: Worker::new(database.clone(), &registry),
        database,
        mailbox,
    };
    let name = "Olga".to_owned();
    let olga = shop.database.execute(&TEST, &AddOwner { name }).await;
    assert_eq!(olga.unwrap(), 1);
    // Like somebody from before the sign-in.
    shop.sql(&format!(
        "INSERT INTO access.login (caller_id, email) VALUES (1, '{OWNER}')"
    ))
    .await;
    let code = shop.reset(OWNER).await;
    // Steps of other modules can be open now, but the password is saved.
    assert_eq!(shop.choose(&code, PASSWORD).await.0, 200);
    shop
}

impl Shop {
    /// `who` is the text of a sign-in or a key, or nothing for a guest. The address is without `/v1/`.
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
            Some(text) => request.header("Authorization", format!("Bearer {text}")),
            None => request.header("Visitor", GUEST),
        };
        if method != "GET" {
            request = request.header("Content-Type", "application/json");
            // Their answers have a secret.
            let without = ["sessions", "sessions/steps", "password", "accounts"];
            let last = address
                .split_once("access/")
                .or(address.split_once("customer/"));
            if !last.is_some_and(|(_, last)| without.contains(&last)) {
                let next = format!("test-{}", NEXT.fetch_add(1, Ordering::Relaxed));
                request = request.header("Idempotency-Key", next);
            }
        }
        let body = match method {
            "GET" => Body::empty(),
            _ => Body::from(body.to_string()),
        };
        let answer = self.router.clone();
        let answer = answer.oneshot(request.body(body).unwrap()).await.unwrap();
        let status = answer.status().as_u16();
        let body = axum::body::to_bytes(answer.into_body(), 1 << 24).await;
        let body = serde_json::from_slice(&body.unwrap());
        (status, body.unwrap_or_default())
    }

    /// Below `/v1/admin/access/`.
    pub(crate) async fn ask(
        &self,
        who: &str,
        method: &str,
        address: &str,
        body: Value,
    ) -> (u16, Value) {
        let address = format!("admin/access/{address}");
        self.send(Some(who), method, &address, body).await
    }

    pub(crate) async fn sign_in(&self, email: &str, password: &str) -> (u16, Value) {
        let body = json!({"email": email, "password": password});
        self.send(None, "POST", "admin/access/sessions", body).await
    }

    pub(crate) async fn owner(&self) -> String {
        session(self.sign_in(OWNER, PASSWORD).await)
    }

    pub(crate) async fn choose(&self, code: &str, password: &str) -> (u16, Value) {
        let body = json!({"code": code, "password": password});
        self.send(None, "PUT", "admin/access/password", body).await
    }

    pub(crate) async fn ask_reset(&self, email: &str) {
        let body = json!({"email": email});
        let asked = self
            .send(None, "POST", "admin/access/password-resets", body)
            .await;
        assert_eq!(asked, (200, Value::Null));
        self.worker.run_waiting_jobs().await;
    }

    /// The code of the message for a new password.
    pub(crate) async fn reset(&self, email: &str) -> String {
        let before = self.mails().len();
        self.ask_reset(email).await;
        assert_eq!(self.mails().len(), before + 1);
        self.last_code()
    }

    pub(crate) fn mails(&self) -> Vec<Mail> {
        self.mailbox.messages.lock().unwrap().clone()
    }

    pub(crate) fn last_code(&self) -> String {
        self.mails().last().unwrap().code.clone()
    }

    pub(crate) async fn role(&self, name: &str, permissions: &[&str]) -> i64 {
        let add = AddRole {
            name: name.to_owned(),
            permissions: permissions.iter().map(|&name| name.to_owned()).collect(),
        };
        self.database.execute(&TEST, &add).await.unwrap()
    }

    /// Adds a staff member over HTTP, who chooses the password. Gives the ID and a sign-in.
    pub(crate) async fn colleague(&self, email: &str, roles: &[i64]) -> (i64, String) {
        let (id, answer) = self.invite(email, roles).await;
        (id, session((200, answer)))
    }

    /// Without a role, in a shop where a step is open then.
    pub(crate) async fn colleague_with_step(&self, email: &str) -> (i64, Value) {
        self.invite(email, &[]).await
    }

    async fn invite(&self, email: &str, roles: &[i64]) -> (i64, Value) {
        let owner = self.owner().await;
        let roles: Vec<_> = roles.iter().map(ToString::to_string).collect();
        let new = json!({"name": "Colleague", "email": email, "roles": roles});
        let (status, id) = self.ask(&owner, "POST", "staff", new).await;
        assert_eq!(status, 200, "{id}");
        self.worker.run_waiting_jobs().await;
        let (status, chosen) = self.choose(&self.last_code(), PASSWORD).await;
        assert_eq!(status, 200, "{chosen}");
        (id.as_str().unwrap().parse().unwrap(), chosen)
    }

    /// The key of an app with this role.
    pub(crate) async fn key(&self, role: i64) -> String {
        let name = "Stock".to_owned();
        let caller = self.database.execute(&TEST, &AddApp { name }).await;
        let caller = caller.unwrap();
        let give = GiveRole { caller, role };
        self.database.execute(&TEST, &give).await.unwrap();
        let create = CreateKey { caller, days: None };
        let key = self.database.execute(&TEST, &create).await.unwrap();
        key.reveal().to_owned()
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

/// The text of a sign-in from an answer.
pub(crate) fn session((status, answer): (u16, Value)) -> String {
    assert_eq!(status, 200, "{answer}");
    answer["session"].as_str().unwrap().to_owned()
}

/// The field and the code of the only problem.
pub(crate) fn problem((status, answer): &(u16, Value)) -> (String, String) {
    assert_eq!(*status, 422, "{answer}");
    let one = |name: &str| answer["problems"][0][name].as_str().unwrap().to_owned();
    (one("field"), one("code"))
}
