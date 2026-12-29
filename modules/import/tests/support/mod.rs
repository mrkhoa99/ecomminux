//! A shop with products, a worker and a web server, for the tests.

#![allow(dead_code, reason = "each test program uses only a part")]

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use access::AccessControl;
use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use audit::Audit;
use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{Request, StatusCode, Uri};
use catalog::Catalog;
use ecomminux_files::{Files, Storage};
use ecomminux_http::Api;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::{Module, Registry, Status, set_up};
use ecomminux_worker::Worker;
use import::Imports;
use schedule::Schedules;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use tokio::net::TcpListener;
use tower::ServiceExt;

pub(crate) const TEST: Caller = Caller::system("test");
pub(crate) const PRODUCTS: &str = "catalog.load_product";
pub(crate) const ALL: &[&str] = &[
    "import.view",
    "import.edit",
    "catalog.edit",
    "schedule.edit",
];

static NEXT: AtomicU64 = AtomicU64::new(0);

pub(crate) fn next() -> u64 {
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// More modules for one test program.
pub(crate) type More = fn() -> Vec<Box<dyn Module>>;

pub(crate) fn registry() -> Registry {
    registry_with(Vec::new)
}

fn registry_with(more: More) -> Registry {
    let mut modules: Vec<Box<dyn Module>> = vec![
        Box::new(AccessControl),
        Box::new(Audit),
        Box::new(Catalog),
        Box::new(Schedules),
        Box::new(Imports),
    ];
    modules.extend(more());
    let registry = Registry::new(modules).unwrap();
    registry.with_encryption_keys(&"ab".repeat(32)).unwrap()
}

/// What the web server answers.
type Answers = Arc<Mutex<BTreeMap<String, (u16, Vec<u8>)>>>;

async fn answer(State(web): State<Answers>, uri: Uri) -> (StatusCode, Vec<u8>) {
    let found = web.lock().unwrap().get(uri.path()).cloned();
    let (status, bytes) = found.unwrap_or((404, Vec::new()));
    (StatusCode::from_u16(status).unwrap(), bytes)
}

pub(crate) struct Shop {
    pub(crate) db: PgPool,
    pub(crate) database: Database,
    pub(crate) files: Files,
    folder: PathBuf,
    router: Router,
    pub(crate) key: String,
    pub(crate) app: i64,
    web: Answers,
    port: u16,
    more: More,
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

pub(crate) async fn shop(db: &PgPool) -> Shop {
    shop_with(db, ALL).await
}

pub(crate) async fn shop_with(db: &PgPool, permissions: &[&str]) -> Shop {
    shop_and_more(db, permissions, Vec::new).await
}

pub(crate) async fn shop_and_more(db: &PgPool, permissions: &[&str], more: More) -> Shop {
    let registry = registry_with(more);
    let options = db.connect_options();
    let status = Status::new(&registry);
    set_up(&registry, &options, &status).await.unwrap();
    let database = Database::new((*options).clone(), &registry);
    let folder = std::env::temp_dir().join(format!("import-{}-{}", std::process::id(), next()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir(&folder).unwrap();
    let storage = Storage::new(folder.to_str().unwrap(), None).unwrap();
    let files = Files::new(&registry, storage).fetch_also_from(&["127.0.0.1".to_owned()]);
    let api = Api::new(&registry).unwrap().with_files(files.clone());
    let router = api.router(database.clone());
    let web = Answers::default();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = Router::new().fallback(answer).with_state(web.clone());
    tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let (app, key) = add_app(&database, permissions).await;
    Shop {
        db: db.clone(),
        database,
        files,
        folder,
        router,
        key,
        app,
        web,
        port,
        more,
    }
}

/// The ID and the key of a new app.
pub(crate) async fn add_app(database: &Database, permissions: &[&str]) -> (i64, String) {
    let name = format!("App {}", next());
    let app = AddApp { name: name.clone() };
    let caller = database.execute(&TEST, &app).await.unwrap();
    let permissions = permissions.iter().map(|&one| one.to_owned()).collect();
    let role = AddRole { name, permissions };
    let role = database.execute(&TEST, &role).await.unwrap();
    let give = GiveRole { caller, role };
    database.execute(&TEST, &give).await.unwrap();
    let create = CreateKey { caller, days: None };
    let key = database.execute(&TEST, &create).await.unwrap();
    (caller, key.reveal().to_owned())
}

pub(crate) fn product(number: u32) -> Value {
    json!({"key": format!("A-{number}"), "name": format!("Product {number}"),
        "variants": [{"sku": format!("SKU-{number}")}]})
}

pub(crate) fn file(lines: &[Value]) -> Vec<u8> {
    let lines: Vec<_> = lines.iter().map(Value::to_string).collect();
    lines.join("\n").into_bytes()
}

pub(crate) fn erp() -> Value {
    json!({"source": "erp"})
}

impl Shop {
    pub(crate) fn worker(&self) -> Worker {
        // Its own connections, as in a program of its own.
        let registry = registry_with(self.more);
        let database = Database::new((*self.db.connect_options()).clone(), &registry);
        Worker::new(database, &registry).with_files(Arc::new(self.files.clone()))
    }

    /// Runs the waiting jobs, also those that they add.
    pub(crate) async fn work(&self) {
        while self.worker().run_waiting_jobs().await > 0 {}
    }

    /// As if the disk was lost.
    pub(crate) fn remove_files(&self) {
        std::fs::remove_dir_all(&self.folder).unwrap();
        std::fs::create_dir(&self.folder).unwrap();
    }

    /// The pause after a failure is over.
    pub(crate) async fn no_pause(&self) {
        let sql = "UPDATE kernel.job SET next_at = now() WHERE state = 'waiting'";
        self.sql(sql).await;
    }

    pub(crate) fn put(&self, path: &str, status: u16, bytes: Vec<u8>) -> String {
        let mut web = self.web.lock().unwrap();
        web.insert(path.to_owned(), (status, bytes));
        format!("http://127.0.0.1:{}{path}", self.port)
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

    /// Sends a file, and gives its ID.
    pub(crate) async fn upload(&self, bytes: Vec<u8>) -> Value {
        self.upload_body(Body::from(bytes)).await
    }

    pub(crate) async fn upload_body(&self, body: Body) -> Value {
        let request = Request::builder()
            .method("POST")
            .uri("/v1/admin/import/files/file")
            .header("Authorization", format!("Bearer {}", self.key))
            .header("File-Name", "products.jsonl")
            .body(body);
        let (status, answer) = self.answer(request.unwrap()).await;
        assert_eq!(status, 200, "{answer}");
        answer["id"].clone()
    }

    /// Uploads a file of products, starts an import, and gives its ID.
    pub(crate) async fn start(&self, bytes: Vec<u8>) -> String {
        let file = self.upload(bytes).await;
        let body = json!({"load": PRODUCTS, "fields": erp(), "file": file});
        self.start_with(body).await
    }

    pub(crate) async fn start_with(&self, body: Value) -> String {
        let (status, answer) = self.send("POST", "/imports", body).await;
        assert_eq!(status, 200, "{answer}");
        answer["id"].as_str().unwrap().to_owned()
    }

    pub(crate) async fn import(&self, id: &str) -> Value {
        let (status, answer) = self.get(&format!("/imports/{id}")).await;
        assert_eq!(status, 200, "{answer}");
        answer
    }

    /// The state, and how many lines were added, changed, unchanged and refused.
    pub(crate) async fn result(&self, id: &str) -> (String, [i64; 4]) {
        let import = self.import(id).await;
        let totals = ["added", "changed", "unchanged", "refused"];
        let totals = totals.map(|name| import[name].as_i64().unwrap());
        (import["state"].as_str().unwrap().to_owned(), totals)
    }

    pub(crate) async fn refused(&self, id: &str) -> Vec<Value> {
        let (status, page) = self.get(&format!("/imports/{id}/refused?limit=100")).await;
        assert_eq!(status, 200, "{page}");
        page["items"].as_array().unwrap().clone()
    }

    pub(crate) async fn get(&self, address: &str) -> (u16, Value) {
        self.send("GET", address, Value::Null).await
    }

    pub(crate) async fn send(&self, method: &str, address: &str, body: Value) -> (u16, Value) {
        self.send_as(
            &self.key,
            method,
            &format!("/v1/admin/import{address}"),
            body,
        )
        .await
    }

    pub(crate) async fn send_as(
        &self,
        key: &str,
        method: &str,
        address: &str,
        body: Value,
    ) -> (u16, Value) {
        let mut request = Request::builder().method(method).uri(address);
        request = request.header("Authorization", format!("Bearer {key}"));
        let mut sent = Body::empty();
        if method != "GET" {
            request = request.header("Idempotency-Key", format!("test-{}", next()));
            request = request.header("Content-Type", "application/json");
            sent = Body::from(body.to_string());
        }
        self.answer(request.body(sent).unwrap()).await
    }

    /// The answers of the load that needs a connection, for the same file.
    pub(crate) async fn load_directly(&self, bytes: Vec<u8>) -> Vec<Value> {
        let request = Request::builder()
            .method("POST")
            .uri("/v1/admin/catalog/sources/erp/products")
            .header("Authorization", format!("Bearer {}", self.key))
            .header("Content-Type", "application/jsonl")
            .body(Body::from(bytes));
        let answer = self.router.clone().oneshot(request.unwrap()).await;
        let body = axum::body::to_bytes(answer.unwrap().into_body(), 1 << 26);
        let body = body.await.unwrap();
        let lines = body.split(|byte| *byte == b'\n');
        let lines = lines.filter(|line| !line.is_empty());
        lines
            .map(|line| serde_json::from_slice(line).unwrap())
            .collect()
    }

    async fn answer(&self, request: Request<Body>) -> (u16, Value) {
        let answer: Result<_, Infallible> = self.router.clone().oneshot(request).await;
        let answer = answer.unwrap();
        let status = answer.status().as_u16();
        let body = axum::body::to_bytes(answer.into_body(), 1 << 24);
        let body = body.await.unwrap();
        (status, serde_json::from_slice(&body).unwrap_or_default())
    }
}
