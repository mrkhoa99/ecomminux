//! A sample module behind a real address, a small client, and ways to break a storage.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ecomminux_files::{Files, Problem, Storage, StorageError};
use ecomminux_http::Api;
use ecomminux_kernel::access::{
    Access, AddApp, AddRole, Caller, CreateKey, GiveRole, Permission, TakeRole,
};
use ecomminux_kernel::api::{Endpoint, Method, Read};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::file::{Accept, FileKind, FileType, MB};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use futures_util::TryStreamExt;
use object_store::aws::{AmazonS3, AmazonS3Builder};
use object_store::multipart::MultipartStore;
use object_store::{ObjectStore, ObjectStoreExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPool};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Runtime;

pub(crate) const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR and more bytes of a photo";
pub(crate) const PDF: &[u8] = b"%PDF-1.7\n a contract with a customer";

/// Different bytes everywhere, so that a part in the wrong place is noticed.
pub(crate) fn film(size: usize) -> Vec<u8> {
    let mut film = b"\0\0\0\x20ftypisom\0\0\x02\0isomiso2avc1mp41".to_vec();
    let mut number: u64 = size as u64;
    while film.len() < size {
        number = number
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        film.extend_from_slice(&(number >> 32).to_le_bytes()[..4]);
    }
    film.truncate(size);
    film
}

static TEST: Caller = Caller::system("test");
static NUMBER: AtomicU32 = AtomicU32::new(0);

const EDIT: Permission = Permission::new("shop.edit", "Edit");
const VIEW: Permission = Permission::new("shop.view", "View");
const PHOTO: FileKind = FileKind::new(
    "shop.photo",
    &EDIT,
    &[FileType::Png, FileType::Jpeg, FileType::Gif],
    MB,
);
const FILM: FileKind = FileKind::new("shop.film", &EDIT, &[FileType::Any], 12 * MB);
const PAPER: FileKind = FileKind::new("shop.paper", &EDIT, &[FileType::Pdf], MB);

struct Shop;

impl Module for Shop {
    fn name(&self) -> &'static str {
        "shop"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[EDIT, VIEW]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        vec![
            Endpoint::command::<UseFile>(Method::Post, "/uses"),
            Endpoint::command::<ReleaseFile>(Method::Post, "/releases"),
        ]
    }
    fn file_kinds(&self) -> Vec<Accept> {
        vec![
            Accept::public(PHOTO),
            Accept::public(FILM),
            Accept::private(PAPER, may_read),
        ]
    }
}

async fn may_read(read: Read<i64>) -> Result<bool, CommandError> {
    read.database.check(&read.caller, &VIEW).await?;
    let used = sqlx::query_scalar("SELECT EXISTS (SELECT FROM shop.used WHERE file = $1)")
        .bind(read.input)
        .fetch_one(read.database.read())
        .await?;
    Ok(used)
}

fn kind(name: &str) -> &'static FileKind {
    [&PHOTO, &FILM, &PAPER]
        .into_iter()
        .find(|kind| kind.name() == name)
        .unwrap()
}

#[derive(Serialize, Deserialize)]
struct UseFile {
    kind: String,
    file: i64,
    fail: bool,
}

impl Command for UseFile {
    const NAME: &'static str = "shop.use_file";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = String;
    async fn run(&self, tx: &mut Tx) -> Result<String, CommandError> {
        let file = tx.use_file(kind(&self.kind), "file", self.file).await?;
        sqlx::query("INSERT INTO shop.used (file) VALUES ($1)")
            .bind(self.file)
            .execute(tx.db())
            .await?;
        tx.record("shop.use", self.file, "created");
        if self.fail {
            return Err(CommandError::Conflict("no"));
        }
        Ok(file.address)
    }
}

#[derive(Serialize, Deserialize)]
struct ReleaseFile {
    kind: String,
    file: i64,
}

impl Command for ReleaseFile {
    const NAME: &'static str = "shop.release_file";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        sqlx::query("DELETE FROM shop.used WHERE file = $1")
            .bind(self.file)
            .execute(tx.db())
            .await?;
        tx.release_file(kind(&self.kind), self.file).await?;
        tx.record("shop.use", self.file, "removed");
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Where {
    Folder,
    S3,
}

/// A place that only one test uses.
enum Place {
    Folder(PathBuf),
    S3(AmazonS3, String),
}

impl Place {
    fn new(place: Where) -> (Self, Storage) {
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("ecomminux-files-{}-{number}", std::process::id());
        match place {
            Where::Folder => {
                let folder = std::env::temp_dir().join(name);
                let _ = std::fs::remove_dir_all(&folder);
                std::fs::create_dir(&folder).unwrap();
                let storage = Storage::new(folder.to_str().unwrap(), None).unwrap();
                (Self::Folder(folder), storage)
            }
            Where::S3 => {
                let endpoint = std::env::var("ECOMMINUX_TEST_S3").expect(
                    "these tests need an S3 server. See \"Test with S3\" in docs/guides/store-files.md",
                );
                // Different at every run, because the server keeps the files of earlier ones.
                let time = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis();
                let folder = format!("{name}-{time}");
                let address = format!("s3://test/{folder}");
                let storage = Storage::new(&address, Some(&endpoint)).unwrap();
                let client = AmazonS3Builder::from_env()
                    .with_endpoint(endpoint)
                    .with_allow_http(true)
                    .with_bucket_name("test")
                    .build()
                    .unwrap();
                (Self::S3(client, folder), storage)
            }
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        if let Self::Folder(folder) = self {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

pub(crate) struct Server {
    port: u16,
    /// The server has its own runtime, so that it can be stopped at once, like a killed program.
    runtime: Mutex<Option<Runtime>>,
    options: PgConnectOptions,
    db: PgPool,
    database: Database,
    files: Files,
    place: Place,
    pub(crate) editor: App,
}

#[derive(Clone)]
pub(crate) struct App {
    id: i64,
    role: i64,
    pub(crate) key: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Kept {
    pub(crate) rows: usize,
    pub(crate) files: usize,
}

fn registry() -> Registry {
    Registry::new(vec![Box::new(Shop)]).unwrap()
}

pub(crate) async fn start(db: &PgPool, place: Where) -> Server {
    let options = (*db.connect_options()).clone();
    let registry = registry();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    sqlx::raw_sql("CREATE SCHEMA IF NOT EXISTS shop; CREATE TABLE shop.used (file bigint)")
        .execute(db)
        .await
        .unwrap();
    let database = Database::new(options.clone(), &registry);
    let editor = add_app(&database, &["shop.edit"]).await;
    serve(options, db.clone(), place, editor).await
}

async fn serve(options: PgConnectOptions, db: PgPool, place: Where, editor: App) -> Server {
    let (place, storage) = Place::new(place);
    storage.test().await.unwrap();
    let files = Files::new(&registry(), storage);
    let runtime = Runtime::new().unwrap();
    let (server_options, server_files) = (options.clone(), files.clone());
    let port = runtime
        .spawn(async move {
            let database = Database::new(server_options, &registry());
            let api = Api::new(&registry()).unwrap().with_files(server_files);
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let router = api.router(database);
            tokio::spawn(async move { axum::serve(listener, router).await });
            port
        })
        .await
        .unwrap();
    Server {
        port,
        runtime: Mutex::new(Some(runtime)),
        database: Database::new(options.clone(), &registry()),
        options,
        db,
        files,
        place,
        editor,
    }
}

/// A busy computer can reach the time limit of a command. Then every client may try again.
async fn execute<C: Command>(database: &Database, command: &C) -> C::Output {
    for _ in 0..5 {
        match database.execute(&TEST, command).await {
            Err(CommandError::Temporary(cause)) => println!("again: {cause}"),
            result => return result.unwrap(),
        }
    }
    panic!("{} never succeeded", C::NAME);
}

async fn add_app(database: &Database, permissions: &[&str]) -> App {
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let app = AddApp {
        name: "Test".to_owned(),
    };
    let id = execute(database, &app).await;
    let role = AddRole {
        name: format!("role {number}"),
        permissions: permissions.iter().map(|&p| p.to_owned()).collect(),
    };
    let role = execute(database, &role).await;
    let give = GiveRole { caller: id, role };
    execute(database, &give).await;
    let create = CreateKey {
        caller: id,
        days: None,
    };
    let key = execute(database, &create).await;
    App {
        id,
        role,
        key: key.reveal().to_owned(),
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Server {
    /// Everything that the server does ends now, in the middle.
    pub(crate) fn stop(&self) {
        if let Some(runtime) = self.runtime.lock().unwrap().take() {
            runtime.shutdown_background();
        }
    }

    pub(crate) async fn app(&self, permissions: &[&str]) -> String {
        add_app(&self.database, permissions).await.key
    }

    pub(crate) async fn app_with_role(&self, permissions: &[&str]) -> App {
        add_app(&self.database, permissions).await
    }

    pub(crate) async fn take_role(&self, app: &App) {
        let take = TakeRole {
            caller: app.id,
            role: app.role,
        };
        self.database.execute(&TEST, &take).await.unwrap();
    }

    pub(crate) async fn send(&self, request: &Request) -> Answer {
        let connection = TcpStream::connect(("127.0.0.1", self.port)).await.unwrap();
        let (mut read, mut write) = connection.into_split();
        let bytes = request.bytes(None);
        let sending = tokio::spawn(async move {
            // The server may answer and close before it has read everything.
            let _ = write.write_all(&bytes).await;
            write
        });
        let answer = Answer::from(&mut read).await;
        sending.abort();
        answer
    }

    /// Like a real client: an answer that says "try again" is not a failure.
    async fn send_again(&self, request: &Request) -> Answer {
        for _ in 0..5 {
            let answer = self.send(request).await;
            if answer.status != 503 {
                return answer;
            }
            println!("again: {}", answer.text());
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        self.send(request).await
    }

    /// Bytes from the storage, without the rules of HTTP.
    pub(crate) async fn read_part(&self, id: i64, range: std::ops::Range<u64>) -> Vec<u8> {
        let key = self.key(id).await;
        let file = self.database.stored_file(&key).await.unwrap().unwrap();
        let bytes = self.files.read(&file, range).await.unwrap();
        let bytes: Vec<_> = Box::pin(bytes).try_collect().await.unwrap();
        bytes.concat()
    }

    pub(crate) async fn get(&self, address: &str) -> Answer {
        self.send(&request("GET", address)).await
    }

    /// Sends only the first bytes of the body, and keeps the connection open.
    pub(crate) async fn begin(&self, request: &Request, part: usize) -> TcpStream {
        let mut connection = TcpStream::connect(("127.0.0.1", self.port)).await.unwrap();
        connection
            .write_all(&request.bytes(Some(part)))
            .await
            .unwrap();
        connection
    }

    pub(crate) async fn send_only(&self, request: &Request, part: usize) {
        self.begin(request, part).await.shutdown().await.unwrap();
    }

    /// Sends a file as the editor, and returns its ID.
    pub(crate) async fn sent(&self, kind: &str, body: &[u8]) -> i64 {
        self.sent_by(&self.editor.key, kind, body).await
    }

    async fn sent_by(&self, key: &str, kind: &str, body: &[u8]) -> i64 {
        let request = request("POST", format!("/v1/shop/files/{kind}"))
            .key(key)
            .header("File-Name", "a")
            .body(body);
        let answer = self.send_again(&request).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        answer.json()["id"].as_str().unwrap().parse().unwrap()
    }

    async fn change(&self, key: &str, address: &str, body: &Value) -> Answer {
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let request = request("POST", address)
            .key(key)
            .header("Idempotency-Key", &number.to_string())
            .header("Content-Type", "application/json")
            .body(body.to_string().as_bytes());
        self.send_again(&request).await
    }

    pub(crate) async fn use_file(&self, kind: &str, file: i64) -> Result<(), String> {
        self.use_by(&self.editor.key, kind, file).await
    }

    async fn use_by(&self, key: &str, kind: &str, file: i64) -> Result<(), String> {
        let body = json!({ "kind": kind, "file": file.to_string(), "fail": false });
        let answer = self.change(key, "/v1/shop/uses", &body).await;
        if answer.status == 200 {
            Ok(())
        } else {
            Err(answer.text())
        }
    }

    pub(crate) async fn use_and_fail(&self, kind: &str, file: i64) {
        let body = json!({ "kind": kind, "file": file.to_string(), "fail": true });
        let answer = self.change(&self.editor.key, "/v1/shop/uses", &body).await;
        assert_eq!(answer.error(), (409, "conflict".into()));
    }

    pub(crate) async fn release(&self, kind: &str, file: i64) {
        self.release_by(&self.editor.key, kind, file).await;
    }

    async fn release_by(&self, key: &str, kind: &str, file: i64) {
        let body = json!({ "kind": kind, "file": file.to_string() });
        let answer = self.change(key, "/v1/shop/releases", &body).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
    }

    async fn key(&self, id: i64) -> String {
        sqlx::query_scalar("SELECT key FROM kernel.file WHERE id = $1")
            .bind(id)
            .fetch_one(&self.db)
            .await
            .unwrap()
    }

    pub(crate) async fn address(&self, id: i64) -> String {
        format!("/files/{}", self.key(id).await)
    }

    /// Moves the time of all files back, because a test cannot wait for a day.
    pub(crate) async fn wait(&self, hours: i32) {
        self.wait_for("true", hours).await;
    }

    async fn wait_for(&self, which: &'static str, hours: i32) {
        // In the order of the IDs, because several callers do it at once.
        let sql = format!(
            "WITH old AS (SELECT id FROM kernel.file WHERE {which} ORDER BY id FOR UPDATE)
             UPDATE kernel.file SET unused_since = unused_since - make_interval(hours => {hours})
             WHERE id IN (SELECT id FROM old)"
        );
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&self.db)
            .await
            .unwrap();
    }

    pub(crate) async fn clean(&self) -> u64 {
        for _ in 0..5 {
            match self.files.clean(&self.database).await {
                Err(StorageError::Database(CommandError::Temporary(cause))) => {
                    println!("again: {cause}");
                }
                result => return result.unwrap(),
            }
        }
        panic!("the clean-up never succeeded");
    }

    /// The same as the job of every night.
    pub(crate) async fn clean_at_night(&self) {
        const KIND: &str = "kernel.remove_unused_files";
        let sql =
            "INSERT INTO kernel.job (kind, input) VALUES ('kernel.remove_unused_files', 'null')";
        sqlx::raw_sql(sql).execute(&self.db).await.unwrap();
        let minute = Duration::from_secs(60);
        let jobs = self.database.take_jobs(&[(KIND, 1)], minute).await;
        let job = jobs.unwrap().remove(0);
        let registry = registry();
        let kind = registry.jobs().iter().find(|kind| kind.name() == KIND);
        let kind = kind.unwrap();
        let files = Arc::new(self.files.clone());
        let work = job.work(kind, &self.database, Some(files));
        kind.run(work, job.input).await.unwrap();
    }

    pub(crate) async fn clean_all(&self) {
        self.wait(25).await;
        self.clean().await;
        assert_eq!(self.kept().await, Kept::default());
    }

    /// What is in the table and in the storage, also unfinished files.
    pub(crate) async fn kept(&self) -> Kept {
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.file")
            .fetch_one(&self.db)
            .await
            .unwrap();
        let files = match &self.place {
            Place::Folder(folder) => files_in(folder),
            Place::S3(client, folder) => {
                let folder = folder.as_str().into();
                let list: Vec<_> = client.list(Some(&folder)).try_collect().await.unwrap();
                list.len()
            }
        };
        Kept {
            rows: usize::try_from(rows).unwrap(),
            files,
        }
    }

    pub(crate) async fn wait_until_empty(&self) {
        for _ in 0..200 {
            if self.kept().await == Kept::default() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("something was left: {:?}", self.kept().await);
    }

    /// Waits until the storage has a part of the only file. For S3, returns when its upload is known.
    pub(crate) async fn wait_for_part(&self) {
        for _ in 0..200 {
            let has_part = match &self.place {
                Place::Folder(folder) => files_in(folder) == 1,
                Place::S3(..) => self.upload().await.is_some(),
            };
            if has_part {
                return tokio::time::sleep(Duration::from_millis(300)).await;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("no part arrived");
    }

    async fn upload(&self) -> Option<String> {
        sqlx::query_scalar("SELECT upload FROM kernel.file LIMIT 1")
            .fetch_optional(&self.db)
            .await
            .unwrap()
            .flatten()
    }

    /// Is the unfinished upload cancelled? A normal list does not show it.
    pub(crate) async fn upload_is_gone(&self, key: &str, upload: &str) -> bool {
        let Place::S3(client, folder) = &self.place else {
            return true;
        };
        let path = format!("{folder}/{key}").into();
        let part = vec![1; 10].into();
        client
            .put_part(&path, &upload.to_owned(), 5, part)
            .await
            .is_err()
    }

    pub(crate) async fn unfinished(&self) -> (String, Option<String>) {
        sqlx::query_as("SELECT key, upload FROM kernel.file")
            .fetch_one(&self.db)
            .await
            .unwrap()
    }

    pub(crate) async fn check(&self) -> (u64, Vec<String>) {
        let mut problems = Vec::new();
        let found = |problem: &Problem| problems.push(short(problem));
        let count = self.files.check(&self.database, found).await.unwrap();
        (count, problems)
    }

    /// Another copy of the program, with the same database and another storage.
    pub(crate) async fn another(&self, place: Where) -> Self {
        serve(
            self.options.clone(),
            self.db.clone(),
            place,
            self.editor.clone(),
        )
        .await
    }

    pub(crate) async fn copy(&self, to: &Self) -> (u64, u64, Vec<String>) {
        let done = self
            .files
            .copy(&self.database, to.files.storage())
            .await
            .unwrap();
        (
            done.copied,
            done.skipped,
            done.problems.iter().map(short).collect(),
        )
    }

    /// As if a program had been killed while it tested the folder, this many hours ago.
    pub(crate) fn leave_test(&self, name: &str, hours: u64) -> PathBuf {
        let Place::Folder(folder) = &self.place else {
            panic!("only for a folder");
        };
        let path = folder.join("te").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let time = std::time::SystemTime::now() - Duration::from_secs(hours * 3600);
        let file = std::fs::File::create(&path).unwrap();
        file.set_modified(time).unwrap();
        path
    }

    /// Removes a file that nothing uses, without waiting for a day.
    pub(crate) async fn remove_now(&self, id: i64) {
        sqlx::query("UPDATE kernel.file SET unused_since = 'epoch' WHERE id = $1")
            .bind(id)
            .execute(&self.db)
            .await
            .unwrap();
        assert_eq!(self.clean().await, 1);
    }

    /// Changes one byte in the storage.
    pub(crate) async fn damage(&self, id: i64) {
        let key = self.key(id).await;
        match &self.place {
            Place::Folder(folder) => {
                let path = folder.join(&key[..2]).join(&key);
                let mut bytes = std::fs::read(&path).unwrap();
                bytes[100] ^= 1;
                std::fs::write(path, bytes).unwrap();
            }
            Place::S3(client, folder) => {
                let path = format!("{folder}/{key}").into();
                let bytes = client.get(&path).await.unwrap().bytes().await.unwrap();
                let mut bytes = bytes.to_vec();
                bytes[100] ^= 1;
                client.put(&path, bytes.into()).await.unwrap();
            }
        }
    }

    pub(crate) async fn lose(&self, id: i64) {
        let key = self.key(id).await;
        match &self.place {
            Place::Folder(folder) => {
                std::fs::remove_file(folder.join(&key[..2]).join(&key)).unwrap();
            }
            Place::S3(client, folder) => {
                let path = format!("{folder}/{key}").into();
                client.delete(&path).await.unwrap();
            }
        }
    }

    pub(crate) fn hide_folder(&self, hide: bool) {
        let Place::Folder(folder) = &self.place else {
            panic!("only a folder can be hidden");
        };
        let hidden = folder.with_extension("hidden");
        let (from, to) = if hide {
            (folder, &hidden)
        } else {
            (&hidden, folder)
        };
        std::fs::rename(from, to).unwrap();
    }

    /// Callers send, use and release files, while clean-ups run. Returns the files that are still used.
    pub(crate) async fn many(&self, callers: usize, each: usize) -> Vec<i64> {
        let mut apps = Vec::new();
        for _ in 0..callers {
            apps.push(add_app(&self.database, &["shop.edit"]).await);
        }
        let work = apps.iter().enumerate().map(|(caller, app)| async move {
            let mut used = Vec::new();
            for number in 0..each {
                let large = (number + caller).is_multiple_of(10);
                let film = film(if large { 5_500_000 } else { 60_000 });
                let id = self.sent_by(&app.key, "film", &film).await;
                if number % 4 == 3 {
                    continue; // Never used.
                }
                if number % 4 == 2 {
                    self.wait_for("state = 'sent' AND id % 3 = 0", 25).await;
                }
                match self.use_by(&app.key, "shop.film", id).await {
                    Ok(()) if number % 4 == 1 => {
                        self.release_by(&app.key, "shop.film", id).await;
                    }
                    Ok(()) => used.push(id),
                    Err(text) => assert!(text.contains("not_found"), "{text}"),
                }
            }
            used
        });
        let work = futures_util::future::join_all(work);
        let clean = async {
            loop {
                self.clean().await;
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        let used = tokio::select! {
            used = work => used,
            () = clean => unreachable!("it never ends"),
        };
        let mut used = used.concat();
        used.sort_unstable();
        used
    }
}

fn short(problem: &Problem) -> String {
    format!("{} {} {}", problem.what, problem.kind, problem.id)
}

fn files_in(folder: &Path) -> usize {
    let entries = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    entries
        .map(|path| if path.is_dir() { files_in(&path) } else { 1 })
        .sum()
}

#[derive(Clone)]
pub(crate) struct Request {
    method: &'static str,
    address: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    chunked: bool,
}

pub(crate) fn request(method: &'static str, address: impl Into<String>) -> Request {
    Request {
        method,
        address: address.into(),
        headers: Vec::new(),
        body: Vec::new(),
        chunked: false,
    }
}

impl Request {
    pub(crate) fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    pub(crate) fn key(self, key: &str) -> Self {
        self.header("Authorization", &format!("Bearer {key}"))
    }

    pub(crate) fn body(mut self, body: &[u8]) -> Self {
        self.body = body.to_vec();
        self
    }

    /// Does not say how long the body is.
    pub(crate) fn chunked(mut self) -> Self {
        self.chunked = true;
        self
    }

    /// `part` cuts the body, but the headers still promise all of it.
    fn bytes(&self, part: Option<usize>) -> Vec<u8> {
        let mut text = format!("{} {} HTTP/1.1\r\nHost: x\r\n", self.method, self.address);
        text += "Connection: close\r\n";
        for (name, value) in &self.headers {
            text += &format!("{name}: {value}\r\n");
        }
        let body = &self.body[..part.unwrap_or(self.body.len())];
        if self.chunked {
            text += "Transfer-Encoding: chunked\r\n\r\n";
            let mut bytes = text.into_bytes();
            for piece in body.chunks(100_000) {
                bytes.extend_from_slice(format!("{:x}\r\n", piece.len()).as_bytes());
                bytes.extend_from_slice(piece);
                bytes.extend_from_slice(b"\r\n");
            }
            if part.is_none() {
                bytes.extend_from_slice(b"0\r\n\r\n");
            }
            return bytes;
        }
        text += &format!("Content-Length: {}\r\n\r\n", self.body.len());
        [text.as_bytes(), body].concat()
    }
}

#[derive(Debug)]
pub(crate) struct Answer {
    pub(crate) status: u16,
    headers: BTreeMap<String, String>,
    pub(crate) body: Vec<u8>,
}

impl Answer {
    pub(crate) async fn read(mut connection: TcpStream) -> Self {
        Self::from(&mut connection).await
    }

    async fn from(connection: &mut (impl AsyncReadExt + Unpin)) -> Self {
        let mut bytes = Vec::new();
        let reading = connection.read_to_end(&mut bytes);
        let read = tokio::time::timeout(Duration::from_secs(60), reading).await;
        let _ = read.expect("the server answers in time");
        let end = bytes.windows(4).position(|part| part == b"\r\n\r\n");
        let end = end.expect("an answer");
        let head = std::str::from_utf8(&bytes[..end]).unwrap();
        let mut lines = head.lines();
        let status = lines.next().unwrap()[9..12].parse().unwrap();
        let headers = lines.map(|line| {
            let (name, value) = line.split_once(": ").unwrap();
            (name.to_lowercase(), value.to_owned())
        });
        Self {
            status,
            headers: headers.collect(),
            body: bytes[end + 4..].to_vec(),
        }
    }

    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    pub(crate) fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub(crate) fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }

    pub(crate) fn error(&self) -> (u16, String) {
        assert_eq!(
            self.header("content-type"),
            Some("application/problem+json")
        );
        assert_eq!(self.header("cache-control"), Some("no-store"));
        (
            self.status,
            self.json()["code"].as_str().unwrap().to_owned(),
        )
    }

    pub(crate) fn is_unknown(&self) {
        assert_eq!(self.error(), (404, "not_found".into()));
    }

    /// Everything that a client sees, except what is different for each request.
    pub(crate) fn without_request_id(&self) -> (u16, BTreeMap<String, String>, Value) {
        let mut headers = self.headers.clone();
        headers.remove("request-id");
        headers.remove("date");
        let mut body = self.json();
        body.as_object_mut().unwrap().remove("request_id");
        (self.status, headers, body)
    }
}
