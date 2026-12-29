//! What an operator sees of services. Needs PostgreSQL, see `DATABASE_URL`.

mod support;

use std::process::Command;

use sqlx::postgres::PgPool;
use support::{Copy, url};

#[test]
fn the_list_needs_no_database() {
    let output = Command::new(env!("CARGO_BIN_EXE_start-tests"))
        .arg("services")
        .env("TEST_PROJECT", "services")
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert!(output.status.success());
    let expected = "\
words.old: Greets as before
  will end, use words.greeter
  replaced by casual
words.greeter: Greets a customer
  replaced by casual
words.second: Greets again
  not replaced
access.messenger: Sends messages to staff
  not replaced
";
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

#[sqlx::test]
async fn the_log_names_what_is_replaced(db: PgPool) {
    let copy = Copy::start(&url(&db), "services", &[]);
    copy.wait_until_ready();
    let log = copy.log();
    let lines = |level: &str| {
        let lines = log.lines().filter(|line| line.contains(level));
        lines
            .filter(|line| line.contains("service"))
            .collect::<Vec<_>>()
    };
    let (infos, warnings) = (lines("INFO"), lines("WARN"));
    assert_eq!((infos.len(), warnings.len()), (2, 1), "{log}");
    assert!(
        infos.iter().all(|line| line.contains("\"casual\"")),
        "{log}"
    );
    assert!(
        infos[0].contains("\"words.old\"") && infos[1].contains("\"words.greeter\""),
        "{log}"
    );
    for part in ["\"casual\"", "\"words.old\"", "\"words.greeter\""] {
        assert!(warnings[0].contains(part), "{log}");
    }
}

#[sqlx::test]
async fn two_replacements_end_the_start_with_code_2(db: PgPool) {
    let mut copy = Copy::start(&url(&db), "two replacements", &[]);
    assert_eq!(copy.exit_code(), 2);
    let log = copy.log();
    for part in ["\"words.greeter\"", "casual", "formal"] {
        assert!(log.contains(part), "{log}");
    }
    let schemas = "SELECT count(*) FROM pg_namespace WHERE nspname = 'kernel'";
    let count: i64 = sqlx::query_scalar(schemas).fetch_one(&db).await.unwrap();
    assert_eq!(count, 0);
}
