//! A module with settings of every kind, for the tests of settings.

#![allow(dead_code, reason = "each test program uses only a part")]

use access::AccessControl;
use std::sync::atomic::{AtomicU64, Ordering};

use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use axum::body::Body;
use axum::http::Request;
use ecomminux_http::Api;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::{Module, Registry, Status, set_up};
use serde_json::Value;
use setting::Settings;
use setting::api::{Declared, Secret, Setting, add_settings};
use sqlx::postgres::PgPool;
use tower::ServiceExt;

pub(crate) static TEST: Caller = Caller::system("test");
pub(crate) const CHANNEL: &str = "shop.channel";
pub(crate) const MARKET: &str = "shop.market";

pub(crate) const OPEN: Setting<bool> = Setting::yes_no("shop.open", "Is the shop open?", true);
pub(crate) const MOST: Setting<i64> =
    Setting::number("shop.most", "Pieces for each buyer", 5, (1, 10));
pub(crate) const SENDER: Setting<String> = Setting::text(
    "shop.sender",
    "Sends the emails",
    "",
    |text| text.contains('@'),
    "Enter an email address",
)
.also_for(&[CHANNEL, MARKET]);
pub(crate) const LOOK: Setting<String> =
    Setting::word("shop.look", "Colours", "light", &["light", "dark"]);
pub(crate) const PASSWORD: Secret =
    Secret::new("shop.password", "Of the mail server", "TEST_SHOP_PASSWORD")
        .also_for(&[CHANNEL, MARKET]);
/// Cargo sets this variable for each test, so it needs no change of the environment.
pub(crate) const GIVEN: Secret =
    Secret::new("shop.given", "From the operator", "CARGO_PKG_DESCRIPTION");
pub(crate) const LOGO: Setting<String> =
    Setting::text("shop.logo", "Of each website", "none", |_| true, "").only_for(&[CHANNEL]);
pub(crate) const GIFT: Setting<bool> =
    Setting::yes_no("shop.gift", "Only in the third channel", false).only_in(&[(CHANNEL, 3)]);
/// Only for the third channel, also if it comes from the environment.
pub(crate) const GIFT_KEY: Secret = Secret::new(
    "shop.gift_key",
    "Of the gift service",
    "CARGO_PKG_DESCRIPTION",
)
.only_in(&[(CHANNEL, 3)]);
pub(crate) const UNLISTED: Setting<bool> = Setting::yes_no("shop.unlisted", "Forgotten", true);
pub(crate) const THE_SECRET: &str = "a-very-secret-password";
pub(crate) const THE_GIVEN: &str = env!("CARGO_PKG_DESCRIPTION");

pub(crate) struct Shop(pub(crate) Vec<Declared>);

impl Module for Shop {
    fn name(&self) -> &'static str {
        "shop"
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![add_settings(self.0.clone())]
    }
}

pub(crate) fn all() -> Vec<Declared> {
    vec![
        OPEN.declared(),
        MOST.declared(),
        SENDER.declared(),
        LOOK.declared(),
        PASSWORD.declared(),
        GIVEN.declared(),
        LOGO.declared(),
        GIFT.declared(),
        GIFT_KEY.declared(),
    ]
}

pub(crate) struct Client {
    pub(crate) database: Database,
    pub(crate) router: axum::Router,
    pub(crate) key: String,
}

/// The program has no keys.
pub(crate) async fn start(db: &PgPool, permissions: &[&str]) -> Client {
    start_with(db, permissions, "").await
}

/// The environment has these keys.
pub(crate) async fn start_with_keys(db: &PgPool, keys: &str) -> Client {
    start_with(db, BOTH, keys).await
}

async fn start_with(db: &PgPool, permissions: &[&str], keys: &str) -> Client {
    let modules: Vec<Box<dyn Module>> = vec![
        Box::new(AccessControl),
        Box::new(Settings),
        Box::new(Shop(all())),
    ];
    let registry = Registry::new(modules)
        .unwrap()
        .with_encryption_keys(keys)
        .unwrap();
    let options = db.connect_options();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    let database = Database::new((*options).clone(), &registry);
    let router = Api::new(&registry).unwrap().router(database.clone());
    let app = AddApp {
        name: "Admin".to_owned(),
    };
    let caller = database.execute(&TEST, &app).await.unwrap();
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = format!("Role {}", NEXT.fetch_add(1, Ordering::Relaxed));
    let permissions = permissions.iter().map(|&one| one.to_owned()).collect();
    let role = database
        .execute(&TEST, &AddRole { name, permissions })
        .await
        .unwrap();
    database
        .execute(&TEST, &GiveRole { caller, role })
        .await
        .unwrap();
    let create = CreateKey { caller, days: None };
    let key = database
        .execute(&TEST, &create)
        .await
        .unwrap()
        .reveal()
        .to_owned();
    Client {
        database,
        router,
        key,
    }
}

pub(crate) const BOTH: &[&str] = &["setting.view", "setting.edit"];

impl Client {
    pub(crate) async fn send(&self, method: &str, name: &str, body: Value) -> (u16, Value) {
        let address = format!("/v1/admin/setting/settings{name}");
        self.send_to(method, &address, body).await
    }

    pub(crate) async fn save_secret(&self, body: Value) -> (u16, Value) {
        let address = "/v1/admin/setting/secrets/shop.password";
        self.send_to("PUT", address, body).await
    }

    pub(crate) async fn password(&self) -> Result<Option<String>, CommandError> {
        self.password_for(&[]).await
    }

    pub(crate) async fn password_for(
        &self,
        places: &[(&'static str, i64)],
    ) -> Result<Option<String>, CommandError> {
        let secret = PASSWORD.get(&self.database, places).await?;
        Ok(secret.map(|secret| secret.reveal().to_owned()))
    }

    pub(crate) async fn send_to(&self, method: &str, address: &str, body: Value) -> (u16, Value) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut request = Request::builder().method(method).uri(address);
        request = request.header("Authorization", format!("Bearer {}", self.key));
        let mut sent = Body::empty();
        if method != "GET" {
            let next = format!("test-{}", NEXT.fetch_add(1, Ordering::Relaxed));
            // Refused for secrets.
            if !address.contains("/secrets/shop.") {
                request = request.header("Idempotency-Key", next);
            }
            request = request.header("Content-Type", "application/json");
            sent = Body::from(body.to_string());
        }
        let answer = self
            .router
            .clone()
            .oneshot(request.body(sent).unwrap())
            .await
            .unwrap();
        let status = answer.status().as_u16();
        let body = axum::body::to_bytes(answer.into_body(), 1 << 24)
            .await
            .unwrap();
        (status, serde_json::from_slice(&body).unwrap_or_default())
    }

    pub(crate) async fn set(&self, name: &str, body: Value) -> String {
        let (status, answer) = self.send("PUT", &format!("/{name}"), body).await;
        assert_eq!(status, 200, "{answer}");
        answer["version"].as_str().unwrap().to_owned()
    }

    pub(crate) async fn shown(&self, name: &str) -> Value {
        let (status, answer) = self.send("GET", "", Value::Null).await;
        assert_eq!(status, 200, "{answer}");
        let all = answer["settings"].as_array().unwrap();
        all.iter().find(|one| one["name"] == name).unwrap().clone()
    }

    pub(crate) async fn sender(&self, places: &[(&'static str, i64)]) -> String {
        SENDER.get(&self.database, places).await.unwrap()
    }

    pub(crate) async fn most(&self) -> i64 {
        MOST.get(&self.database, &[]).await.unwrap()
    }
}
