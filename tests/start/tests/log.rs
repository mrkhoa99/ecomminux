//! The log of a real program, and what it reports. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::Value;
use sqlx::postgres::PgPool;
use support::{Copy, get, url, wait_for};

/// The file with the reports. It is removed when the test ends.
struct File(PathBuf);

impl File {
    fn new(name: &str) -> Self {
        let name = format!("ecomminux-{}-{name}", std::process::id());
        Self(std::env::temp_dir().join(name))
    }
    fn lines(&self) -> Vec<String> {
        let text = std::fs::read_to_string(&self.0).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn start(db: &str, file: &File, more: &[(&str, &str)], flags: &[&str]) -> Copy {
    let path = file.0.to_str().unwrap();
    let mut all = vec![("TEST_REPORTS", path)];
    all.extend(more);
    Copy::start_with(db, "trouble", flags, &all)
}

/// The ID that the client gets in the answer.
fn request_id(body: &str) -> String {
    let body: Value = serde_json::from_str(body).unwrap();
    body["request_id"].as_str().unwrap().to_owned()
}

#[cfg(unix)]
#[sqlx::test]
async fn each_line_is_json_and_problems_are_reported(db: PgPool) {
    let file = File::new("json");
    let mut copy = start(&url(&db), &file, &[], &["--log-format=json"]);
    let port = copy.port_in_json("public");
    let (status, body) = get(port, "/v1/trouble/error");
    assert_eq!(status, 500);
    let error = request_id(&body);
    let (status, body) = get(port, "/v1/trouble/panic");
    assert_eq!(status, 500);
    let panic = request_id(&body);
    copy.signal("-TERM");
    assert_eq!(copy.exit_code(), 0);

    let log = copy.log();
    let lines: Vec<Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("{line}")))
        .collect();
    for line in &lines {
        for name in ["timestamp", "level", "target", "fields"] {
            assert!(!line[name].is_null(), "{line}");
        }
    }
    let find = |message: &str| {
        let found = lines
            .iter()
            .find(|line| line["fields"]["message"] == message);
        found.unwrap_or_else(|| panic!("{message}: {log}"))
    };
    let warning = find("this will not work");
    assert_eq!(warning["fields"]["customer"], "Anna Private");
    assert_eq!(warning["spans"][0]["id"], *error);
    let a_panic = find("a panic");
    assert_eq!(a_panic["fields"]["text"], "Anna Private\nwas here");
    assert_eq!(a_panic["spans"][0]["id"], *panic);

    let reports = file.lines();
    let has = |start: &str, end: &str| {
        let found = |line: &&String| line.starts_with(start) && line.ends_with(end);
        assert!(
            reports.iter().any(|line| found(&line)),
            "{start} {end}: {reports:?}"
        );
    };
    has(
        &format!("Warning 1 {error} start_tests this will not work"),
        "{\"tries\": \"2\"}",
    );
    has(
        &format!("Error 1 {error} ecomminux_http"),
        "the machine is broken\"}",
    );
    has(&format!("Error 1 {panic} ecomminux_cli"), "\"}");
    has(
        &format!("Error 1 {panic} ecomminux_http"),
        "a panic ended the request {}",
    );
    assert!(reports.iter().any(|line| line.contains("main.rs:")));
    assert!(!reports.concat().contains("Anna"), "{reports:?}");
    // What the reporter logs would go on for ever.
    for own in ["the reporter has a problem", "its task has a problem"] {
        find(own);
        assert!(!reports.concat().contains(own), "{reports:?}");
    }
}

#[sqlx::test]
async fn the_text_stays_and_reports_do_not_need_the_log(db: PgPool) {
    let file = File::new("text");
    let copy = start(&url(&db), &file, &[], &[]);
    copy.wait_until_ready();
    get(copy.port("public"), "/v1/trouble/panic");
    let sent = || {
        file.lines()
            .iter()
            .any(|line| line.contains(" a panic "))
            .then_some(())
    };
    wait_for("a report", sent);
    let log = wait_for("the panic", || {
        Some(copy.log()).filter(|log| log.contains("was here"))
    });
    // Once, as Rust shows it.
    assert_eq!(log.matches("Anna Private").count(), 1, "{log}");
    assert!(log.contains("panicked at tests/start/src/main.rs"), "{log}");

    // The database is away, so the shop stops. Nobody reads a log, but there is a report.
    let file = File::new("away");
    let away = "postgres://someone:TopSecret@127.0.0.1:1/shop";
    let mut copy = start(away, &file, &[("RUST_LOG", "off")], &["--database-wait=1"]);
    assert_eq!(copy.exit_code(), 1);
    assert!(copy.log().starts_with("error: the database did not answer"));
    assert_eq!(copy.log().lines().count(), 1);
    let reports = file.lines();
    assert!(
        reports
            .iter()
            .any(|line| line.contains("the program stopped")),
        "{reports:?}"
    );
    assert!(!reports.concat().contains("someone"));
}

#[test]
fn the_format_can_be_set_for_every_command() {
    let run = |args: &[&str], format: &str| -> Output {
        Command::new(env!("CARGO_BIN_EXE_start-tests"))
            .args(args)
            .env("DATABASE_URL", "postgres://127.0.0.1:1/shop")
            .env("ECOMMINUX_DATABASE_WAIT", "1")
            .env("ECOMMINUX_LOG_FORMAT", format)
            .output()
            .unwrap()
    };
    // One of the framework, and one of a module.
    let owner = ["add-owner", "--name", "Anna", "--email", "a@example.com"];
    for args in [&["jobs", "list"][..], &owner] {
        let text = |output: Output| String::from_utf8(output.stderr).unwrap();
        let json = text(run(args, "json"));
        let first: Value = serde_json::from_str(json.lines().next().unwrap()).unwrap();
        assert_eq!(first["level"], "WARN");
        let plain = text(run(args, "text"));
        assert!(!plain.contains('{'), "{plain}");
        let flag = [args, &["--log-format", "json"]].concat();
        assert!(text(run(&flag, "text")).starts_with('{'));
        let wrong = run(args, "xml");
        assert_eq!(wrong.status.code(), Some(2));
        let wrong = text(wrong);
        assert!(wrong.contains("text, json"), "{wrong}");
    }
}
