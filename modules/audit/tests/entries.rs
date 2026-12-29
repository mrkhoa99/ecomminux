//! The audit record on a real PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "../../../framework/kernel/tests/support/mod.rs"]
mod support;

use access::AccessControl;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use access::api::{
    AddAgent, AddApp, AddOwner, AddRole, AddStaff, CancelKey, CreateKey, EditRole, GiveRole,
    MANAGE, RemoveRole, RenewAgent, SwitchOff, SwitchOn, TakeRole,
};
use audit::Audit;
use audit::api::{Change, Entry, KEEP_ENTRIES, Search, changes_of, entries, remove_old_entries};
use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::change::KEEP_CHANGES;
use ecomminux_kernel::command::{
    Command, CommandError, Database, KEEP_REQUESTS, Problems, RetryKey, Temporary, Tx, Version,
};
use ecomminux_kernel::{Registry, Status, set_up};
use serde::Serialize;
use sqlx::postgres::PgPool;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

use support::proxy;

static TEST: Caller = Caller::system("test");

async fn prepare(db: &PgPool) -> Database {
    let registry = Registry::new(vec![Box::new(AccessControl), Box::new(Audit)]).unwrap();
    set_up(&registry, &db.connect_options(), &Status::new(&registry))
        .await
        .unwrap();
    sqlx::raw_sql("CREATE TABLE made (id bigint)")
        .execute(db)
        .await
        .unwrap();
    Database::new((*db.connect_options()).clone(), &registry)
}

async fn number(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

async fn all(database: &Database) -> Vec<Entry> {
    find(database, Search::default()).await
}

async fn find(database: &Database, search: Search) -> Vec<Entry> {
    entries(database, &TEST, &search).await.unwrap()
}

async fn newest(database: &Database) -> Entry {
    all(database).await.remove(0)
}

fn change(kind: &str, record_id: i64, action: &str) -> Change {
    Change {
        kind: kind.to_owned(),
        record_id,
        action: action.to_owned(),
    }
}

/// Makes a record, and then ends as told.
#[derive(Serialize)]
struct Make {
    id: i64,
    #[serde(skip)]
    end: End,
}

#[derive(Clone)]
enum End {
    Well,
    Error(CommandError),
    Sql(&'static str),
    /// Only the first attempt ends with the SQL.
    SqlOnce(&'static str, Arc<AtomicBool>),
    Wait,
}

fn make(id: i64) -> Make {
    ending(id, End::Well)
}

fn ending(id: i64, end: End) -> Make {
    Make { id, end }
}

impl Command for Make {
    const NAME: &'static str = "test.make";
    const ACCESS: Access = Access::Public;
    type Output = i64;

    fn validate(&self, problems: &mut Problems) {
        problems.check(self.id >= 0, "id", "too_small", "Enter 0 or more");
    }

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        sqlx::query("INSERT INTO made VALUES ($1)")
            .bind(self.id)
            .execute(tx.db())
            .await?;
        tx.record("test.record", self.id, "made");
        match &self.end {
            End::Well => {}
            End::Error(error) => return Err(error.clone()),
            End::Sql(sql) => {
                sqlx::raw_sql(*sql).execute(tx.db()).await?;
            }
            End::SqlOnce(sql, done) => {
                if !done.swap(true, Ordering::SeqCst) {
                    sqlx::raw_sql(*sql).execute(tx.db()).await?;
                }
            }
            End::Wait => sleep(Duration::from_secs(60)).await,
        }
        Ok(self.id)
    }
}

/// Needs a permission that the callers in these tests do not have.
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

const KILL: &str = "SELECT pg_terminate_backend(pg_backend_pid())";

struct People {
    anna: i64,
    app: i64,
    agent: i64,
    callers: [Caller; 5],
}

async fn people(database: &Database) -> People {
    let name = |name: &str| name.to_owned();
    let staff = AddStaff { name: name("Anna") };
    let anna = database.execute(&TEST, &staff).await.unwrap();
    let app = AddApp {
        name: name("Stock"),
    };
    let app = database.execute(&TEST, &app).await.unwrap();
    let agent = AddAgent {
        name: name("Writer"),
        works_for: anna,
        days: 30,
    };
    let agent = database.execute(&TEST, &agent).await.unwrap();
    let mut signed_in = Vec::new();
    for caller in [app, agent] {
        let key = CreateKey { caller, days: None };
        let key = database.execute(&TEST, &key).await.unwrap();
        signed_in.push(database.caller_of(key.reveal()).await.unwrap());
    }
    let [app_caller, agent_caller] = signed_in.try_into().unwrap();
    People {
        anna,
        app,
        agent,
        callers: [
            Caller::staff(anna),
            app_caller,
            agent_caller,
            TEST.clone(),
            Caller::visitor("v1"),
        ],
    }
}

#[sqlx::test(migrations = false)]
async fn every_caller_and_every_result_has_the_right_entry(db: PgPool) {
    let database = prepare(&db).await;
    let people = people(&database).await;
    let (anna, app, agent) = (people.anna, people.app, people.agent);
    // The text of the caller, its name, and the staff member.
    let who = [
        (format!("staff {anna}"), Some("Anna"), Some(anna)),
        (format!("app {app}"), Some("Stock"), None),
        (format!("agent {agent}"), Some("Writer"), Some(anna)),
        ("system test".to_owned(), None, None),
        ("visitor v1".to_owned(), None, None),
    ];
    let busy = CommandError::Temporary(Temporary::TimeLimit);
    let failures = [
        (-1, End::Well, "invalid_input"),
        (1, End::Error(CommandError::NotFound("thing")), "not_found"),
        (1, End::Error(CommandError::Conflict("no")), "conflict"),
        (1, End::Error(busy), "temporary"),
        (1, End::Sql("SELECT 1 / 0"), "internal"),
    ];
    for (caller, (text, name, staff)) in people.callers.iter().zip(&who) {
        let is_visitor = text.starts_with("visitor");
        let is = |entry: &Entry, command: &str, result: &str, missing: Option<&str>| {
            assert_eq!(entry.caller, *text);
            assert_eq!(entry.caller_name.as_deref(), *name);
            assert_eq!(entry.staff, *staff);
            assert_eq!(entry.staff_name.as_deref(), staff.map(|_| "Anna"));
            assert_eq!(
                (&*entry.command, &*entry.result, entry.missing.as_deref()),
                (command, result, missing)
            );
            let changed = i64::from(result == "saved" && command == "test.make");
            assert_eq!(entry.change_count, changed);
            assert_eq!(entry.changes.len(), usize::try_from(changed).unwrap());
            let age = SystemTime::now().duration_since(entry.ended_at);
            assert!(age.unwrap_or_default() < Duration::from_secs(60));
        };

        let before = all(&database).await.len();
        database.execute(caller, &make(7)).await.unwrap();
        let count = all(&database).await.len();
        if is_visitor {
            assert_eq!(count, before);
        } else {
            assert_eq!(count, before + 1);
            let entry = newest(&database).await;
            is(&entry, "test.make", "saved", None);
            assert_eq!(entry.changes, [change("test.record", 7, "made")]);
        }

        let expect = |added: usize| count + if is_visitor { 0 } else { added };
        for (n, (id, end, kind)) in failures.iter().enumerate() {
            let error = database.execute(caller, &ending(*id, end.clone())).await;
            assert_eq!(error.unwrap_err().kind(), *kind);
            assert_eq!(all(&database).await.len(), expect(n + 1));
            if !is_visitor {
                is(&newest(&database).await, "test.make", kind, None);
            }
        }

        // The system may do everything.
        let manage = database.execute(caller, &Manage).await;
        if text.starts_with("system") {
            is(&newest(&database).await, "test.manage", "saved", None);
        } else {
            assert_eq!(manage.unwrap_err().kind(), "not_allowed");
            assert_eq!(all(&database).await.len(), expect(failures.len() + 1));
            if !is_visitor {
                let missing = Some("access.manage");
                is(
                    &newest(&database).await,
                    "test.manage",
                    "not_allowed",
                    missing,
                );
            }
        }

        // The first answer again, and the same key for something else.
        let key = RetryKey::new("same").unwrap();
        for result in ["saved", "repeated"] {
            database.execute_once(caller, &key, &make(8)).await.unwrap();
            if !is_visitor {
                is(&newest(&database).await, "test.make", result, None);
            }
        }
        let reused = database.execute_once(caller, &key, &make(9)).await;
        assert_eq!(reused.unwrap_err(), CommandError::KeyReused);
        if is_visitor {
            assert_eq!(all(&database).await.len(), count);
        } else {
            is(&newest(&database).await, "test.make", "key_reused", None);
        }
    }
    // Indexes and other modules still hear of the two changes of the visitor, as of those of everybody else.
    let changes = "SELECT count(*) FROM kernel.change WHERE kind = 'test.record'";
    assert_eq!(number(&db, changes).await, 2 * 5);
    let of_visitors = "SELECT (SELECT count(*) FROM audit.entry WHERE caller LIKE 'visitor%')
         + (SELECT count(*) FROM audit.entry_change WHERE entry_id NOT IN (SELECT id FROM audit.entry))";
    assert_eq!(number(&db, of_visitors).await, 0);

    // The caller was known, and is switched off before its next command.
    let switch_off = SwitchOff { caller: anna };
    database.execute(&TEST, &switch_off).await.unwrap();
    let agent = &people.callers[2];
    database.execute(agent, &make(1)).await.unwrap_err();
    let entry = newest(&database).await;
    assert_eq!(
        (&*entry.caller, &*entry.result),
        (&*who[2].0, "unknown_caller")
    );
    assert_eq!(entry.staff_name.as_deref(), Some("Anna"));
}

#[sqlx::test(migrations = false)]
async fn one_entry_has_the_changes_of_all_nested_commands(db: PgPool) {
    struct Outer;
    impl Command for Outer {
        const NAME: &'static str = "test.outer";
        const ACCESS: Access = Access::Public;
        type Output = ();
        async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
            tx.run(&make(1)).await?;
            tx.run(&make(2)).await?;
            tx.record("test.outer", 3, "finished");
            Ok(())
        }
    }
    let database = prepare(&db).await;
    database.execute(&TEST, &Outer).await.unwrap();
    let found = all(&database).await;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].command, "test.outer");
    assert_eq!(
        found[0].changes,
        [
            change("test.record", 1, "made"),
            change("test.record", 2, "made"),
            change("test.outer", 3, "finished"),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_command_with_100000_records_can_be_read_in_parts(db: PgPool) {
    struct Load;
    impl Command for Load {
        const NAME: &'static str = "test.load";
        const ACCESS: Access = Access::Public;
        const LIMIT: Duration = Duration::from_secs(60);
        type Output = ();
        async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
            for id in 1..=100_000 {
                tx.record("test.record", id, "loaded");
            }
            Ok(())
        }
    }
    let database = prepare(&db).await;
    database.execute(&TEST, &Load).await.unwrap();
    let entry = newest(&database).await;
    assert_eq!((entry.changes.len(), entry.change_count), (100, 100_000));
    let mut next = 1;
    for skip in [0, 100, 50_000, 99_950, 100_000] {
        let part = changes_of(&database, &TEST, entry.id, skip).await.unwrap();
        next = skip + 1;
        for found in &part {
            assert_eq!(*found, change("test.record", next, "loaded"));
            next += 1;
        }
    }
    assert_eq!(next, 100_001);
    let part = changes_of(&database, &TEST, entry.id, 0).await.unwrap();
    assert_eq!(part, entry.changes);
    let search = Search {
        record: Some(("test.record".to_owned(), 77_777)),
        ..Search::default()
    };
    assert_eq!(find(&database, search).await, [entry]);
}

#[sqlx::test(migrations = false)]
async fn an_entry_is_true_when_the_connection_is_lost_while_saving(db: PgPool) {
    let direct = prepare(&db).await;
    // The first COMMIT does not reach PostgreSQL. The answer to the second is lost.
    let through = proxy(&db.connect_options(), |commit| Some(commit == 1)).await;
    for (id, result) in [(1, "unknown_result"), (2, "saved")] {
        // A new one each time, so that the entry of the failure needs a new connection too.
        let database = Database::new(
            through.clone(),
            &Registry::new(vec![Box::new(AccessControl), Box::new(Audit)]).unwrap(),
        );
        let error = database.execute(&TEST, &make(id)).await.unwrap_err();
        assert_eq!(error, CommandError::UnknownResult);
        let found = all(&direct).await;
        assert_eq!(found.len(), usize::try_from(id).unwrap(), "{found:?}");
        assert_eq!(found[0].result, result);
    }
    assert_eq!(number(&db, "SELECT sum(id)::bigint FROM made").await, 2);
}

#[sqlx::test(migrations = false)]
async fn a_command_that_is_tried_again_has_one_entry(db: PgPool) {
    let database = prepare(&db).await;
    let once = End::SqlOnce(KILL, Arc::default());
    database.execute(&TEST, &ending(1, once)).await.unwrap();
    assert_eq!(all(&database).await.len(), 1);
    // Three attempts, and all of them fail.
    let error = database
        .execute(&TEST, &ending(2, End::Sql(KILL)))
        .await
        .unwrap_err();
    assert_eq!(error, CommandError::Temporary(Temporary::Unavailable));
    let found = all(&database).await;
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].result, "temporary");
}

#[sqlx::test(migrations = false)]
async fn a_caller_that_leaves_cannot_stop_the_entry_of_a_failure(db: PgPool) {
    let database = prepare(&db).await;
    // The entry waits for this lock, and the caller leaves during that time.
    let mut lock = db.begin().await.unwrap();
    sqlx::raw_sql("LOCK TABLE audit.entry")
        .execute(&mut *lock)
        .await
        .unwrap();
    let refused = ending(-1, End::Well);
    let work = database.execute(&TEST, &refused);
    timeout(Duration::from_millis(200), work).await.unwrap_err();
    lock.commit().await.unwrap();
    for _ in 0..100 {
        if number(&db, "SELECT count(*) FROM audit.entry").await > 0 {
            break;
        }
        sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(newest(&database).await.result, "invalid_input");

    // Without a result, there is nothing to record.
    let work = ending(1, End::Wait);
    timeout(Duration::from_millis(200), database.execute(&TEST, &work))
        .await
        .unwrap_err();
    assert_eq!(all(&database).await.len(), 1);
    assert_eq!(number(&db, "SELECT count(*) FROM made").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_change_is_not_saved_without_its_entry(db: PgPool) {
    let database = prepare(&db).await;
    sqlx::raw_sql("ALTER TABLE audit.entry ADD CHECK (command <> 'test.make')")
        .execute(&db)
        .await
        .unwrap();
    let error = database.execute(&TEST, &make(1)).await.unwrap_err();
    assert_eq!(error.kind(), "internal");
    assert_eq!(number(&db, "SELECT count(*) FROM made").await, 0);
    assert_eq!(number(&db, "SELECT count(*) FROM kernel.change").await, 0);
}

/// What a search should find, without a database. `entries` has the newest first.
fn model<'a>(entries: &'a [Entry], search: &Search) -> Vec<&'a Entry> {
    let place = search
        .before
        .map(|id| entries.iter().position(|entry| entry.id == id).unwrap() + 1);
    entries[place.unwrap_or(0)..]
        .iter()
        .filter(|entry| {
            let record = |(kind, id): &(String, i64)| {
                let same = |c: &Change| c.kind == *kind && c.record_id == *id;
                entry.changes.iter().any(same)
            };
            search.caller.as_ref().is_none_or(|c| *c == entry.caller)
                && search.staff.is_none_or(|s| Some(s) == entry.staff)
                && search.command.as_ref().is_none_or(|c| *c == entry.command)
                && search.result.as_ref().is_none_or(|r| *r == entry.result)
                && search.record.as_ref().is_none_or(record)
                && search.since.is_none_or(|time| entry.ended_at >= time)
                && search.until.is_none_or(|time| entry.ended_at < time)
        })
        .take(search.limit as usize)
        .collect()
}

#[sqlx::test(migrations = false)]
async fn every_filter_finds_what_a_simple_model_finds(db: PgPool) {
    let database = prepare(&db).await;
    people(&database).await;
    // Several entries have the same time, and IDs do not follow the time.
    sqlx::raw_sql(
        "TRUNCATE audit.entry CASCADE;
         INSERT INTO audit.entry (ended_at, command, caller, staff_id, result, changes)
         SELECT timestamptz 'epoch' + interval '1 second' * (1000 + i * 7 % 40),
             'test.c' || i % 3, (ARRAY['staff 1', 'app 2', 'agent 3', 'visitor staff 1'])[1 + i % 4],
             CASE WHEN i % 4 IN (0, 2) THEN 1 END,
             (ARRAY['saved', 'repeated', 'conflict'])[1 + i % 5 % 3], 0
         FROM generate_series(1, 300) i;
         INSERT INTO audit.entry_change
         SELECT id, n, 'test.k' || id % 2, (id + n) % 6, 'edited'
         FROM audit.entry, generate_series(1, 2) n WHERE result = 'saved';
         UPDATE audit.entry SET changes = 2 WHERE result = 'saved';",
    )
    .execute(&db)
    .await
    .unwrap();

    // All pages together, without any filter.
    let mut known: Vec<Entry> = Vec::new();
    loop {
        let search = Search {
            before: known.last().map(|entry| entry.id),
            limit: 37,
            ..Search::default()
        };
        let page = find(&database, search).await;
        if page.is_empty() {
            break;
        }
        known.extend(page);
        assert!(known.len() <= 300, "a page repeats entries");
    }
    assert_eq!(known.len(), 300);
    assert!(
        known
            .windows(2)
            .all(|two| (two[0].ended_at, two[0].id) > (two[1].ended_at, two[1].id))
    );
    // A visitor with a clever ID does not get the name of a staff member.
    for entry in &known {
        let name = match &*entry.caller {
            "staff 1" => Some("Anna"),
            "app 2" => Some("Stock"),
            "agent 3" => Some("Writer"),
            _ => None,
        };
        assert_eq!(entry.caller_name.as_deref(), name);
    }

    let second = |n| UNIX_EPOCH + Duration::from_secs(n);
    let text = |text: &str| text.to_owned();
    let mut found = 0;
    for filters in 0_u32..256 {
        let on = |bit: u32| filters >> bit & 1 == 1;
        let search = Search {
            caller: on(0).then_some(text("agent 3")),
            staff: on(1).then_some(1),
            command: on(2).then_some(text("test.c1")),
            record: on(3).then_some(("test.k0".to_owned(), 4)),
            result: on(4).then_some(text("saved")),
            since: on(5).then_some(second(1010)),
            until: on(6).then_some(second(1030)),
            before: on(7).then_some(known[20].id),
            limit: 20,
        };
        let expected: Vec<_> = model(&known, &search).into_iter().cloned().collect();
        found += expected.len();
        assert_eq!(
            find(&database, search.clone()).await,
            expected,
            "{search:?}"
        );
    }
    assert!(found > 500, "{found}");

    for limit in [0, 101] {
        let search = Search {
            limit,
            ..Search::default()
        };
        let error = entries(&database, &TEST, &search).await.unwrap_err();
        assert_eq!(error.kind(), "invalid_input");
    }
}

#[sqlx::test(migrations = false)]
async fn pages_have_no_gaps_while_new_entries_arrive(db: PgPool) {
    let database = prepare(&db).await;
    for id in 0..60 {
        database.execute(&TEST, &make(id)).await.unwrap();
    }
    let mut seen = Vec::new();
    let mut before = None;
    loop {
        let search = Search {
            before,
            limit: 7,
            ..Search::default()
        };
        let page = find(&database, search).await;
        let Some(last) = page.last() else { break };
        before = Some(last.id);
        seen.extend(page.iter().map(|entry| entry.changes[0].record_id));
        assert!(seen.len() <= 60, "a page repeats entries");
        database.execute(&TEST, &make(1000)).await.unwrap();
    }
    assert_eq!(seen, (0..60).rev().collect::<Vec<_>>());
}

#[sqlx::test(migrations = false)]
async fn only_callers_with_the_permission_can_read(db: PgPool) {
    let database = prepare(&db).await;
    let people = people(&database).await;
    let [staff, _, agent, _, visitor] = &people.callers;
    let search = Search::default();
    let refused = CommandError::NotAllowed("audit.view".to_owned());
    for caller in [staff, agent, visitor] {
        let error = entries(&database, caller, &search).await.unwrap_err();
        assert_eq!(error, refused);
        let error = changes_of(&database, caller, 1, 0).await.unwrap_err();
        assert_eq!(error, refused);
    }
    let role = AddRole {
        name: "Auditor".to_owned(),
        permissions: vec!["audit.view".to_owned()],
    };
    let role = database.execute(&TEST, &role).await.unwrap();
    let give = |caller| GiveRole { caller, role };
    // An agent needs it too, and not only its staff member.
    database.execute(&TEST, &give(people.anna)).await.unwrap();
    entries(&database, staff, &search).await.unwrap();
    entries(&database, agent, &search).await.unwrap_err();
    database.execute(&TEST, &give(people.agent)).await.unwrap();
    assert!(!entries(&database, agent, &search).await.unwrap().is_empty());
}

/// Everything that is in the two tables, for the entries up to an ID.
async fn dump(db: &PgPool, up_to: i64) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT a::text || coalesce(string_agg(c::text, ' ' ORDER BY c.position), '')
         FROM audit.entry a LEFT JOIN audit.entry_change c ON c.entry_id = a.id
         WHERE a.id <= $1 GROUP BY a.id ORDER BY a.id",
    )
    .bind(up_to)
    .fetch_all(db)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn an_owner_cannot_change_an_earlier_entry(db: PgPool) {
    let database = prepare(&db).await;
    let people = people(&database).await;
    database.execute(&TEST, &make(1)).await.unwrap();
    database.execute(&TEST, &make(-1)).await.unwrap_err();
    let owner = AddOwner {
        name: "Olga".to_owned(),
    };
    let owner = Caller::staff(database.execute(&TEST, &owner).await.unwrap());
    let last = newest(&database).await.id;
    let before = dump(&db, last).await;
    assert!(before.len() >= 8);

    // Every command that the kernel offers.
    macro_rules! run {
        ($command:expr) => {
            database.execute(&owner, &$command).await.unwrap()
        };
    }
    let name = |name: &str| name.to_owned();
    let (caller, agent) = (people.anna, people.agent);
    run!(AddStaff { name: name("Bo") });
    run!(AddApp { name: name("ERP") });
    run!(AddOwner { name: name("Oz") });
    run!(AddAgent {
        name: name("Bot"),
        works_for: caller,
        days: 1
    });
    let permissions = vec!["audit.view".to_owned()];
    let role = run!(AddRole {
        name: name("R"),
        permissions: permissions.clone(),
    });
    run!(EditRole {
        role,
        name: name("S"),
        permissions,
        version: Version::new(1),
    });
    run!(GiveRole { caller, role });
    run!(TakeRole { caller, role });
    run!(RemoveRole { role });
    let key = run!(CreateKey {
        caller: agent,
        days: None
    });
    run!(CancelKey { key: key.id() });
    run!(RenewAgent { agent, days: 2 });
    run!(SwitchOff { caller });
    run!(SwitchOn { caller });
    remove_old_entries(&database, KEEP_ENTRIES).await.unwrap();
    database.remove_old_changes(KEEP_CHANGES).await.unwrap();
    database.remove_old_requests(KEEP_REQUESTS).await.unwrap();

    assert_eq!(dump(&db, last).await, before);
}

#[sqlx::test(migrations = false)]
async fn clean_up_removes_only_old_entries_while_commands_run(db: PgPool) {
    let database = prepare(&db).await;
    // 25,000 old entries, one of them with more records than a single clean-up removes.
    sqlx::raw_sql(
        "INSERT INTO audit.entry (ended_at, command, caller, result, changes)
         SELECT now() - interval '366 days' + i * interval '1 second', 'test.old', 'system x',
             'saved', CASE i WHEN 5 THEN 12000 ELSE 1 END
         FROM generate_series(1, 25000) i;
         INSERT INTO audit.entry_change
         SELECT id, n, 'test.record', n, 'made' FROM audit.entry, generate_series(1, changes) n;
         INSERT INTO audit.entry (ended_at, command, caller, result, changes)
         VALUES (now() - interval '364 days', 'test.young', 'system x', 'saved', 0);",
    )
    .execute(&db)
    .await
    .unwrap();

    let done = Arc::new(AtomicBool::new(false));
    let made = Arc::new(AtomicU32::new(0));
    let mut work = JoinSet::new();
    for _ in 0..4 {
        let (database, done, made) = (database.clone(), Arc::clone(&done), Arc::clone(&made));
        work.spawn(async move {
            while !done.load(Ordering::SeqCst) {
                database.execute(&TEST, &make(1)).await.unwrap();
                made.fetch_add(1, Ordering::SeqCst);
            }
        });
    }
    let removed = remove_old_entries(&database, KEEP_ENTRIES).await.unwrap();
    done.store(true, Ordering::SeqCst);
    work.join_all().await;

    assert_eq!(removed, 25_000);
    let old = "SELECT count(*) FROM audit.entry WHERE command = 'test.old'";
    assert_eq!(number(&db, old).await, 0);
    let young = "SELECT count(*) FROM audit.entry WHERE command = 'test.young'";
    assert_eq!(number(&db, young).await, 1);
    let made = i64::from(made.load(Ordering::SeqCst));
    assert!(made > 10, "{made}");
    let new = "SELECT count(*) FROM audit.entry WHERE command = 'test.make'";
    assert_eq!(number(&db, new).await, made);
    let changes = "SELECT count(*) FROM audit.entry_change";
    assert_eq!(number(&db, changes).await, made);
    let search = Search {
        command: Some("audit.remove_old_entries".to_owned()),
        ..Search::default()
    };
    let own = find(&database, search).await;
    let who: BTreeSet<_> = own.iter().map(|entry| &*entry.caller).collect();
    assert_eq!(who, BTreeSet::from(["system clean_up"]));
    assert!((3..=10).contains(&own.len()), "{}", own.len());
}
