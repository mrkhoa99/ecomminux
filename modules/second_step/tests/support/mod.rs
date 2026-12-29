//! A shop with staff who have a password and an app on the phone.

#![allow(dead_code, reason = "not every test file needs everything")]
#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use access::AccessControl;
use access::api::{AddOwner, AddRole, AddStaff, GiveRole};
use audit::Audit;
use axum::body::Body;
use axum::http::Request;
use ecomminux_http::Api;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::encryption::new_key;
use ecomminux_kernel::password::Passwords;
use ecomminux_kernel::{Module, Registry, Status, set_up};
use ring::hmac::{HMAC_SHA1_FOR_LEGACY_USE_ONLY, Key, sign};
use second_step::SecondStep;
use serde_json::{Value, json};
use setting::Settings;
use setting::api::SetSetting;
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use tower::ServiceExt;

static TEST: Caller = Caller::system("test");
static PASSWORDS: LazyLock<Passwords> = LazyLock::new(Passwords::default);
const GUEST: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(crate) const PASSWORD: &str = "correct horse battery";
/// Staff member 1.
pub(crate) const OLGA: &str = "olga@example.com";
pub(crate) const ANNA: &str = "anna@example.com";

pub(crate) struct Shop {
    pub(crate) db: PgPool,
    pub(crate) database: Database,
    router: axum::Router,
}

pub(crate) async fn shop(db: &PgPool) -> Shop {
    shop_with(db, Vec::new()).await
}

/// `more` are other modules.
pub(crate) async fn shop_with(db: &PgPool, more: Vec<Box<dyn Module>>) -> Shop {
    let shop = start(db, &new_key().unwrap(), more).await;
    let name = "Olga".to_owned();
    let olga = shop.database.execute(&TEST, &AddOwner { name }).await;
    shop.give_password(olga.unwrap(), OLGA).await;
    shop
}

/// Nobody is added, so it also works for a shop that exists already.
pub(crate) async fn shop_with_keys(db: &PgPool, keys: &str) -> Shop {
    start(db, keys, Vec::new()).await
}

async fn start(db: &PgPool, keys: &str, more: Vec<Box<dyn Module>>) -> Shop {
    let mut modules: Vec<Box<dyn Module>> = vec![
        Box::new(AccessControl),
        Box::new(Audit),
        Box::new(Settings),
        Box::new(SecondStep),
    ];
    modules.extend(more);
    let registry = Registry::new(modules)
        .unwrap()
        .with_encryption_keys(keys)
        .unwrap();
    let options = db.connect_options();
    let status = Status::new(&registry);
    set_up(&registry, &options, &status).await.unwrap();
    let database = Database::new((*options).clone(), &registry);
    Shop {
        db: db.clone(),
        router: Api::new(&registry).unwrap().router(database.clone()),
        database,
    }
}

/// What the answer to a setup gives.
#[derive(Clone)]
pub(crate) struct App {
    pub(crate) secret: String,
    pub(crate) spares: Vec<String>,
}

impl App {
    pub(crate) fn of((status, answer): (u16, Value)) -> Self {
        assert_eq!(status, 200, "{answer}");
        let spares = answer["spare_codes"].as_array().unwrap().iter();
        Self {
            secret: answer["secret"].as_str().unwrap().to_owned(),
            spares: spares.map(|one| one.as_str().unwrap().to_owned()).collect(),
        }
    }

    /// What the app shows, or showed some times 30 seconds ago.
    pub(crate) fn code(&self, later: i64) -> String {
        let letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
        let bits: String = self
            .secret
            .chars()
            .map(|letter| format!("{:05b}", letters.find(letter).unwrap()))
            .collect();
        let secret: Vec<_> = (0..bits.len() / 8)
            .map(|at| u8::from_str_radix(&bits[at * 8..at * 8 + 8], 2).unwrap())
            .collect();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let step = i64::try_from(now.as_secs() / 30).unwrap() + later;
        let key = Key::new(HMAC_SHA1_FOR_LEGACY_USE_ONLY, &secret);
        let hash = sign(&key, &step.to_be_bytes());
        let hash = hash.as_ref();
        let start = usize::from(hash[19] & 15);
        let number = u32::from_be_bytes(hash[start..start + 4].try_into().unwrap());
        format!("{:06}", (number & 0x7fff_ffff) % 1_000_000)
    }

    /// Six digits that are not right at any time near now.
    pub(crate) fn wrong(&self) -> String {
        let near: Vec<_> = (-3..=3).map(|later| self.code(later)).collect();
        let mut all = (0..10).map(|number| format!("{number:06}"));
        all.find(|code| !near.contains(code)).unwrap()
    }
}

impl Shop {
    async fn give_password(&self, staff: i64, email: &str) {
        let password = PASSWORDS.protect(PASSWORD.to_owned()).await.unwrap();
        let sql = "INSERT INTO access.login (caller_id, email, password) VALUES ($1, $2, $3)";
        let save = sqlx::query(sql).bind(staff).bind(email).bind(password);
        save.execute(&self.db).await.unwrap();
    }

    /// With one role that has these permissions. Gives the ID of the person and of the role.
    pub(crate) async fn colleague(&self, email: &str, permissions: &[&str]) -> (i64, i64) {
        let name = email.to_owned();
        let staff = self.database.execute(&TEST, &AddStaff { name }).await;
        let caller = staff.unwrap();
        let add = AddRole {
            name: format!("Role of {email}"),
            permissions: permissions.iter().map(|&name| name.to_owned()).collect(),
        };
        let role = self.database.execute(&TEST, &add).await.unwrap();
        let give = GiveRole { caller, role };
        self.database.execute(&TEST, &give).await.unwrap();
        self.give_password(caller, email).await;
        (caller, role)
    }

    /// The address is without `/v1/admin/`.
    pub(crate) async fn send(
        &self,
        who: Option<&str>,
        method: &str,
        address: &str,
        body: Value,
    ) -> (u16, Value) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let request = Request::builder()
            .method(method)
            .uri(format!("/v1/admin/{address}"));
        let request = match who {
            Some(text) => request.header("Authorization", format!("Bearer {text}")),
            None => request.header("Visitor", GUEST),
        };
        let has_key = address.starts_with("second_step/staff") || address.starts_with("setting/");
        let request = match has_key {
            true => request.header(
                "Idempotency-Key",
                format!("test-{}", NEXT.fetch_add(1, Ordering::Relaxed)),
            ),
            false => request,
        };
        let body = match method {
            "GET" => Body::empty(),
            _ => Body::from(body.to_string()),
        };
        let request = request.header("Content-Type", "application/json");
        let answer = self.router.clone().oneshot(request.body(body).unwrap());
        let answer = answer.await.unwrap();
        let status = answer.status().as_u16();
        let body = axum::body::to_bytes(answer.into_body(), 1 << 20).await;
        (
            status,
            serde_json::from_slice(&body.unwrap()).unwrap_or_default(),
        )
    }

    /// The first part: the password.
    pub(crate) async fn password(&self, email: &str) -> Value {
        let body = json!({"email": email, "password": PASSWORD});
        let (status, answer) = self.send(None, "POST", "access/sessions", body).await;
        assert_eq!(status, 200, "{answer}");
        answer
    }

    /// The second part. `open` is the answer to the password.
    pub(crate) async fn answer(&self, open: &Value, code: &str) -> (u16, Value) {
        assert_eq!(open["step"], "phone_code", "{open}");
        let body = json!({"continue": open["continue"], "step": "phone_code", "answer": code});
        self.send(None, "POST", "access/sessions/steps", body).await
    }

    /// For somebody who needs no code.
    pub(crate) async fn sign_in(&self, email: &str) -> String {
        session((200, self.password(email).await))
    }

    pub(crate) async fn setup(&self, who: &str, body: Value) -> (u16, Value) {
        self.send(Some(who), "POST", "second_step/setups", body)
            .await
    }

    /// `method` is PUT or DELETE.
    pub(crate) async fn phone(&self, who: &str, method: &str, code: &str) -> (u16, Value) {
        let body = json!({"code": code});
        self.send(Some(who), method, "second_step/phone", body)
            .await
    }

    /// Sets up the first phone of somebody who is signed in.
    pub(crate) async fn add_phone(&self, who: &str) -> App {
        let app = App::of(self.setup(who, json!({})).await);
        let added = self.phone(who, "PUT", &app.code(0)).await;
        assert_eq!(added, (200, Value::Null));
        self.forget_used_codes().await;
        app
    }

    /// So that a test does not have to wait 30 seconds for the next code.
    pub(crate) async fn forget_used_codes(&self) {
        self.sql("UPDATE second_step.phone SET last_step = 0").await;
    }

    /// Changes a setting as the platform itself.
    pub(crate) async fn set(&self, name: &str, value: &str) {
        self.sql(&format!(
            "DELETE FROM setting.value WHERE name = 'second_step.{name}'"
        ))
        .await;
        let set = SetSetting {
            name: format!("second_step.{name}"),
            place: None,
            value: value.to_owned(),
            version: None,
        };
        self.database.execute(&TEST, &set).await.unwrap();
    }

    pub(crate) async fn sql(&self, sql: &str) {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::raw_sql(sql).execute(&self.db).await.unwrap();
    }

    pub(crate) async fn texts(&self, sql: &str) -> Vec<String> {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::query_scalar(sql).fetch_all(&self.db).await.unwrap()
    }
}

/// The text of a sign-in from an answer.
pub(crate) fn session((status, answer): (u16, Value)) -> String {
    assert_eq!(status, 200, "{answer}");
    let session = answer["session"].as_str();
    session.unwrap_or_else(|| panic!("{answer}")).to_owned()
}

/// The field and the code of the only problem.
pub(crate) fn problem((status, answer): &(u16, Value)) -> (&str, &str) {
    assert_eq!(*status, 422, "{answer}");
    let one = |name: &str| answer["problems"][0][name].as_str().unwrap();
    (one("field"), one("code"))
}
