//! Starts the test project as a real program. Needs PostgreSQL, see `DATABASE_URL`.

mod support;

use access::AccessControl;
use std::io::{Read, Write as _};
use std::net::TcpStream;
use std::process::Command;
use std::time::Duration;

use access::api::{AddStaff, GiveRole};
use ecomminux_kernel::Registry;
use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{self, CommandError, Database, Tx};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use sqlx::{AssertSqlSafe, Connection, PgConnection};
use support::{Copy, get, url, wait_for};

async fn number(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

const SCHEMAS: &str = "SELECT count(*) FROM pg_namespace WHERE nspname IN ('first', 'second')";

#[sqlx::test]
async fn each_role_reports_itself_and_does_only_its_work(db: PgPool) {
    for (role, public) in [("server", true), ("worker", false), ("all", true)] {
        let copy = Copy::start(&url(&db), "", &["--role", role]);
        copy.wait_until_ready();
        let ops = copy.port("operator");
        assert_eq!(get(ops, "/live").0, 200);
        let cache = public
            .then(|| json!({ "works": true, "answers": 0, "megabytes": 0, "found": 0, "made": 0 }));
        let status = wait_for("the cache", || {
            let status: Value = serde_json::from_str(&get(ops, "/status").1).unwrap();
            (status["cache"]["works"] != json!(false)).then_some(status)
        });
        let expected = json!({
            "role": role,
            "ready": true,
            "database": "ok",
            "modules": [
                { "name": "first", "state": "ready" },
                { "name": "second", "state": "ready" },
                { "name": "access", "state": "ready" },
            ],
            "readers": [],
            "jobs": [{
                "kind": "access.send_code", "listed": true, "waiting": 0, "running": 0,
                "given_up": 0, "oldest_seconds": null,
            }],
            "indexes": [],
            "cache": cache,
            "limits": public.then(|| json!({ "senders": 0, "refused": 0 })),
        });
        assert_eq!(status, expected);
        assert_eq!(copy.log().contains("public address open"), public, "{role}");
        if public {
            assert_eq!(get(copy.port("public"), "/status").0, 404);
        }
    }
}

fn get_as(port: u16, sender: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let head = "GET /v1/unknown HTTP/1.1\r\nHost: x\r\nConnection: close";
    write!(stream, "{head}\r\nX-Forwarded-For: {sender}\r\n\r\n").unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer[9..12].to_owned()
}

#[sqlx::test]
async fn a_sender_has_a_limit(db: PgPool) {
    let start = |flags: &[&str]| {
        let copy = Copy::start(&url(&db), "", flags);
        copy.wait_until_ready();
        copy
    };
    // 1 in 10 seconds, so the time of the test does not matter.
    let low = "--requests-per-minute=6";
    let copy = start(&[low]);
    let port = copy.port("public");
    let answers = ["1.1.1.1", "1.1.1.1", "2.2.2.2"].map(|sender| get_as(port, sender));
    assert_eq!(answers, ["404", "429", "404"]);
    let status = get(copy.port("operator"), "/status").1;
    let status: Value = serde_json::from_str(&status).unwrap();
    assert_eq!(status["limits"], json!({ "senders": 2, "refused": 1 }));

    // Without a proxy, nobody is believed.
    let copy = start(&[low, "--proxies="]);
    let port = copy.port("public");
    let answers = ["1.1.1.1", "2.2.2.2"].map(|sender| get_as(port, sender));
    assert_eq!(answers, ["404", "429"]);
    // The line can come after the answers.
    wait_for("the warning", || {
        copy.log()
            .contains("not in ECOMMINUX_PROXIES")
            .then_some(())
    });
    let warnings = copy.log().matches("not in ECOMMINUX_PROXIES").count();
    assert_eq!(warnings, 1);

    let mut wrong = Copy::start(&url(&db), "", &["--proxies=10.0.0.0/8,proxy"]);
    assert_eq!(wrong.exit_code(), 2);
    assert!(wrong.log().contains("\"proxy\" is not an IP address"));
}

struct Write;

impl command::Command for Write {
    const NAME: &'static str = "board.write";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        sqlx::query("UPDATE board.board SET text = 'new'")
            .execute(tx.db())
            .await?;
        tx.clear("board.board:1");
        tx.nothing_to_record();
        Ok(())
    }
}

#[sqlx::test]
async fn an_answer_is_kept_until_another_program_clears_it(db: PgPool) {
    let start = |flags| Copy::start(&url(&db), "board", flags);
    let copies = [start(&[]), start(&[]), start(&["--cache-mb", "0"])];
    let cache = |copy: &Copy| {
        let status = get(copy.port("operator"), "/status").1;
        serde_json::from_str::<Value>(&status).unwrap()["cache"].clone()
    };
    for copy in &copies {
        copy.wait_until_ready();
        wait_for("the cache", || {
            (cache(copy)["works"] != json!(false)).then_some(())
        });
    }
    let texts = || {
        copies
            .each_ref()
            .map(|copy| get(copy.port("public"), "/v1/board/text"))
    };
    let all = |text: &str| [(); 3].map(|()| (200, format!("\"{text}\"")));
    for _ in 0..3 {
        assert_eq!(texts(), all("old"));
    }
    for copy in &copies[..2] {
        let cache = cache(copy);
        assert_eq!([&cache["found"], &cache["made"]], [2, 1]);
    }
    assert_eq!(cache(&copies[2]), Value::Null);
    let database = Database::new(
        (*db.connect_options()).clone(),
        &Registry::new(Vec::new()).unwrap(),
    );
    let caller = Caller::system("test");
    database.execute(&caller, &Write).await.unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(texts(), all("new"));
}

#[cfg(unix)]
#[sqlx::test]
async fn both_stop_signals_end_with_code_0(db: PgPool) {
    for signal in ["-TERM", "-INT"] {
        let mut copy = Copy::start(&url(&db), "", &[]);
        copy.wait_until_ready();
        copy.signal(signal);
        assert_eq!(copy.exit_code(), 0, "{signal}");
    }
}

#[sqlx::test]
async fn a_mistake_in_the_list_ends_with_code_2_and_no_changes(db: PgPool) {
    let mut copy = Copy::start(&url(&db), "missing", &[]);
    assert_eq!(copy.exit_code(), 2);
    let log = copy.log();
    assert!(
        log.contains("module \"second\" needs module \"first\""),
        "{log}"
    );
    assert_eq!(number(&db, SCHEMAS).await, 0);
}

#[sqlx::test]
async fn a_failed_change_ends_with_code_1(db: PgPool) {
    let mut copy = Copy::start(&url(&db), "failing", &[]);
    assert_eq!(copy.exit_code(), 1);
    let log = copy.log();
    assert!(
        log.contains("module \"first\", storage change 1 failed"),
        "{log}"
    );
}

#[sqlx::test]
async fn five_real_copies_start_together(db: PgPool) {
    for round in 0..10 {
        let copies: Vec<_> = (0..5).map(|_| Copy::start(&url(&db), "", &[])).collect();
        copies.iter().for_each(Copy::wait_until_ready);
        let rows = "SELECT (SELECT count(*) FROM first.item) * 10
            + (SELECT count(*) FROM second.item)";
        assert_eq!(number(&db, rows).await, 11, "round {round}");
        drop(copies);
        sqlx::raw_sql("DROP SCHEMA first CASCADE; DROP SCHEMA second CASCADE")
            .execute(&db)
            .await
            .unwrap();
    }
}

#[sqlx::test]
async fn a_start_killed_during_a_change_can_be_repeated(db: PgPool) {
    sqlx::raw_sql("CREATE TABLE public.slow ()")
        .execute(&db)
        .await
        .unwrap();
    let mut copy = Copy::start(&url(&db), "slow", &[]);
    let ops = copy.port("operator");
    let sleeping = "SELECT count(*) FROM pg_stat_activity
        WHERE datname = current_database() AND wait_event = 'PgSleep'";
    while number(&db, sleeping).await == 0 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // Alive, but not ready, and the status shows where it is.
    assert_eq!(get(ops, "/live").0, 200);
    assert_eq!(get(ops, "/ready").0, 503);
    assert!(get(ops, "/status").1.contains("\"setting_up\""));
    copy.process.kill().unwrap();
    copy.process.wait().unwrap();

    sqlx::raw_sql("DROP TABLE public.slow")
        .execute(&db)
        .await
        .unwrap();
    let copy = Copy::start(&url(&db), "slow", &[]);
    copy.wait_until_ready();
    assert_eq!(number(&db, "SELECT count(*) FROM first.item").await, 1);
}

#[sqlx::test]
async fn a_lost_database_shows_as_not_ready_until_it_returns(db: PgPool) {
    let copy = Copy::start(&url(&db), "", &[]);
    copy.wait_until_ready();
    let ops = copy.port("operator");

    let name = db.connect_options().get_database().unwrap().to_owned();
    let server = std::env::var("DATABASE_URL").unwrap();
    let mut server = PgConnection::connect(&server).await.unwrap();
    let allow =
        |yes: bool| AssertSqlSafe(format!("ALTER DATABASE \"{name}\" ALLOW_CONNECTIONS {yes}"));
    sqlx::query(allow(false))
        .execute(&mut server)
        .await
        .unwrap();
    sqlx::query("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = $1")
        .bind(&name)
        .execute(&mut server)
        .await
        .unwrap();
    wait_for("503", || (get(ops, "/ready").0 == 503).then_some(()));
    assert!(get(ops, "/status").1.contains("\"unavailable\""));
    assert_eq!(get(ops, "/live").0, 200);

    sqlx::query(allow(true)).execute(&mut server).await.unwrap();
    wait_for("200", || (get(ops, "/ready").0 == 200).then_some(()));
}

#[test]
fn no_database_at_start_ends_with_code_1_and_hides_the_password() {
    // Port 1 is closed.
    let url = "postgres://someone:TopSecret@127.0.0.1:1/shop";
    let mut copy = Copy::start(url, "", &["--database-wait=2"]);
    assert_eq!(get(copy.port("operator"), "/ready").0, 503);
    assert_eq!(copy.exit_code(), 1);
    let log = copy.log();
    assert!(
        log.contains("the database did not answer within 2 seconds"),
        "{log}"
    );
    assert!(!log.contains("TopSecret"), "{log}");
}

#[test]
fn a_wrong_address_ends_with_code_2_and_hides_the_password() {
    for url in [
        "TopSecret",
        "mysql://a:TopSecret@h/x",
        "postgres://a:TopSecret@h:port/x",
    ] {
        let mut copy = Copy::start(url, "", &[]);
        assert_eq!(copy.exit_code(), 2);
        let log = copy.log();
        assert!(
            log.contains("DATABASE_URL") && !log.contains("TopSecret"),
            "{log}"
        );
    }
    let help = Command::new(env!("CARGO_BIN_EXE_start-tests"))
        .args(["run", "--help"])
        .env("DATABASE_URL", "postgres://a:TopSecret@h/x")
        .output()
        .unwrap();
    assert!(
        !String::from_utf8(help.stdout)
            .unwrap()
            .contains("TopSecret")
    );
}

#[sqlx::test]
async fn an_operator_can_add_the_first_owner(db: PgPool) {
    let add = |name: &str| {
        Command::new(env!("CARGO_BIN_EXE_start-tests"))
            .args(["add-owner", "--name", name, "--email"])
            .arg(format!("{}@example.com", name.trim().to_lowercase()))
            .env("DATABASE_URL", url(&db))
            .output()
            .unwrap()
    };
    // The database is empty, so this also sets up the storage.
    let anna = add("Anna");
    assert!(anna.status.success(), "{anna:?}");
    // The output is only the ID and the code, so that a script can use it.
    let out = String::from_utf8(anna.stdout).unwrap();
    let [id, code] = out.lines().collect::<Vec<_>>()[..] else {
        panic!("{out}")
    };
    let id: i64 = id.parse().unwrap();
    assert_eq!(code.len(), 64);

    let database = Database::new(
        (*db.connect_options()).clone(),
        &Registry::new(vec![Box::new(AccessControl)]).unwrap(),
    );
    let anna = Caller::staff(id);
    let staff = AddStaff {
        name: "Bo".to_owned(),
    };
    let bo = database.execute(&anna, &staff).await.unwrap();
    let role = sqlx::query_scalar("SELECT id FROM access.role WHERE owner")
        .fetch_one(&db)
        .await
        .unwrap();
    let give = GiveRole { caller: bo, role };
    database.execute(&anna, &give).await.unwrap();

    // Later, it helps a shop that has lost its owner.
    assert!(add("Chi").status.success());
    let wrong = add(" ");
    assert_eq!(wrong.status.code(), Some(1));
    let message = String::from_utf8(wrong.stderr).unwrap();
    assert!(message.contains("name: Enter 1 to 100"), "{message}");
}

/// Emails do not work, and the only owner has lost the password.
#[sqlx::test]
async fn an_operator_can_give_a_new_code(db: PgPool) {
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_start-tests"))
            .args(args)
            .env("DATABASE_URL", url(&db))
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (
            output.status.code(),
            text(output.stdout),
            text(output.stderr),
        )
    };
    let email = "anna@example.com";
    let (_, first, _) = run(&["add-owner", "--name", "Anna", "--email", email]);
    let id = first.lines().next().unwrap();
    let mut codes = vec![first.lines().nth(1).unwrap().to_owned()];
    for args in [
        &["staff-code", "--email", " Anna@example.com"][..],
        &["staff-code", "--id", id],
        &["staff-code", "--id", id, "--email", "new@example.com"],
    ] {
        let (status, code, error) = run(args);
        assert_eq!(status, Some(0), "{error}");
        assert!(!error.contains(code.trim()), "the code is in the log");
        codes.push(code.trim().to_owned());
    }
    // The last one also changed the address, so the codes before do not count any more.
    let left: Vec<Vec<u8>> = sqlx::query_scalar("SELECT fingerprint FROM access.code")
        .fetch_all(&db)
        .await
        .unwrap();
    let last = ecomminux_kernel::secret::fingerprint(codes.last().unwrap());
    assert_eq!(left, [last]);
    let saved: String = sqlx::query_scalar("SELECT email FROM access.login")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(saved, "new@example.com");
    for (args, code, message) in [
        (&["staff-code"][..], 1, "Enter the ID or the address"),
        (
            &["staff-code", "--email", email],
            1,
            "staff member not found",
        ),
        (&["staff-code", "--id", "99"], 1, "staff member not found"),
        (&["staff-code", "--id", "x"], 2, "enter a number"),
    ] {
        let (status, _, error) = run(args);
        assert_eq!(status, Some(code), "{error}");
        assert!(error.contains(message), "{error}");
    }
}

#[sqlx::test]
async fn an_operator_can_search_the_audit_record(db: PgPool) {
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_start-tests"))
            .args(args)
            .env("TEST_PROJECT", "record")
            .env("DATABASE_URL", url(&db))
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        let (out, error) = (text(output.stdout), text(output.stderr));
        (output.status.code(), out, error)
    };
    let (_, id, _) = run(&["add-owner", "--name", "Anna", "--email", "a@example.com"]);
    let anna = Caller::staff(id.lines().next().unwrap().parse().unwrap());
    let database = Database::new(
        (*db.connect_options()).clone(),
        &Registry::new(vec![Box::new(AccessControl), Box::new(audit::Audit)]).unwrap(),
    );
    let name = |name: &str| name.to_owned();
    let staff = AddStaff { name: name("Bo") };
    let bo = database.execute(&anna, &staff).await.unwrap();
    let refused = database.execute(&Caller::staff(bo), &staff).await;
    refused.unwrap_err();

    let (code, all, error) = run(&["audit"]);
    assert_eq!(code, Some(0), "{error}");
    let lines: Vec<&str> = all.lines().collect();
    let expected = [
        format!("staff {bo} (Bo)  access.add_staff  not_allowed  needs access.manage"),
        format!("staff 1 (Anna)  access.add_staff  saved  access.caller:{bo} created"),
        "system add_owner  access.add_owner_with_code  saved  access.caller:1 created".to_owned(),
    ];
    assert_eq!(lines.len(), 3, "{all}");
    for (line, end) in lines.iter().zip(&expected) {
        assert!(line.contains(&**end), "{line}");
    }

    // Each option alone, and the numbers of the lines that it shows.
    let bo = bo.to_string();
    let record = format!("access.caller:{bo}");
    let first = lines[0].split("  ").next().unwrap();
    for (option, value, shows) in [
        ("--caller", "system add_owner", &[2][..]),
        ("--staff", &bo, &[0]),
        ("--command", "access.add_staff", &[0, 1]),
        ("--record", &record, &[1]),
        ("--result", "not_allowed", &[0]),
        ("--since", "2026-01-01", &[0, 1, 2]),
        ("--since", "9999-01-01", &[]),
        ("--until", "2026-01-01T10:00:00Z", &[]),
        ("--before", first, &[1, 2]),
        ("--limit", "1", &[0]),
    ] {
        let (code, out, error) = run(&["audit", option, value]);
        assert_eq!(code, Some(0), "{option}: {error}");
        let shown: Vec<&str> = out.lines().collect();
        let expected: Vec<&str> = shows.iter().map(|&n| lines[n]).collect();
        assert_eq!(shown, expected, "{option} {value}");
    }
    for (option, value, code, message) in [
        ("--since", "yesterday", 2, "expected a date"),
        ("--record", "product", 2, "expected a kind and an ID"),
        ("--limit", "101", 1, "limit: Enter 1 to 100"),
        ("--staff", "Bo", 2, "expected a number"),
        ("--before", "x", 2, "expected a number"),
        ("--staf", "3", 2, "unexpected argument"),
    ] {
        let (found, _, error) = run(&["audit", option, value]);
        assert_eq!(found, Some(code), "{error}");
        assert!(error.contains(message), "{error}");
    }
}

#[test]
fn the_help_has_the_commands_of_the_modules() {
    let run = |project: &str, args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_start-tests"))
            .args(args)
            .env("TEST_PROJECT", project)
            .env_remove("DATABASE_URL")
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (
            output.status.code(),
            text(output.stdout),
            text(output.stderr),
        )
    };
    let (_, help, _) = run("record", &["--help"]);
    assert!(
        help.contains("audit") && help.contains("who did what"),
        "{help}"
    );
    assert!(help.contains("add-owner"), "{help}");
    let (code, help, _) = run("record", &["audit", "--help"]);
    assert_eq!(code, Some(0));
    for part in ["--staff", "--limit", "[default: 50]", "--database-url"] {
        assert!(help.contains(part), "{part}: {help}");
    }
    // A project without the module does not have its command.
    let (_, help, _) = run("", &["--help"]);
    assert!(!help.contains("audit"), "{help}");
    assert_eq!(run("", &["audit"]).0, Some(2));
}

/// Nobody should find out only when they need the record.
#[sqlx::test]
async fn a_project_without_a_record_runs_with_a_warning(db: PgPool) {
    for (project, warns) in [("", true), ("record", false)] {
        let copy = Copy::start(&url(&db), project, &[]);
        copy.wait_until_ready();
        assert_eq!(
            copy.log().contains("no module keeps a record"),
            warns,
            "{project}"
        );
    }
}
