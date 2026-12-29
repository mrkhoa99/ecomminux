//! The update from a version whose framework kept the record. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use access::AccessControl;
use access::api::{AddApp, AddRole, CreateKey, GiveRole, MANAGE};
use audit::Audit;
use audit::api::{Search, entries};
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use sqlx::postgres::PgPool;

static TEST: Caller = Caller::system("test");

async fn start(db: &PgPool, modules: Vec<Box<dyn Module>>) -> Database {
    let registry = Registry::new(modules).unwrap();
    let options = db.connect_options();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    Database::new((*options).clone(), &registry)
}

/// Every row of the two tables, without the names of the columns.
async fn dump(db: &PgPool, tables: [&str; 2]) -> Vec<String> {
    let mut all = Vec::new();
    for table in tables {
        let sql = format!("SELECT t::text FROM {table} t ORDER BY 1");
        let rows = sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(sql));
        all.extend(rows.fetch_all(db).await.unwrap());
    }
    all
}

async fn app(database: &Database, permissions: &[&str]) -> Caller {
    let name = format!("App for {permissions:?}");
    let app = AddApp { name: name.clone() };
    let caller = database.execute(&TEST, &app).await.unwrap();
    let permissions = permissions.iter().map(|&one| one.to_owned()).collect();
    let role = AddRole { name, permissions };
    let role = database.execute(&TEST, &role).await.unwrap();
    let give = GiveRole { caller, role };
    database.execute(&TEST, &give).await.unwrap();
    let key = CreateKey { caller, days: None };
    let key = database.execute(&TEST, &key).await.unwrap();
    database.caller_of(key.reveal()).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn an_update_keeps_every_entry_and_every_right(db: PgPool) {
    // The framework still has the record.
    let before = start(&db, vec![Box::new(AccessControl)]).await;
    sqlx::raw_sql(
        "INSERT INTO kernel.permission VALUES ('kernel.read_audit', 'See who did what');
         INSERT INTO kernel.audit (id, ended_at, command, caller, staff_id, result, missing, changes)
         OVERRIDING SYSTEM VALUE
         SELECT i * 3, timestamptz '2026-01-01' + i * interval '1 minute', 'test.c' || i % 7, 'staff ' || i % 5,
             i % 5, CASE i % 4 WHEN 0 THEN 'not_allowed' ELSE 'saved' END,
             CASE i % 4 WHEN 0 THEN 'catalog.edit' END, CASE i % 4 WHEN 0 THEN 0 ELSE 2 END
         FROM generate_series(1, 2000) i;
         SELECT setval('kernel.audit_id_seq', 6000);
         INSERT INTO kernel.audit_change
         SELECT id, n, 'test.record', id + n, 'changed' FROM kernel.audit, generate_series(1, changes) n;",
    )
    .execute(&db)
    .await
    .unwrap();
    let reader = app(&before, &["kernel.read_audit", "access.manage"]).await;
    let other = app(&before, &["access.manage"]).await;
    let old = dump(&db, ["kernel.audit", "kernel.audit_change"]).await;
    assert_eq!(old.len(), 2000 + 3000);

    // The second start changes nothing.
    for _ in 0..2 {
        let database = start(&db, vec![Box::new(AccessControl), Box::new(Audit)]).await;
        let moved = dump(&db, ["audit.entry", "audit.entry_change"]).await;
        assert_eq!(moved, old);
        let found = entries(&database, &reader, &Search::default()).await;
        assert_eq!(found.unwrap()[0].id, 6000);
        let refused = entries(&database, &other, &Search::default()).await;
        let expected = CommandError::NotAllowed("audit.view".to_owned());
        assert_eq!(refused.unwrap_err(), expected);
        for caller in [&reader, &other] {
            database.check(caller, &MANAGE).await.unwrap();
        }
    }

    // New entries continue after the old ones.
    let database = start(&db, vec![Box::new(AccessControl), Box::new(Audit)]).await;
    let name = "Stock".to_owned();
    database.execute(&TEST, &AddApp { name }).await.unwrap();
    let newest = entries(&database, &reader, &Search::default()).await;
    let newest = newest.unwrap().remove(0);
    assert_eq!((newest.id, &*newest.command), (6001, "access.add_app"));
    // Nobody can give the old permission any more.
    let left = "SELECT (SELECT count(*) FROM kernel.permission WHERE name = 'kernel.read_audit')
        + (SELECT count(*) FROM access.role_permission WHERE permission = 'kernel.read_audit')";
    let left: i64 = sqlx::query_scalar(left).fetch_one(&db).await.unwrap();
    assert_eq!(left, 0);
}
