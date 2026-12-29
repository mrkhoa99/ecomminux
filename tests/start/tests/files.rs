//! Files with real programs, which are killed. Needs PostgreSQL, see `DATABASE_URL`, and an S3 server,
//! see `ECOMMINUX_TEST_S3`.

mod support;

use access::AccessControl;
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU16, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use ecomminux_kernel::Registry;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::Database;
use sqlx::postgres::PgPool;
use support::{Copy, url};

const CALLERS: u32 = 10;
const EACH: u32 = 100;

/// Runs the program with these arguments until it ends.
fn run(db: &PgPool, project: &str, args: &[&str]) -> Output {
    command(db, project, args).output().unwrap()
}

fn command(db: &PgPool, project: &str, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_start-tests"));
    command
        .args(args)
        .env("DATABASE_URL", url(db))
        .env("TEST_PROJECT", project)
        .env("RUST_LOG", "warn")
        .env_remove("ECOMMINUX_FILES");
    command
}

/// A folder that is removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("ecomminux-start-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn text(&self) -> &str {
        self.0.to_str().unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn make_tests_old(storage: &Path) {
    let Ok(entries) = std::fs::read_dir(storage.join("te")) else {
        return;
    };
    for entry in entries {
        let file = std::fs::File::options()
            .write(true)
            .open(entry.unwrap().path());
        file.unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
    }
}

fn files_in(folder: &Path) -> usize {
    let entries = std::fs::read_dir(folder).unwrap();
    let paths = entries.map(|entry| entry.unwrap().path());
    paths
        .map(|path| if path.is_dir() { files_in(&path) } else { 1 })
        .sum()
}

#[sqlx::test]
async fn a_wrong_storage_stops_the_start(db: PgPool) {
    let start = |files: Option<&str>, more: &[&str]| {
        let mut args = vec!["run", "--listen=127.0.0.1:0", "--ops-listen=127.0.0.1:0"];
        args.extend(files.map(|_| "--files"));
        args.extend(files);
        args.extend(more);
        let output = run(&db, "files", &args);
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(!text.contains("secret"), "{text}");
        (output.status.code().unwrap(), text)
    };
    let (code, text) = start(None, &[]);
    assert_eq!(code, 2);
    assert!(text.contains("ECOMMINUX_FILES must be set"), "{text}");
    for wrong in [
        "",
        "s3://",
        "s3://key:secret@bucket/x",
        "https://secret.example/x",
    ] {
        let (code, text) = start(Some(wrong), &[]);
        assert_eq!(code, 2, "{wrong}: {text}");
    }
    let folder = Folder::new();
    let missing = folder.0.join("missing");
    let (code, text) = start(missing.to_str(), &[]);
    assert_eq!(code, 1);
    assert!(text.contains("the folder does not exist"), "{text}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let allow = |mode| {
            let permissions = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(&folder.0, permissions).unwrap();
        };
        allow(0o555);
        // The superuser can write everywhere.
        if std::fs::write(folder.0.join("x"), "").is_err() {
            let (code, text) = start(Some(folder.text()), &[]);
            assert_eq!(code, 1);
            assert!(text.contains("cannot use the file storage"), "{text}");
        }
        allow(0o755);
    }
    let nobody = ["--files-endpoint", "http://127.0.0.1:1"];
    let (code, text) = start(Some("s3://bucket/x"), &nobody);
    assert_eq!(code, 1);
    assert!(
        text.contains("cannot use the file storage s3://bucket/x"),
        "{text}"
    );
    // Nothing was set up.
    let schemas = "SELECT count(*) FROM pg_namespace WHERE nspname = 'kernel'";
    let count: i64 = sqlx::query_scalar(schemas).fetch_one(&db).await.unwrap();
    assert_eq!(count, 0);

    // A project without files does not need a storage.
    let copy = Copy::start(&url(&db), "", &[]);
    copy.wait_until_ready();
}

/// `None` if the connection was lost.
fn send(port: u16, head: &str, body: &[u8]) -> Option<(u16, Vec<u8>)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    let limit = Some(Duration::from_secs(30));
    stream.set_read_timeout(limit).ok()?;
    let length = body.len();
    let head = format!("{head}Host: x\r\nConnection: close\r\nContent-Length: {length}\r\n\r\n");
    stream.write_all(head.as_bytes()).ok()?;
    stream.write_all(body).ok()?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).ok()?;
    let end = answer.windows(4).position(|part| part == b"\r\n\r\n")?;
    let status = std::str::from_utf8(answer.get(9..12)?).ok()?.parse().ok()?;
    Some((status, answer[end + 4..].to_vec()))
}

fn picture(number: u32) -> Vec<u8> {
    let size = if number.is_multiple_of(25) {
        6_000_000
    } else {
        30_000
    };
    let words = (0..size / 4).map(|place: u32| place.wrapping_mul(2_654_435_761) ^ number);
    words.flat_map(u32::to_le_bytes).collect()
}

async fn access_key(db: &PgPool) -> String {
    let options = (*db.connect_options()).clone();
    let database = Database::new(
        options,
        &Registry::new(vec![Box::new(AccessControl)]).unwrap(),
    );
    let test = Caller::system("test");
    let name = "Test".to_owned();
    let caller = database.execute(&test, &AddApp { name }).await.unwrap();
    let role = AddRole {
        name: "Editor".to_owned(),
        permissions: vec!["pictures.edit".to_owned()],
    };
    let role = database.execute(&test, &role).await.unwrap();
    let give = GiveRole { caller, role };
    database.execute(&test, &give).await.unwrap();
    let create = CreateKey { caller, days: None };
    let key = database.execute(&test, &create).await.unwrap();
    key.reveal().to_owned()
}

/// Repeats until the change is answered, also when the program is killed.
fn change(port: &AtomicU16, key: &str, address: &str, file: &str) -> u16 {
    let retry = format!("{address} {file}");
    let body = format!("{{\"picture\": \"{file}\"}}");
    loop {
        let head = format!(
            "POST /v1/admin/pictures/{address} HTTP/1.1\r\nAuthorization: Bearer {key}\r\n\
             Idempotency-Key: {retry}\r\nContent-Type: application/json\r\n"
        );
        match send(port.load(Ordering::SeqCst), &head, body.as_bytes()) {
            Some((status @ (200 | 422), _)) => return status,
            Some((503, _)) | None => thread::sleep(Duration::from_millis(20)),
            Some((status, body)) => panic!("{status} {}", String::from_utf8_lossy(&body)),
        }
    }
}

/// SC-002. The program and its clean-ups are killed at random, while callers send, use and release files.
async fn nothing_is_lost_or_left(db: PgPool, storage: &str, endpoint: Option<&str>) {
    let mut files = vec!["--files", storage];
    if let Some(endpoint) = endpoint {
        files.extend(["--files-endpoint", endpoint]);
    }
    let start = || {
        let copy = Copy::start(&url(&db), "files", &files);
        copy.wait_until_ready();
        copy
    };
    let mut copy = start();
    let port = Arc::new(AtomicU16::new(copy.port("public")));
    let key = access_key(&db).await;
    let lost = Arc::new(AtomicU32::new(0));
    let used = Arc::new(Mutex::new(BTreeSet::new()));
    let callers: Vec<_> = (0..CALLERS)
        .map(|caller| {
            let (port, key) = (Arc::clone(&port), key.clone());
            let (lost, used) = (Arc::clone(&lost), Arc::clone(&used));
            thread::spawn(move || {
                for number in caller * EACH..(caller + 1) * EACH {
                    let picture = picture(number);
                    let head = format!(
                        "POST /v1/admin/pictures/files/picture HTTP/1.1\r\n\
                         Authorization: Bearer {key}\r\nFile-Name: {number}\r\n"
                    );
                    let file = loop {
                        match send(port.load(Ordering::SeqCst), &head, &picture) {
                            Some((200, body)) => {
                                let body: serde_json::Value =
                                    serde_json::from_slice(&body).unwrap();
                                break body["id"].as_str().unwrap().to_owned();
                            }
                            Some((503, _)) | None => {
                                lost.fetch_add(1, Ordering::Relaxed);
                                thread::sleep(Duration::from_millis(20));
                            }
                            Some((status, body)) => {
                                panic!("{status} {}", String::from_utf8_lossy(&body))
                            }
                        }
                    };
                    if number % 5 == 0 || change(&port, &key, "hang", &file) != 200 {
                        continue;
                    }
                    if number % 5 == 1 {
                        assert_eq!(change(&port, &key, "take-down", &file), 200);
                        continue;
                    }
                    used.lock()
                        .unwrap()
                        .insert((file.parse::<i64>().unwrap(), number));
                }
            })
        })
        .collect();

    // Only complete files become old. An upload can never be as old as a day, because it is stopped
    // after an hour.
    let make_old =
        "UPDATE kernel.file SET unused_since = 'epoch' WHERE state = 'sent' AND id % 7 = 0
        AND unused_since IS NOT NULL";
    let clean: Vec<_> = ["files", "clean"]
        .into_iter()
        .chain(files.iter().copied())
        .collect();
    let (mut kills, mut round) = (0, 0_u64);
    while callers.iter().any(|caller| !caller.is_finished()) {
        round += 1;
        sqlx::query(make_old).execute(&db).await.unwrap();
        let mut cleaner = command(&db, "files", &clean)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        // Different at every round, so that kills hit every step. The time grows, and the kills end,
        // or a slow computer would never receive a large file, and the test would never end.
        thread::sleep(Duration::from_millis(60 + round * 37 % (200 + round * 10)));
        if round.is_multiple_of(2) && kills < 30 {
            copy = {
                copy.process.kill().unwrap();
                kills += 1;
                start()
            };
            port.store(copy.port("public"), Ordering::SeqCst);
        }
        let _ = cleaner.kill();
        cleaner.wait().unwrap();
    }
    for caller in callers {
        caller.join().unwrap();
    }
    let used = used.lock().unwrap().clone();
    let lost = lost.load(Ordering::Relaxed);
    println!(
        "{} files used, {kills} kills, {lost} uploads lost",
        used.len()
    );
    assert!(kills > 5 && lost > 0, "{kills} kills, {lost} lost");

    sqlx::query("UPDATE kernel.file SET unused_since = 'epoch' WHERE unused_since IS NOT NULL")
        .execute(&db)
        .await
        .unwrap();
    // Also the small files of a program that was killed while it tested the folder.
    if endpoint.is_none() {
        make_tests_old(Path::new(storage));
    }
    let done = run(&db, "files", &clean);
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let rows: Vec<(i64, i32)> = sqlx::query_as("SELECT id, uses FROM kernel.file ORDER BY id")
        .fetch_all(&db)
        .await
        .unwrap();
    let expected: Vec<_> = used.iter().map(|&(id, _)| (id, 1)).collect();
    assert_eq!(rows, expected);
    let check: Vec<_> = ["files", "check"]
        .into_iter()
        .chain(files.iter().copied())
        .collect();
    let checked = run(&db, "files", &check);
    assert!(checked.status.success());
    let text = String::from_utf8(checked.stdout).unwrap();
    assert_eq!(text, format!("checked {}\n", used.len()));
    if endpoint.is_none() {
        assert_eq!(files_in(Path::new(storage)), used.len());
    }
    // The bytes are those that were sent, and not only those that were saved.
    for &(id, number) in used.iter().take(50) {
        let name: String = sqlx::query_scalar("SELECT key FROM kernel.file WHERE id = $1")
            .bind(id)
            .fetch_one(&db)
            .await
            .unwrap();
        let get = format!("GET /files/{name} HTTP/1.1\r\n");
        let (status, body) = send(port.load(Ordering::SeqCst), &get, b"").unwrap();
        assert!(status == 200 && body == picture(number), "file {id}");
    }
}

#[sqlx::test]
async fn nothing_is_lost_or_left_in_a_folder(db: PgPool) {
    let folder = Folder::new();
    nothing_is_lost_or_left(db, folder.text(), None).await;
}

#[sqlx::test]
async fn nothing_is_lost_or_left_in_s3(db: PgPool) {
    let endpoint = std::env::var("ECOMMINUX_TEST_S3")
        .expect("this test needs an S3 server. See \"Test with S3\" in docs/guides/store-files.md");
    let time = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis();
    let storage = format!("s3://test/start-{time}");
    nothing_is_lost_or_left(db, &storage, Some(&endpoint)).await;
}

#[sqlx::test]
async fn an_operator_moves_and_checks_files(db: PgPool) {
    let (from, to) = (Folder::new(), Folder::new());
    let copy = Copy::start(&url(&db), "files", &["--files", from.text()]);
    copy.wait_until_ready();
    let port = AtomicU16::new(copy.port("public"));
    let key = access_key(&db).await;
    let head = format!(
        "POST /v1/admin/pictures/files/picture HTTP/1.1\r\nAuthorization: Bearer {key}\r\n\
         File-Name: a\r\n"
    );
    for number in 1..=2 {
        let picture = picture(number);
        assert_eq!(
            send(port.load(Ordering::SeqCst), &head, &picture)
                .unwrap()
                .0,
            200
        );
        assert_eq!(change(&port, &key, "hang", &number.to_string()), 200);
    }
    let run = |args: &[&str]| {
        let output = run(&db, "files", args);
        let text = String::from_utf8(output.stdout).unwrap();
        (output.status.code().unwrap(), text)
    };
    let move_files = ["files", "copy", "--files", from.text(), "--to", to.text()];
    assert_eq!(run(&move_files), (0, "copied 2, already there 0\n".into()));
    assert_eq!(run(&move_files), (0, "copied 0, already there 2\n".into()));
    let check = ["files", "check", "--files", to.text()];
    assert_eq!(run(&check), (0, "checked 2\n".into()));
    let name: String = sqlx::query_scalar("SELECT key FROM kernel.file WHERE id = 1")
        .fetch_one(&db)
        .await
        .unwrap();
    std::fs::remove_file(to.0.join(&name[..2]).join(&name)).unwrap();
    let missing = format!("missing  pictures.picture  file 1  {name}\nchecked 2\n");
    assert_eq!(run(&check), (1, missing));
    assert_eq!(
        run(&["files", "clean", "--files", to.text()]),
        (0, "removed 0\n".into())
    );
}
