//! A project whose modules are chosen by the environment variable `TEST_PROJECT`. With the value
//! `command` or `command once`, it runs one slow command instead, and with `audit` it runs commands until
//! it is killed.

use std::io::Write;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use access::AccessControl;
use access::api::{AddStaff, MANAGE};
use audit::Audit;
use ecomminux_kernel::access::{Access, Caller, Permission};
use ecomminux_kernel::api::{Endpoint, Method, Read};
use ecomminux_kernel::cache::Answer;
use ecomminux_kernel::change::{Change, Follow, Follower};
use ecomminux_kernel::command::{Command, CommandError, Database, RetryKey, Tx};
use ecomminux_kernel::file::{Accept, FileKind, FileType, MB};
use ecomminux_kernel::hook::{CheckPlace, Checking, Hook, Place};
use ecomminux_kernel::job::{Job, JobKind, Work};
use ecomminux_kernel::log::OwnLog;
use ecomminux_kernel::own_log;
use ecomminux_kernel::report::{Report, Reporter, Sending};
use ecomminux_kernel::service::{Offer, Replacement, Service};
use ecomminux_kernel::{Migrator, Module, Registry};
use schemars::JsonSchema;
use sqlx::migrate::{Migration, MigrationType};
use sqlx::postgres::PgConnectOptions;
use sqlx::{AssertSqlSafe, SqlSafeStr};

struct Sample {
    name: &'static str,
    needs: &'static [&'static str],
    sql: &'static str,
    endpoints: fn() -> Vec<Endpoint>,
    places: fn() -> Vec<Place>,
}

const SAVE: CheckPlace<Note> = CheckPlace::new("first.save", "Before a note is saved");
const OLD: CheckPlace<Note> =
    CheckPlace::new("first.old_save", "Before a note is saved").replaced_by("first.save");

/// Joins in at the places of the module `first`.
struct Joins {
    name: &'static str,
    hooks: fn() -> Vec<Hook>,
}

impl Module for Joins {
    fn name(&self) -> &'static str {
        self.name
    }
    fn hooks(&self) -> Vec<Hook> {
        (self.hooks)()
    }
}

async fn allow(_: Checking<'_, Note>) -> Result<(), CommandError> {
    Ok(())
}

impl Module for Sample {
    fn name(&self) -> &'static str {
        self.name
    }
    fn needs(&self) -> &'static [&'static str] {
        self.needs
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        (self.endpoints)()
    }
    fn places(&self) -> Vec<Place> {
        (self.places)()
    }
    fn migrations(&self) -> Option<Migrator> {
        let sql = AssertSqlSafe(self.sql).into_sql_str();
        let change = Migration::new(1, "test".into(), MigrationType::Simple, sql, false);
        Some(Migrator::with_migrations(vec![change]))
    }
}

trait Greeter: Send + Sync {}

struct Greeting;

impl Greeter for Greeting {}

const GREETER: Service<dyn Greeter> = Service::new("words.greeter", "Greets a customer");
const SECOND: Service<dyn Greeter> = Service::new("words.second", "Greets again");
const OLD_GREETER: Service<dyn Greeter> =
    Service::new("words.old", "Greets as before").replaced_by("words.greeter");

/// Offers services.
struct Words;

impl Module for Words {
    fn name(&self) -> &'static str {
        "words"
    }
    fn services(&self) -> Vec<Offer> {
        let services = [OLD_GREETER, GREETER, SECOND];
        services.map(|one| one.offer(Arc::new(Greeting))).into()
    }
}

/// Replaces services of the module `words`.
struct Replaces {
    name: &'static str,
    services: &'static [Service<dyn Greeter>],
}

impl Module for Replaces {
    fn name(&self) -> &'static str {
        self.name
    }
    fn replacements(&self) -> Vec<Replacement> {
        let services = self.services.iter();
        services
            .map(|one| one.replace(Arc::new(Greeting)))
            .collect()
    }
}

const EDIT: Permission = Permission::new("pictures.edit", "Edit pictures");
const PICTURE: FileKind = FileKind::new("pictures.picture", &EDIT, &[FileType::Any], 100 * MB);

/// Accepts files.
struct Pictures;

impl Module for Pictures {
    fn name(&self) -> &'static str {
        "pictures"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[EDIT]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        vec![
            Endpoint::command::<Hang>(Method::Post, "/hang", "Is only for tests"),
            Endpoint::command::<TakeDown>(Method::Post, "/take-down", "Is only for tests"),
        ]
    }
    fn file_kinds(&self) -> Vec<Accept> {
        vec![Accept::public(PICTURE)]
    }
}

#[derive(serde::Serialize, serde::Deserialize, JsonSchema)]
struct Hang {
    picture: i64,
}

impl Command for Hang {
    const NAME: &'static str = "pictures.hang";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = String;

    async fn run(&self, tx: &mut Tx) -> Result<String, CommandError> {
        let file = tx.use_file(&PICTURE, "picture", self.picture).await?;
        tx.record("pictures.picture", self.picture, "hung");
        Ok(file.address)
    }
}

#[derive(serde::Serialize, serde::Deserialize, JsonSchema)]
struct TakeDown {
    picture: i64,
}

impl Command for TakeDown {
    const NAME: &'static str = "pictures.take_down";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.release_file(&PICTURE, self.picture).await?;
        tx.record("pictures.picture", self.picture, "taken_down");
        Ok(())
    }
}

/// Each new item gets a result from a job, and a copy from a follower.
struct Background;

impl Module for Background {
    fn name(&self) -> &'static str {
        "background"
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        vec![Endpoint::command::<AddItem>(
            Method::Post,
            "/items",
            "Is only for tests",
        )]
    }
    fn jobs(&self) -> Vec<JobKind> {
        vec![JobKind::of::<MakeResult>()]
    }
    fn followers(&self) -> Vec<Follower> {
        vec![Follower::of::<Copies>()]
    }
    fn migrations(&self) -> Option<Migrator> {
        // Nothing stops a job from saving the same result twice.
        let sql =
            "CREATE TABLE item (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text);
            CREATE TABLE result (item bigint);
            CREATE TABLE copy (id bigint PRIMARY KEY, name text)";
        let sql = AssertSqlSafe(sql).into_sql_str();
        let change = Migration::new(1, "test".into(), MigrationType::Simple, sql, false);
        Some(Migrator::with_migrations(vec![change]))
    }
}

#[derive(serde::Serialize, serde::Deserialize, JsonSchema)]
struct AddItem {
    name: String,
}

impl Command for AddItem {
    const NAME: &'static str = "background.add_item";
    const ACCESS: Access = Access::Public;
    type Output = i64;

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let sql = "INSERT INTO background.item (name) VALUES ($1) RETURNING id";
        let item = sqlx::query_scalar(sql)
            .bind(&self.name)
            .fetch_one(tx.db())
            .await?;
        tx.add_job(&MakeResult { item }).await?;
        tx.record("background.item", item, "added");
        if self.name == "refused" {
            return Err(CommandError::Conflict("on purpose"));
        }
        Ok(item)
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct MakeResult {
    item: i64,
}

impl Job for MakeResult {
    const NAME: &'static str = "background.make_result";

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        tokio::time::sleep(Duration::from_millis(20)).await;
        let sql = "SELECT name FROM background.item WHERE id = $1";
        let name: String = sqlx::query_scalar(sql)
            .bind(self.item)
            .fetch_one(work.database().read())
            .await?;
        if name == "wrong" {
            return Err(CommandError::NotFound("photo"));
        }
        work.finish_with(&SaveResult { item: self.item }).await
    }
}

struct SaveResult {
    item: i64,
}

impl Command for SaveResult {
    const NAME: &'static str = "background.save_result";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        sqlx::query("INSERT INTO background.result VALUES ($1)")
            .bind(self.item)
            .execute(tx.db())
            .await?;
        tx.nothing_to_record();
        Ok(())
    }
}

struct Copies;

impl Follow for Copies {
    const NAME: &'static str = "background.copies";
    const KINDS: &'static [&'static str] = &["background.item"];
    type Update = CopyItems;

    fn update(changes: &[Change]) -> CopyItems {
        CopyItems(changes.iter().map(|change| change.record_id).collect())
    }
    async fn build(database: &Database) -> Result<(), CommandError> {
        let ids = sqlx::query_scalar("SELECT id FROM background.item")
            .fetch_all(database.read())
            .await?;
        let caller = Caller::system("background.copies");
        database.execute(&caller, &CopyItems(ids)).await
    }
}

struct CopyItems(Vec<i64>);

impl Command for CopyItems {
    const NAME: &'static str = "background.copy_items";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        sqlx::query(
            "INSERT INTO background.copy SELECT id, name FROM background.item WHERE id = ANY ($1)
             ON CONFLICT (id) DO UPDATE SET name = excluded.name",
        )
        .bind(&self.0)
        .execute(tx.db())
        .await?;
        tx.nothing_to_record();
        Ok(())
    }
}

/// Shows a text, and keeps the answer.
struct Board;

impl Module for Board {
    fn name(&self) -> &'static str {
        "board"
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        vec![Endpoint::read(
            "/text",
            "Is only for tests",
            Access::Public,
            board_text,
        )]
    }
    fn migrations(&self) -> Option<Migrator> {
        let sql = "CREATE TABLE board (text text); INSERT INTO board VALUES ('old')";
        let sql = AssertSqlSafe(sql).into_sql_str();
        let change = Migration::new(1, "test".into(), MigrationType::Simple, sql, false);
        Some(Migrator::with_migrations(vec![change]))
    }
}

/// Its reads go wrong, and it writes reports into the file `TEST_REPORTS`.
struct Trouble;

impl Module for Trouble {
    fn name(&self) -> &'static str {
        "trouble"
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        vec![
            Endpoint::read("/error", "Is only for tests", Access::Public, broken),
            Endpoint::read("/panic", "Is only for tests", Access::Public, panics),
            Endpoint::read(
                "/own-log",
                "Is only for tests",
                Access::Public,
                writes_own_log,
            ),
        ]
    }
    fn reporter(&self) -> Option<Arc<dyn Reporter>> {
        Some(Arc::new(Self))
    }
}

async fn broken(_: Read<NoInput>) -> Result<(), CommandError> {
    tracing::warn!(customer = "Anna Private", tries = 2, "this will not work");
    Err(CommandError::internal("the machine is broken"))
}

#[derive(serde::Deserialize, JsonSchema)]
struct LogName {
    log: String,
}

async fn writes_own_log(read: Read<LogName>) -> Result<(), CommandError> {
    let log =
        OwnLog::new(read.input.log).map_err(|error| CommandError::internal(error.to_string()))?;
    own_log!(log, INFO, lines = 3, "the price list was loaded");
    own_log!(
        log,
        WARN,
        supplier = "Anna Private",
        "the price list is old"
    );
    Ok(())
}

async fn panics(_: Read<NoInput>) -> Result<(), CommandError> {
    panic!("Anna Private\nwas here")
}

impl Reporter for Trouble {
    fn send<'a>(&'a self, reports: &'a [Report]) -> Sending<'a> {
        Box::pin(async move {
            tracing::error!("the reporter has a problem");
            let task = tokio::spawn(async { tracing::error!("its task has a problem") });
            task.await.map_err(|error| error.to_string())?;
            let path = std::env::var("TEST_REPORTS").map_err(|error| error.to_string())?;
            let mut options = std::fs::OpenOptions::new();
            options.create(true).append(true);
            let mut file = options.open(path).map_err(|error| error.to_string())?;
            for report in reports {
                let request = report.request.as_deref().unwrap_or("-");
                let message = report.message.as_deref().unwrap_or("-");
                let Report {
                    source,
                    count,
                    fields,
                    level,
                    ..
                } = report;
                writeln!(
                    file,
                    "{level:?} {count} {request} {source} {message} {fields:?}"
                )
                .map_err(|error| error.to_string())?;
            }
            Ok(())
        })
    }
}

#[derive(serde::Deserialize, JsonSchema)]
struct NoInput {}

async fn board_text(read: Read<NoInput>) -> Result<String, CommandError> {
    let body = read.database.cached("board", || async {
        let text: String = sqlx::query_scalar("SELECT text FROM board.board")
            .fetch_one(read.database.read())
            .await?;
        Ok(Answer {
            body: text.into_bytes(),
            tags: vec!["board.board:1".to_owned()],
            good_for: None,
        })
    });
    Ok(String::from_utf8_lossy(&body.await?).into_owned())
}

/// Makes one change, waits, and makes another.
#[derive(serde::Serialize)]
struct TwoChanges;

impl Command for TwoChanges {
    const NAME: &'static str = "test.two_changes";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        for wait in [2, 0] {
            sqlx::raw_sql("INSERT INTO change DEFAULT VALUES")
                .execute(tx.db())
                .await?;
            tokio::time::sleep(Duration::from_secs(wait)).await;
        }
        tx.nothing_to_record();
        Ok(())
    }
}

/// Adds a row, and then fails if it must.
#[derive(serde::Serialize)]
struct Make {
    fail: bool,
}

impl Command for Make {
    const NAME: &'static str = "test.make";
    const ACCESS: Access = Access::Public;
    type Output = i64;

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let id = sqlx::query_scalar("INSERT INTO made DEFAULT VALUES RETURNING id")
            .fetch_one(tx.db())
            .await?;
        tx.record("test.made", id, "made");
        if self.fail {
            return Err(CommandError::Conflict("on purpose"));
        }
        Ok(id)
    }
}

/// Saves a text. Nothing stops it from saving the same one twice.
#[derive(serde::Serialize, serde::Deserialize, JsonSchema)]
struct Note {
    text: String,
    wait_ms: u32,
}

impl Command for Note {
    const NAME: &'static str = "first.note";
    const ACCESS: Access = Access::Public;
    type Output = i64;

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let sql = "INSERT INTO first.note (text) VALUES ($1) RETURNING id";
        let id = sqlx::query_scalar(sql)
            .bind(&self.text)
            .fetch_one(tx.db())
            .await?;
        tokio::time::sleep(Duration::from_millis(self.wait_ms.into())).await;
        tx.record("first.note", id, "created");
        Ok(id)
    }
}

struct Manage;

impl Command for Manage {
    const NAME: &'static str = "test.manage";
    const ACCESS: Access = Access::Needs(&MANAGE);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        Ok(())
    }
}

/// Runs commands that are saved, fail, repeat or are refused, until the program is killed.
fn run_commands() -> ExitCode {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let result: Result<(), CommandError> = runtime.block_on(async {
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
        let options: PgConnectOptions = url.parse().expect("a valid DATABASE_URL");
        let database = Database::new(
            options.application_name("audit test"),
            &Registry::new(vec![Box::new(AccessControl), Box::new(Audit)])
                .expect("a list with two modules"),
        );
        let name = "Anna".to_owned();
        let staff = AddStaff { name };
        let id = database.execute(&Caller::system("test"), &staff).await?;
        let caller = Caller::staff(id);
        for round in 0.. {
            let key = RetryKey::new(format!("round {round}"))?;
            for _ in 0..2 {
                let good = Make { fail: false };
                database.execute_once(&caller, &key, &good).await?;
            }
            let _ = database.execute(&caller, &Make { fail: true }).await;
            let _ = database.execute(&caller, &Manage).await;
        }
        Ok(())
    });
    ExitCode::from(u8::from(result.is_err()))
}

/// With `once`, the command has a retry key that is always the same.
fn run_command(once: bool) -> ExitCode {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let result = runtime.block_on(async {
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
        let database = Database::new(
            url.parse().expect("a valid DATABASE_URL"),
            &Registry::new(vec![Box::new(AccessControl), Box::new(Audit)])
                .expect("a list with one module"),
        );
        let caller = Caller::system("test");
        if once {
            let key = RetryKey::new("always the same")?;
            database.execute_once(&caller, &key, &TwoChanges).await?;
            return Ok(());
        }
        database.execute(&caller, &TwoChanges).await
    });
    ExitCode::from(u8::from(result.is_err()))
}

fn main() -> ExitCode {
    match std::env::var("TEST_PROJECT").as_deref() {
        Ok("command") => return run_command(false),
        Ok("command once") => return run_command(true),
        Ok("audit") => return run_commands(),
        _ => {}
    }
    let first = |sql| Sample {
        name: "first",
        needs: &[],
        sql,
        endpoints: Vec::new,
        places: Vec::new,
    };
    let second = Sample {
        name: "second",
        needs: &["first"],
        sql: "CREATE TABLE item (id bigint); INSERT INTO item SELECT id FROM first.item;",
        endpoints: Vec::new,
        places: Vec::new,
    };
    let fast = "CREATE TABLE item (id bigint); INSERT INTO item VALUES (1);";
    // Same text and checksum at every start. It is slow only while the table `slow` exists.
    let slow = "CREATE TABLE item (id bigint); INSERT INTO item VALUES (1);
        SELECT pg_sleep(CASE WHEN to_regclass('public.slow') IS NULL THEN 0 ELSE 3 END);";
    let modules = match std::env::var("TEST_PROJECT").as_deref() {
        Ok("missing") => vec![second],
        Ok("failing") => vec![first("CREATE TABLE item (id bigint); SELECT 1 / 0;")],
        Ok("http") => vec![Sample {
            endpoints: || {
                vec![Endpoint::command::<Note>(
                    Method::Post,
                    "/notes",
                    "Is only for tests",
                )]
            },
            ..first("CREATE TABLE note (id bigint GENERATED ALWAYS AS IDENTITY, text text)")
        }],
        Ok("same address") => vec![Sample {
            endpoints: || {
                let note =
                    || Endpoint::command::<Note>(Method::Post, "/notes", "Is only for tests");
                vec![note(), note()]
            },
            ..first(fast)
        }],
        Ok("slow") => vec![second, first(slow)],
        _ => vec![second, first(fast)],
    };
    let mut modules: Vec<Box<dyn Module>> = modules.into_iter().map(|m| Box::new(m) as _).collect();
    match std::env::var("TEST_PROJECT").as_deref() {
        Ok("hooks") => {
            let places = || vec![OLD.into(), SAVE.into()];
            modules = vec![
                Box::new(Joins {
                    name: "late",
                    hooks: || vec![Hook::check(&SAVE, allow), Hook::check(&OLD, allow)],
                }),
                Box::new(Sample {
                    places,
                    ..first(fast)
                }),
                Box::new(Joins {
                    name: "a_last",
                    hooks: || vec![Hook::check(&SAVE, allow)],
                }),
            ];
        }
        Ok(project @ ("services" | "two replacements")) => {
            let (name, services) = ("casual", &[GREETER, OLD_GREETER][..]);
            modules = vec![Box::new(Replaces { name, services }), Box::new(Words)];
            if project == "two replacements" {
                let (name, services) = ("formal", &[GREETER][..]);
                modules.push(Box::new(Replaces { name, services }));
            }
        }
        Ok("files") => modules = vec![Box::new(Pictures)],
        Ok("record") => modules.push(Box::new(Audit)),
        Ok("trouble") => modules = vec![Box::new(Trouble)],
        Ok("schedule") => modules = vec![Box::new(Audit), Box::new(schedule::Schedules)],
        Ok("board") => modules = vec![Box::new(Board)],
        Ok("background") => modules = vec![Box::new(Audit), Box::new(Background)],
        Ok("catalog") => modules = vec![Box::new(catalog::Catalog)],
        Ok("unknown place") => modules.push(Box::new(Joins {
            name: "lost",
            hooks: || vec![Hook::check(&SAVE, allow)],
        })),
        _ => {}
    }
    modules.push(Box::new(AccessControl));
    ecomminux_cli::run(modules)
}
