//! What an operator sees of hooks. Needs PostgreSQL, see `DATABASE_URL`.

mod support;

use std::process::Command;

use sqlx::postgres::PgPool;
use support::{Copy, url};

#[test]
fn the_list_needs_no_database() {
    let output = Command::new(env!("CARGO_BIN_EXE_start-tests"))
        .arg("hooks")
        .env("TEST_PROJECT", "hooks")
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert!(output.status.success());
    let expected = "\
first.old_save (check): Before a note is saved
  will end, use first.save
  1. late
first.save (check): Before a note is saved
  1. late
  2. a_last
access.sign_in_steps (adjustment): Steps after the password of a staff member
  no hooks
access.before_sign_in (check): Before a staff member is signed in
  no hooks
access.before_password (check): Before a new password of a staff member is saved
  no hooks
";
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

#[sqlx::test]
async fn a_hook_at_a_place_that_will_end_gives_a_warning(db: PgPool) {
    let copy = Copy::start(&url(&db), "hooks", &[]);
    copy.wait_until_ready();
    let log = copy.log();
    let is_about_hooks = |line: &&str| line.contains("WARN") && line.contains("::hooks");
    let warnings: Vec<_> = log.lines().filter(is_about_hooks).collect();
    assert_eq!(warnings.len(), 1, "{log}");
    for part in ["\"late\"", "\"first.old_save\"", "\"first.save\""] {
        assert!(warnings[0].contains(part), "{log}");
    }
}

#[sqlx::test]
async fn a_hook_at_an_unknown_place_ends_the_start_with_code_2(db: PgPool) {
    let mut copy = Copy::start(&url(&db), "unknown place", &[]);
    assert_eq!(copy.exit_code(), 2);
    let log = copy.log();
    assert!(
        log.contains("\"lost\"") && log.contains("\"first.save\""),
        "{log}"
    );
    let schemas = "SELECT count(*) FROM pg_namespace WHERE nspname IN ('first', 'kernel')";
    let count: i64 = sqlx::query_scalar(schemas).fetch_one(&db).await.unwrap();
    assert_eq!(count, 0);
}
