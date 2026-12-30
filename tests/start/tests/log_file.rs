//! The log in files, of a real program. Needs PostgreSQL and S3, see `DATABASE_URL` and `ECOMMINUX_TEST_S3`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use ecomminux_files::Storage;
use serde_json::Value;
use sqlx::postgres::PgPool;
use support::{Copy, get, url, wait_for};

/// It is removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("ecomminux-{}-{name}", std::process::id());
        let folder = Self(std::env::temp_dir().join(name));
        std::fs::create_dir_all(folder.0.join("backup")).unwrap();
        folder
    }

    /// The program makes the folder `logs`.
    fn file(&self) -> String {
        self.path("logs/shop.log")
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().to_owned()
    }

    fn names(&self, folder: &str) -> Vec<String> {
        let files = std::fs::read_dir(self.0.join(folder)).unwrap();
        let mut names: Vec<_> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort_unstable();
        names
    }

    /// Of all files, in order.
    fn text(&self) -> String {
        let names = self.names("logs").into_iter();
        let read = |name| std::fs::read_to_string(self.0.join("logs").join(name)).unwrap();
        names.map(read).collect()
    }

    fn wait_until_the_old_one_is_gone(&self) {
        let old = self.0.join("logs/shop.2020-01-01.log");
        wait_for("the backup", || (!old.exists()).then_some(()));
    }

    /// A finished file from a long time ago.
    fn add_old(&self, text: &str) {
        std::fs::create_dir_all(self.0.join("logs")).unwrap();
        let path = self.0.join("logs/shop.2020-01-01.log");
        std::fs::write(&path, text).unwrap();
        let file = std::fs::File::options().append(true).open(path).unwrap();
        let hour = Duration::from_secs(3600);
        file.set_modified(SystemTime::now() - hour).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn start(db: &str, folder: &Folder, more: &[(&str, &str)], flags: &[&str]) -> Copy {
    let (file, reports) = (folder.file(), folder.path("reports"));
    let mut all = vec![("ECOMMINUX_LOG_FILE", &*file), ("TEST_REPORTS", &*reports)];
    all.extend(more);
    Copy::start_with(db, "trouble", flags, &all)
}

#[cfg(unix)]
#[sqlx::test]
async fn the_file_has_everything_of_the_error_output(db: PgPool) {
    let folder = Folder::new("log-json");
    let mut copy = start(&url(&db), &folder, &[], &["--log-format=json"]);
    let port = copy.port_in_json("public");
    get(port, "/v1/trouble/error");
    get(port, "/v1/trouble/panic");
    copy.signal("-TERM");
    assert_eq!(copy.exit_code(), 0);
    // The time is a little different, because each place writes its own.
    let lines = |text: &str| {
        let mut lines: Vec<_> = text
            .lines()
            .map(|line| {
                let mut line: Value = serde_json::from_str(line).unwrap();
                line["timestamp"].take();
                line.to_string()
            })
            .collect();
        lines.sort_unstable();
        lines
    };
    let log = copy.log();
    assert_eq!(lines(&folder.text()), lines(&log));
    assert!(log.contains("a panic") && log.contains("Anna Private"));
}

#[cfg(unix)]
#[sqlx::test]
async fn the_text_has_lines_of_modules_panics_and_no_colours(db: PgPool) {
    let folder = Folder::new("log-text");
    let mut copy = start(&url(&db), &folder, &[("NO_COLOR", "")], &[]);
    wait_for("start", || folder_has(&folder, " ready role="));
    let text = folder.text();
    let line = text.lines().find(|line| line.contains("public address"));
    let port = line.unwrap().rsplit(':').next().unwrap();
    let port = port.trim().parse().unwrap();
    get(port, "/v1/trouble/error");
    get(port, "/v1/trouble/panic");
    // It is a file of the same day for the next start, too.
    copy.signal("-TERM");
    assert_eq!(copy.exit_code(), 0);
    let before = folder.text();
    // What a developer writes in a module, with its fields.
    assert!(before.contains("this will not work customer=\"Anna Private\" tries=2"));
    assert!(before.contains("a panic place="), "{before}");
    assert!(before.contains("stopping") && !before.contains('\u{1b}'));
    let nobody = "postgres://nobody@127.0.0.1:1/x";
    let mut copy = start(nobody, &folder, &[("ECOMMINUX_DATABASE_WAIT", "1")], &[]);
    assert_eq!(copy.exit_code(), 1);
    let after = folder.text();
    assert!(after.starts_with(&before));
    assert!(after.contains("the program stopped error="), "{after}");
}

#[sqlx::test]
async fn a_broken_folder_is_told_once_and_the_shop_goes_on(db: PgPool) {
    let folder = Folder::new("log-broken");
    let copy = start(&url(&db), &folder, &[], &["--log-format=json"]);
    let port = copy.port_in_json("public");
    std::fs::remove_dir_all(folder.0.join("logs")).unwrap();
    std::fs::write(folder.0.join("logs"), "").unwrap();
    let text = "\"message\":\"the log file cannot be written\"";
    wait_for("the message", || {
        assert_eq!(get(port, "/v1/trouble/error").0, 500);
        copy.log().contains(text).then_some(())
    });
    std::thread::sleep(Duration::from_millis(1100));
    assert_eq!(get(port, "/v1/trouble/error").0, 500);
    let log = copy.log();
    assert_eq!(log.matches(text).count(), 1, "{log}");
    for line in log.lines() {
        serde_json::from_str::<Value>(line).unwrap_or_else(|_| panic!("{line}"));
    }
}

#[cfg(unix)]
#[sqlx::test]
async fn a_module_opens_a_log_while_the_shop_runs(db: PgPool) {
    let folder = Folder::new("log-own");
    // A quiet log does not make the own ones empty.
    let quiet = [("RUST_LOG", "info,start_tests=error")];
    let mut copy = start(&url(&db), &folder, &quiet, &["--log-format=json"]);
    let port = copy.port_in_json("public");
    assert!(!folder.0.join("logs/shop.own").exists());
    for (name, status) in [("prices-1", 200), ("prices-2", 200), ("..%2Fx", 500)] {
        let path = format!("/v1/trouble/own-log?log={name}");
        assert_eq!(get(port, &path).0, status, "{name}");
    }
    copy.signal("-TERM");
    assert_eq!(copy.exit_code(), 0);
    let names = folder.names("logs/shop.own");
    assert_eq!(names.len(), 2, "{names:?}");
    for (name, log) in names.iter().zip(["prices-1", "prices-2"]) {
        // One for each month, such as `prices-1.2026-12.log`.
        let month = name.strip_prefix(&format!("{log}."));
        let month = month.and_then(|name| name.strip_suffix(".log"));
        assert_eq!(month.map(str::len), Some(7), "{name}");
        let text = std::fs::read_to_string(folder.0.join("logs/shop.own").join(name)).unwrap();
        let lines: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert_eq!(lines[0]["fields"]["lines"], 3);
        for line in &lines {
            assert_eq!(line["fields"]["log"], *log);
            assert_eq!(line["target"], "start_tests");
            assert!(line["spans"][0]["id"].is_string(), "{line}");
        }
    }
    assert!(!copy.log().contains("the price list"), "{}", copy.log());
    // It is reported, without private texts.
    let reports = std::fs::read_to_string(folder.path("reports")).unwrap();
    assert!(reports.contains("start_tests the price list is old"));
    assert!(!reports.contains("Anna"), "{reports}");
}

#[cfg(unix)]
#[sqlx::test]
async fn own_logs_are_in_the_usual_log_when_they_must(db: PgPool) {
    let folder = Folder::new("log-own-usual");
    let path = "/v1/trouble/own-log?log=prices";
    let mut copy = start(&url(&db), &folder, &[], &["--log-format=json"]);
    assert_eq!(get(copy.port_in_json("public"), path).0, 200);
    copy.signal("-TERM");
    assert_eq!(copy.exit_code(), 0);
    std::fs::remove_dir_all(folder.0.join("logs/shop.own")).unwrap();
    for text in [copy.log(), folder.text()] {
        assert!(text.contains("the price list is old"), "{text}");
        assert!(!text.contains("the price list was loaded"), "{text}");
    }
    // Without a file for the log, everything.
    let none = [("ECOMMINUX_LOG_FILE", "")];
    let mut copy = start(&url(&db), &folder, &none, &["--log-format=json"]);
    assert_eq!(get(copy.port_in_json("public"), path).0, 200);
    copy.signal("-TERM");
    assert_eq!(copy.exit_code(), 0);
    let log = copy.log();
    assert!(log.contains("the price list is old") && log.contains("the price list was loaded"));
    assert!(log.contains("\"log\":\"prices\""));
    assert!(!folder.0.join("logs/shop.own").exists());
}

fn folder_has(folder: &Folder, text: &str) -> Option<()> {
    let is_there = folder.0.join("logs").exists();
    (is_there && folder.text().contains(text)).then_some(())
}

#[sqlx::test]
async fn an_old_file_goes_to_the_backup(db: PgPool) {
    let folder = Folder::new("log-backup");
    folder.add_old("an old line\n");
    // Without a place for it, it stays.
    let copy = start(&url(&db), &folder, &[], &[]);
    copy.wait_until_ready();
    drop(copy);
    assert_eq!(folder.names("logs").len(), 2);
    let place = folder.path("backup");
    let copy = start(&url(&db), &folder, &[("ECOMMINUX_LOG_BACKUP", &place)], &[]);
    folder.wait_until_the_old_one_is_gone();
    let saved = folder.names("backup");
    assert_eq!(saved.len(), 1, "{saved:?} {}", copy.log());
    assert!(saved[0].starts_with("shop.2020-01-01.1.") && saved[0].ends_with(".log.gz"));
}

#[sqlx::test]
async fn an_old_file_goes_to_s3(db: PgPool) {
    let folder = Folder::new("log-s3");
    // Another one for each run.
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let part = format!("logs-{}", now.unwrap().as_nanos());
    folder.add_old(&part);
    let endpoint = std::env::var("ECOMMINUX_TEST_S3").unwrap();
    let place = format!("s3://test/{part}");
    let settings = [
        ("ECOMMINUX_LOG_BACKUP", &*place),
        ("ECOMMINUX_LOG_BACKUP_ENDPOINT", &*endpoint),
    ];
    let copy = start(&url(&db), &folder, &settings, &[]);
    folder.wait_until_the_old_one_is_gone();
    drop(copy);
    let mut hash = sha2::Sha256::default();
    sha2::Digest::update(&mut hash, &part);
    let hash = sha2::Digest::finalize(hash);
    let hash: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    let name = format!("shop.2020-01-01.1.{}.log.gz", &hash[..12]);
    let storage = Storage::for_backups(&place, Some(&endpoint)).unwrap();
    let saved = storage.read_backup(&name).await.unwrap().unwrap();
    // The first bytes of every gzip file.
    assert_eq!(saved[..2], [0x1f, 0x8b]);
}

#[sqlx::test]
async fn mistakes_are_found_at_the_start(db: PgPool) {
    let folder = Folder::new("log-wrong");
    std::fs::write(folder.0.join("a_file"), "").unwrap();
    let good = folder.file();
    let below_a_file = folder.path("a_file/shop.log");
    for (settings, message) in [
        (
            vec![("ECOMMINUX_LOG_FILE", &*below_a_file)],
            "ECOMMINUX_LOG_FILE",
        ),
        (vec![("ECOMMINUX_LOG_FILE", "logs/")], "ECOMMINUX_LOG_FILE"),
        (
            vec![("ECOMMINUX_LOG_BACKUP", "/x")],
            "needs ECOMMINUX_LOG_FILE",
        ),
        (
            vec![
                ("ECOMMINUX_LOG_FILE", &*good),
                ("ECOMMINUX_LOG_BACKUP", "https://key@x"),
            ],
            "ECOMMINUX_LOG_BACKUP",
        ),
        (vec![("ECOMMINUX_LOG_DAYS", "0")], "--log-days"),
        (vec![("ECOMMINUX_LOG_MB", "9")], "--log-mb"),
    ] {
        let mut copy = Copy::start_with(&url(&db), "", &[], &settings);
        assert_eq!(copy.exit_code(), 2, "{message}");
        let log = copy.log();
        assert!(log.contains(message) && !log.contains("key@"), "{log}");
    }
    // Empty variables are the same as none.
    let none = [("ECOMMINUX_LOG_FILE", ""), ("ECOMMINUX_LOG_BACKUP", " ")];
    Copy::start_with(&url(&db), "", &[], &none).wait_until_ready();
}
