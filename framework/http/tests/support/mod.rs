//! Two sample modules behind a real address, and a small client. Shared by several test files.

#![allow(dead_code, reason = "not every test file needs everything")]
#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use ecomminux_http::{Api, Limits};
use ecomminux_kernel::access::{
    Access, AddAgent, AddApp, AddRole, AddStaff, Caller, CreateKey, GiveRole, Permission,
};
use ecomminux_kernel::api::{
    Endpoint, Load, LoadResult, Loaded, Method, Page, PageRequest, Read, Received, SharedRead,
};
use ecomminux_kernel::cache::Cache;
use ecomminux_kernel::command::{Command, CommandError, Database, Problems, Tx};
use ecomminux_kernel::record::{Ended, Recorder, Recording};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use sqlx::postgres::{PgConnectOptions, PgPool};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Role names must be different.
static ROLES: AtomicU32 = AtomicU32::new(0);

pub(crate) static TEST: Caller = Caller::system("test");

pub(crate) const VIEW: Permission = Permission::new("shop.view", "See items");
pub(crate) const EDIT: Permission = Permission::new("shop.edit", "Edit items");
pub(crate) const JOIN: Permission = Permission::new("club.join", "Add members");

struct Shop;
struct Club;

impl Module for Shop {
    fn name(&self) -> &'static str {
        "shop"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[VIEW, EDIT]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        let view = Access::Needs(&VIEW);
        let reason = "the answer is a secret";
        vec![
            Endpoint::command::<AddItem>(Method::Post, "/items"),
            Endpoint::command::<RenameItem>(Method::Patch, "/items/{id}"),
            Endpoint::file::<LoadItem>(Method::Post, "/shelves/{shelf}/items"),
            Endpoint::list("/items", view, list_items),
            Endpoint::read("/items/{id}", view, one_item),
            Endpoint::read("/public/{id}", Access::Public, one_item),
            Endpoint::command::<PutInBasket>(Method::Post, "/baskets"),
            Endpoint::command_without_retry_key::<MakeSecret>(Method::Post, "/secrets", reason)
                .counts_as(5),
            Endpoint::message("/messages/{from}", take_message),
            Endpoint::command::<Break>(Method::Put, "/broken"),
            Endpoint::read("/broken/{how}", Access::Public, broken_read),
            Endpoint::shared_read("/shared/{id}", shared_item),
            Endpoint::shared_list("/shared", shared_items),
            Endpoint::shared_read("/forgotten", async |_: SharedRead<Nothing>| Ok(1)),
        ]
    }
}

/// Writes a line in the log for each failure.
struct Failures;

impl Recorder for Failures {
    fn saved<'a>(&'a self, _: &'a mut PgConnection, _: Ended<'a>) -> Recording<'a, Option<i64>> {
        Box::pin(async { Ok(None) })
    }
    fn failed<'a>(&'a self, _: &'a PgPool, ended: Ended<'a>, _: Option<i64>) -> Recording<'a, ()> {
        tracing::info!("the recorder heard of {}", ended.command);
        Box::pin(async { Ok(()) })
    }
}

impl Module for Club {
    fn name(&self) -> &'static str {
        "club"
    }
    fn recorder(&self) -> Option<Arc<dyn Recorder>> {
        Some(Arc::new(Failures))
    }
    fn permissions(&self) -> &'static [Permission] {
        &[JOIN]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        vec![
            Endpoint::command::<AddMember>(Method::Post, "/members"),
            Endpoint::shared_read("/shared/{id}", async |read: SharedRead<Shared>| {
                read.depends_on("club");
                Ok(read.input.id)
            }),
        ]
    }
}

#[derive(Deserialize)]
struct From {
    from: String,
}

/// Saves what it gets.
async fn take_message(received: Received<From>) -> Result<(), CommandError> {
    let message = &received.message;
    assert_ne!(message.body(), b"panic", "on purpose");
    if message.body() == b"wrong" {
        let mut problems = Problems::default();
        problems.add("", "wrong", "This is wrong");
        return Err(CommandError::Invalid(problems));
    }
    let signature = message.header("Bank-Signature").unwrap_or_default();
    let name = format!("{}|{signature}|{:?}", received.input.from, message.body());
    let add = AddItem {
        name,
        quantity: None,
        wait_ms: None,
    };
    received.database.execute(&TEST, &add).await.map(drop)
}

#[derive(Deserialize)]
struct Nothing {}

#[derive(Deserialize)]
struct Shared {
    id: i64,
    how: Option<How>,
}

async fn shared_item(read: SharedRead<Shared>) -> Result<String, CommandError> {
    read.depends_on("shop.item");
    if let Some(how) = read.input.how {
        fail(how)?;
    }
    let sql = "SELECT name FROM shop.item WHERE id = $1";
    let name = sqlx::query_scalar(sql).bind(read.input.id);
    let name = name.fetch_optional(read.database.read()).await?;
    name.ok_or(CommandError::NotFound("item"))
}

async fn shared_items(
    read: SharedRead<Nothing>,
    page: PageRequest,
) -> Result<Page<String>, CommandError> {
    read.depends_on("shop.item");
    let sql = "SELECT name FROM shop.item WHERE name > $1 ORDER BY name LIMIT $2";
    let names = sqlx::query_scalar(sql)
        .bind(page.after::<String>()?.unwrap_or_default())
        .bind(page.one_more());
    let names = names.fetch_all(read.database.read()).await?;
    Ok(Page::new(names, &page, String::clone))
}

#[derive(Serialize, Deserialize)]
pub(crate) struct AddItem {
    pub(crate) name: String,
    pub(crate) quantity: Option<u32>,
    /// Makes the command slow.
    pub(crate) wait_ms: Option<u32>,
}

impl Command for AddItem {
    const NAME: &'static str = "shop.add_item";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = i64;
    fn validate(&self, problems: &mut Problems) {
        problems.check(!self.name.is_empty(), "name", "required", "Enter a name");
    }
    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let sql = "INSERT INTO shop.item (name) VALUES ($1) RETURNING id";
        let id = sqlx::query_scalar(sql)
            .bind(&self.name)
            .fetch_one(tx.db())
            .await?;
        let wait = self.wait_ms.unwrap_or(0);
        tokio::time::sleep(Duration::from_millis(wait.into())).await;
        tx.record("shop.item", id, "created");
        Ok(id)
    }
}

/// Adds an item for each line of a file. One whose key begins with `known` is there already.
#[derive(Deserialize)]
struct LoadItem {
    shelf: String,
    key: String,
    note: Option<String>,
    mark: Option<String>,
    how: Option<How>,
    wait_ms: Option<u32>,
}

impl Command for LoadItem {
    const NAME: &'static str = "shop.load_item";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = Loaded;
    async fn run(&self, tx: &mut Tx) -> Result<Loaded, CommandError> {
        if let Some(how) = self.how {
            fail(how)?;
        }
        let sql = "INSERT INTO shop.item (name, began) VALUES ($1, clock_timestamp()) RETURNING id";
        let id = sqlx::query_scalar(sql)
            .bind(&self.key)
            .fetch_one(tx.db())
            .await?;
        let wait = self.wait_ms.unwrap_or(0);
        tokio::time::sleep(Duration::from_millis(wait.into())).await;
        sqlx::query("UPDATE shop.item SET ended = clock_timestamp() WHERE id = $1")
            .bind(id)
            .execute(tx.db())
            .await?;
        tx.record("shop.item", id, "created");
        let result = LoadResult::Added;
        Ok(Loaded { result, id })
    }
}

impl Load for LoadItem {
    fn check_address(address: &BTreeMap<String, String>, problems: &mut Problems) {
        problems.check(address["shelf"] == "a", "shelf", "unknown", "No such shelf");
    }
    fn key(&self) -> &str {
        &self.key
    }
    fn marks(&self) -> Vec<String> {
        assert!(self.shelf == "a" && self.note.is_none());
        self.mark.iter().cloned().collect()
    }
    async fn unchanged(_: &Database, lines: &[Self]) -> Result<Vec<Option<i64>>, CommandError> {
        let known = |line: &Self| line.key.starts_with("known").then_some(77);
        Ok(lines.iter().map(known).collect())
    }
}

#[derive(Serialize, Deserialize)]
struct RenameItem {
    id: i64,
    name: String,
}

impl Command for RenameItem {
    const NAME: &'static str = "shop.rename_item";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let done = sqlx::query("UPDATE shop.item SET name = $2 WHERE id = $1")
            .bind(self.id)
            .bind(&self.name)
            .execute(tx.db())
            .await?;
        if done.rows_affected() == 0 {
            return Err(CommandError::NotFound("item"));
        }
        tx.record("shop.item", self.id, "renamed");
        Ok(())
    }
}

/// A public change.
#[derive(Serialize, Deserialize)]
struct PutInBasket {
    item: String,
}

impl Command for PutInBasket {
    const NAME: &'static str = "shop.put_in_basket";
    const ACCESS: Access = Access::Public;
    type Output = i64;
    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let sql = "INSERT INTO shop.item (name) VALUES ($1) RETURNING id";
        let id = sqlx::query_scalar(sql)
            .bind(&self.item)
            .fetch_one(tx.db())
            .await?;
        tx.record("shop.basket", id, "created");
        Ok(id)
    }
}

/// Its answer must not be saved.
#[derive(Deserialize)]
struct MakeSecret;

impl Command for MakeSecret {
    const NAME: &'static str = "shop.make_secret";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = &'static str;
    async fn run(&self, tx: &mut Tx) -> Result<&'static str, CommandError> {
        tx.record("shop.secret", 1, "created");
        Ok("only-shown-once")
    }
}

#[derive(Serialize, Deserialize)]
struct Break {
    how: How,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum How {
    Panic,
    Database,
    Internal,
    Conflict,
    NotFound,
}

impl Command for Break {
    const NAME: &'static str = "shop.break";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        fail(self.how)?;
        sqlx::query("SELECT secret_column FROM secret_table")
            .execute(tx.db())
            .await?;
        Ok(())
    }
}

fn fail(how: How) -> Result<(), CommandError> {
    match how {
        How::Panic => panic!("secret_panic"),
        How::Internal => Err(CommandError::internal("secret_cause")),
        How::Conflict => Err(CommandError::Conflict("somebody was faster")),
        How::NotFound => Err(CommandError::NotFound("item")),
        How::Database => Ok(()),
    }
}

async fn broken_read(read: Read<Break>) -> Result<(), CommandError> {
    fail(read.input.how)?;
    sqlx::query("SELECT secret_column FROM secret_table")
        .execute(read.database.read())
        .await?;
    Ok(())
}

#[derive(Serialize, sqlx::FromRow)]
struct Item {
    id: i64,
    name: String,
}

#[derive(Deserialize)]
struct OneItem {
    id: i64,
}

async fn one_item(read: Read<OneItem>) -> Result<Item, CommandError> {
    sqlx::query_as("SELECT id, name FROM shop.item WHERE id = $1")
        .bind(read.input.id)
        .fetch_optional(read.database.read())
        .await?
        .ok_or(CommandError::NotFound("item"))
}

#[derive(Deserialize)]
struct ListItems {
    name: Option<String>,
}

async fn list_items(read: Read<ListItems>, page: PageRequest) -> Result<Page<Item>, CommandError> {
    let items: Vec<Item> = sqlx::query_as(
        "SELECT id, name FROM shop.item
         WHERE id > coalesce($1::bigint, 0) AND ($2::text IS NULL OR name = $2)
         ORDER BY id LIMIT $3",
    )
    .bind(page.after::<i64>()?)
    .bind(read.input.name)
    .bind(page.one_more())
    .fetch_all(read.database.read())
    .await?;
    Ok(Page::new(items, &page, |item| item.id))
}

#[derive(Serialize, Deserialize)]
struct AddMember {
    name: String,
}

impl Command for AddMember {
    const NAME: &'static str = "club.add_member";
    const ACCESS: Access = Access::Needs(&JOIN);
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.record("club.member", 1, "created");
        Ok(())
    }
}

/// The sample modules, served on a real address.
pub(crate) struct Server {
    pub(crate) port: u16,
    pub(crate) database: Database,
    pub(crate) options: PgConnectOptions,
}

pub(crate) fn registry() -> Registry {
    Registry::new(vec![Box::new(Shop), Box::new(Club)]).unwrap()
}

pub(crate) async fn start(db: &PgPool) -> Server {
    start_with(db, None).await
}

pub(crate) async fn start_with(db: &PgPool, limits: Option<Limits>) -> Server {
    let options = (*db.connect_options()).clone();
    let registry = registry();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE SCHEMA IF NOT EXISTS shop; CREATE SCHEMA IF NOT EXISTS club;
         CREATE TABLE shop.item (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text NOT NULL,
             began timestamptz, ended timestamptz)",
    )
    .execute(db)
    .await
    .unwrap();
    let cache = Cache::new(1_000_000);
    let database = Database::new(options.clone(), &registry).with_cache(cache.clone());
    let port = serve_database(database.clone(), limits).await;
    let mut end = db.close_event();
    // It ends with the test, so that the database can be removed.
    tokio::spawn(async move { end.do_until(cache.follow(&database)).await });
    Server {
        port,
        database: Database::new(options.clone(), &registry),
        options,
    }
}

/// Serves the modules with another way to the database.
pub(crate) async fn serve(options: PgConnectOptions) -> u16 {
    serve_database(Database::new(options, &registry()), None).await
}

async fn serve_database(database: Database, limits: Option<Limits>) -> u16 {
    let mut api = Api::new(&registry()).unwrap();
    if let Some(limits) = limits {
        api = api.with_limits(limits);
    }
    let router = api.router(database);
    let router = router.into_make_service_with_connect_info::<SocketAddr>();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, router).await });
    port
}

impl Server {
    /// A role with these permissions.
    pub(crate) async fn role(&self, permissions: &[&str]) -> i64 {
        let role = AddRole {
            name: format!("role {}", ROLES.fetch_add(1, Ordering::Relaxed)),
            permissions: permissions.iter().map(|&p| p.to_owned()).collect(),
        };
        self.database.execute(&TEST, &role).await.unwrap()
    }

    pub(crate) async fn give(&self, caller: i64, role: i64) {
        let give = GiveRole { caller, role };
        self.database.execute(&TEST, &give).await.unwrap();
    }

    pub(crate) async fn key(&self, caller: i64) -> String {
        let create = CreateKey { caller, days: None };
        let key = self.database.execute(&TEST, &create).await.unwrap();
        key.reveal().to_owned()
    }

    /// The access key of a new app with these permissions.
    pub(crate) async fn app(&self, permissions: &[&str]) -> String {
        let name = "Test".to_owned();
        let app = self.database.execute(&TEST, &AddApp { name }).await;
        let app = app.unwrap();
        if !permissions.is_empty() {
            self.give(app, self.role(permissions).await).await;
        }
        self.key(app).await
    }

    pub(crate) async fn staff(&self) -> i64 {
        let name = "Bo".to_owned();
        let staff = AddStaff { name };
        self.database.execute(&TEST, &staff).await.unwrap()
    }

    pub(crate) async fn agent(&self, works_for: i64) -> i64 {
        let agent = AddAgent {
            name: "Helper".to_owned(),
            works_for,
            days: 5,
        };
        self.database.execute(&TEST, &agent).await.unwrap()
    }

    pub(crate) async fn send(&self, request: Request) -> Answer {
        request.send(self.port).await
    }
}

/// A request for the small client.
#[derive(Clone)]
pub(crate) struct Request {
    method: &'static str,
    address: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

pub(crate) fn request(method: &'static str, address: impl Into<String>) -> Request {
    Request {
        method,
        address: address.into(),
        headers: Vec::new(),
        body: Vec::new(),
    }
}

impl Request {
    pub(crate) fn at(mut self, address: &str) -> Self {
        address.clone_into(&mut self.address);
        self
    }

    pub(crate) fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    pub(crate) fn key(self, key: &str) -> Self {
        self.header("Authorization", &format!("Bearer {key}"))
    }

    pub(crate) fn retry(self, key: &str) -> Self {
        self.header("Idempotency-Key", key)
    }

    pub(crate) fn json(mut self, body: &Value) -> Self {
        self.body = body.to_string().into_bytes();
        self.header("Content-Type", "application/json")
    }

    pub(crate) fn bytes(mut self, body: &[u8]) -> Self {
        self.body = body.to_vec();
        self
    }

    /// Opens a connection and sends the request, but does not wait.
    pub(crate) async fn begin(&self, port: u16) -> TcpStream {
        let mut text = format!("{} {} HTTP/1.1\r\nHost: x\r\n", self.method, self.address);
        text += "Connection: close\r\n";
        text += &format!("Content-Length: {}\r\n", self.body.len());
        for (name, value) in &self.headers {
            text += &format!("{name}: {value}\r\n");
        }
        text += "\r\n";
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream.write_all(text.as_bytes()).await.unwrap();
        // The server may answer and close before it has read a body that is too large.
        let _ = stream.write_all(&self.body).await;
        stream
    }

    pub(crate) async fn send(self, port: u16) -> Answer {
        let stream = self.begin(port).await;
        Answer::read(stream).await
    }
}

#[derive(Debug)]
pub(crate) struct Answer {
    pub(crate) status: u16,
    pub(crate) headers: HashMap<String, String>,
    pub(crate) text: String,
}

impl Answer {
    pub(crate) async fn read(mut stream: TcpStream) -> Self {
        let mut bytes = Vec::new();
        let reading = stream.read_to_end(&mut bytes);
        let read = tokio::time::timeout(Duration::from_secs(40), reading).await;
        let _ = read.expect("the server answers in time");
        let answer = String::from_utf8(bytes).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").expect("an answer");
        let mut lines = head.lines();
        let status = lines.next().unwrap()[9..12].parse().unwrap();
        let headers = lines.map(|line| {
            let (name, value) = line.split_once(": ").unwrap();
            (name.to_lowercase(), value.to_owned())
        });
        Self {
            status,
            headers: headers.collect(),
            text: body.to_owned(),
        }
    }

    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    pub(crate) fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap()
    }

    /// Checks everything that all errors have in common, and gives the code.
    pub(crate) fn error(&self) -> (u16, String) {
        let body = self.json();
        let fields: Vec<_> = body.as_object().unwrap().keys().cloned().collect();
        let mut expected = vec!["code", "detail", "request_id", "status", "title"];
        if body.get("problems").is_some() {
            expected.insert(2, "problems");
        }
        let mut fields: Vec<_> = fields.iter().map(String::as_str).collect();
        fields.sort_unstable();
        assert_eq!(fields, expected);
        let json = Some("application/problem+json");
        assert_eq!(self.header("content-type"), json);
        assert_eq!(body["status"], self.status);
        assert_eq!(body["request_id"], self.request_id());
        assert!(!body["title"].as_str().unwrap().is_empty());
        assert!(!body["detail"].as_str().unwrap().is_empty());
        assert!(!self.text.contains("secret"), "{}", self.text);
        let again = ["temporary", "unknown_result", "too_many_requests"];
        let again = again.iter().any(|code| body["code"] == *code);
        assert_eq!(self.header("retry-after").is_some(), again);
        (self.status, body["code"].as_str().unwrap().to_owned())
    }

    pub(crate) fn request_id(&self) -> &str {
        let id = self.header("request-id").unwrap();
        assert!(id.len() == 32 && id != "0".repeat(32), "{id}");
        id
    }

    /// The wrong fields and their codes.
    pub(crate) fn problems(&self) -> Vec<(String, String)> {
        let body = self.json();
        let problems = body["problems"].as_array().unwrap().iter();
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        let mut list: Vec<_> = problems
            .map(|p| (text(&p["field"]), text(&p["code"])))
            .collect();
        list.sort();
        list
    }
}
