//! A module with jobs that run at a fixed time, for the tests.

#![allow(dead_code, reason = "each test program uses only a part")]

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use access::AccessControl;
use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use audit::Audit;
use axum::body::Body;
use axum::http::Request;
use ecomminux_http::Api;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::{CommandError, Database, Temporary};
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::job::{Job, JobKind, Work};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use ecomminux_worker::Worker;
use schedule::Schedules;
use schedule::api::{Schedule, add_schedules};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use tower::ServiceExt;

pub(crate) const TEST: Caller = Caller::system("test");
pub(crate) const REPORT: &str = "office.report";
pub(crate) const ASK: &str = "office.ask";
pub(crate) const HOUR: Duration = Duration::from_secs(3600);

/// Once a day. It works.
#[derive(Serialize, Deserialize)]
pub(crate) struct Report {
    pub(crate) size: u32,
}

impl Job for Report {
    const NAME: &'static str = REPORT;
    async fn run(&self, _: &Work) -> Result<(), CommandError> {
        assert_eq!(self.size, 7);
        Ok(())
    }
}

/// Every minute. It works if the table `public.answers` exists.
#[derive(Serialize, Deserialize)]
pub(crate) struct Ask;

impl Job for Ask {
    const NAME: &'static str = ASK;
    const ATTEMPTS: u32 = 3;
    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let sql = "SELECT to_regclass('public.answers') IS NOT NULL";
        let answers = sqlx::query_scalar(sql).fetch_one(work.database().read());
        if answers.await? {
            Ok(())
        } else {
            Err(CommandError::Temporary(Temporary::Outside))
        }
    }
}

pub(crate) struct Office(pub(crate) Vec<Schedule>);

impl Module for Office {
    fn name(&self) -> &'static str {
        "office"
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![add_schedules(self.0.clone())]
    }
    fn jobs(&self) -> Vec<JobKind> {
        vec![JobKind::of::<Report>(), JobKind::of::<Ask>()]
    }
}

pub(crate) fn usual() -> Vec<Schedule> {
    vec![
        Schedule::daily(4, 30, &Report { size: 7 }, "Sends the report"),
        Schedule::every(Duration::from_secs(60), &Ask, "Asks the warehouse"),
    ]
}

pub(crate) fn registry(schedules: Vec<Schedule>) -> Result<Registry, String> {
    let modules: Vec<Box<dyn Module>> = vec![
        Box::new(AccessControl),
        Box::new(Audit),
        Box::new(Schedules),
        Box::new(Office(schedules)),
    ];
    Registry::new(modules).map_err(|error| error.to_string())
}

pub(crate) struct Shop {
    pub(crate) db: PgPool,
    pub(crate) registry: Registry,
    pub(crate) database: Database,
    router: axum::Router,
    key: String,
}

pub(crate) const BOTH: &[&str] = &["schedule.view", "schedule.edit"];

pub(crate) async fn shop(db: &PgPool) -> Shop {
    shop_with(db, usual(), BOTH).await
}

pub(crate) async fn shop_with(db: &PgPool, schedules: Vec<Schedule>, permissions: &[&str]) -> Shop {
    let registry = registry(schedules).unwrap();
    let options = db.connect_options();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    let database = Database::new((*options).clone(), &registry);
    let router = Api::new(&registry).unwrap().router(database.clone());
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = format!("Role {}", NEXT.fetch_add(1, Ordering::Relaxed));
    let app = AddApp { name: name.clone() };
    let caller = database.execute(&TEST, &app).await.unwrap();
    let permissions = permissions.iter().map(|&one| one.to_owned()).collect();
    let role = AddRole { name, permissions };
    let role = database.execute(&TEST, &role).await.unwrap();
    let give = GiveRole { caller, role };
    database.execute(&TEST, &give).await.unwrap();
    let create = CreateKey { caller, days: None };
    let key = database.execute(&TEST, &create).await.unwrap();
    let key = key.reveal().to_owned();
    Shop {
        db: db.clone(),
        registry,
        database,
        router,
        key,
    }
}

impl Shop {
    /// As a worker does every 10 seconds.
    pub(crate) async fn look(&self) {
        look(&self.registry, &self.database).await;
    }

    pub(crate) async fn work(&self) -> usize {
        let worker = Worker::new(self.database.clone(), &self.registry);
        worker.run_waiting_jobs().await
    }

    pub(crate) async fn sql(&self, sql: &str) {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::raw_sql(sql).execute(&self.db).await.unwrap();
    }

    /// The first value as text.
    pub(crate) async fn text(&self, sql: &str) -> String {
        let sql = AssertSqlSafe(format!("SELECT ({sql})::text"));
        let text: Option<String> = sqlx::query_scalar(sql).fetch_one(&self.db).await.unwrap();
        text.unwrap_or_else(|| "null".to_owned())
    }

    /// Its time has come, some days ago.
    pub(crate) async fn due(&self, name: &str) {
        let sql =
            "UPDATE schedule.schedule SET next_at = next_at - interval '3 days' WHERE name = ";
        self.sql(&format!("{sql}'{name}'")).await;
    }

    pub(crate) async fn runs(&self, name: &str) -> Vec<Value> {
        let (status, answer) = self.get(&format!("/runs?name={name}")).await;
        assert_eq!(status, 200, "{answer}");
        answer["items"].as_array().unwrap().clone()
    }

    pub(crate) async fn shown(&self, name: &str) -> Value {
        let (status, answer) = self.get("/schedules").await;
        assert_eq!(status, 200, "{answer}");
        let all = answer["schedules"].as_array().unwrap();
        all.iter().find(|one| one["name"] == name).unwrap().clone()
    }

    pub(crate) async fn get(&self, address: &str) -> (u16, Value) {
        self.send("GET", address, Value::Null).await
    }

    pub(crate) async fn send(&self, method: &str, address: &str, body: Value) -> (u16, Value) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let address = format!("/v1/admin/schedule{address}");
        let mut request = Request::builder().method(method).uri(address);
        request = request.header("Authorization", format!("Bearer {}", self.key));
        let mut sent = Body::empty();
        if method != "GET" {
            let next = format!("test-{}", NEXT.fetch_add(1, Ordering::Relaxed));
            request = request.header("Idempotency-Key", next);
            request = request.header("Content-Type", "application/json");
            sent = Body::from(body.to_string());
        }
        let request = request.body(sent).unwrap();
        let answer = self.router.clone().oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let body = axum::body::to_bytes(answer.into_body(), 1 << 24);
        let body = body.await.unwrap();
        (status, serde_json::from_slice(&body).unwrap_or_default())
    }
}

pub(crate) async fn look(registry: &Registry, database: &Database) {
    for round in registry.rounds() {
        round.run(database).await.unwrap();
    }
}
