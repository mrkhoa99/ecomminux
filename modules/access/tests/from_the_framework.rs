//! The update from a version whose framework kept staff, apps, agents, roles and keys. Needs PostgreSQL, see
//! `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use access::AccessControl;
use access::api::{AddApp, MANAGE};
use audit::Audit;
use ecomminux_kernel::access::{Caller, Permission};
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use sqlx::postgres::PgPool;

static TEST: Caller = Caller::system("test");

static SAMPLE: [Permission; 2] = [
    Permission::new("shop.view", "See products"),
    Permission::new("shop.edit", "Edit products"),
];

struct Shop;

impl Module for Shop {
    fn name(&self) -> &'static str {
        "shop"
    }
    fn permissions(&self) -> &'static [Permission] {
        &SAMPLE
    }
}

async fn start(db: &PgPool, mut modules: Vec<Box<dyn Module>>) -> Database {
    modules.push(Box::new(Shop));
    let registry = Registry::new(modules).unwrap();
    let options = db.connect_options();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    Database::new((*options).clone(), &registry)
}

/// Callers of every kind, with every set of the roles, in every state. The text of the key of caller 5 is `ecomminux_5`.
const FILL: &str = "
    INSERT INTO kernel.permission VALUES ('kernel.manage_access', 'Old'), ('kernel.read_audit', 'Old');
    INSERT INTO kernel.role (name) VALUES ('View'), ('Edit'), ('Manage'), ('Read');
    INSERT INTO kernel.role_permission SELECT id, CASE name WHEN 'View' THEN 'shop.view' WHEN 'Edit' THEN 'shop.edit'
        WHEN 'Manage' THEN 'kernel.manage_access' ELSE 'kernel.read_audit' END FROM kernel.role WHERE NOT owner;
    INSERT INTO kernel.caller (kind, name, active)
        SELECT kind, kind || n, n < 40 FROM unnest(ARRAY['staff', 'app']) kind, generate_series(0, 47) n;
    INSERT INTO kernel.caller (kind, name, works_for, expires_at)
        SELECT 'agent', 'agent of ' || id || ' ' || n, id, now() + CASE WHEN n = 7 THEN -1 ELSE 1 END * interval '1 day'
        FROM kernel.caller, generate_series(0, 7) n WHERE kind = 'staff';
    INSERT INTO kernel.caller_role
        SELECT c.id, r.id FROM kernel.caller c JOIN kernel.role r ON (c.id >> r.id::int) % 2 = 1
        WHERE NOT r.owner OR c.kind = 'staff';
    INSERT INTO kernel.access_key (caller_id, fingerprint, expires_at, cancelled_at)
        SELECT id, sha256(convert_to('ecomminux_' || id, 'UTF8')), CASE WHEN id % 11 = 0 THEN now() END,
            CASE WHEN id % 7 = 0 THEN now() END
        FROM kernel.caller WHERE kind <> 'staff';";

/// The question of the version before, for every caller and permission. `f` for known, and then for each permission.
const BEFORE: &str = "
    WITH known AS (
        SELECT c.id, c.works_for, c.kind, k.id AS key FROM kernel.caller c LEFT JOIN kernel.access_key k ON k.caller_id = c.id
        WHERE c.active AND (c.expires_at IS NULL OR c.expires_at > statement_timestamp())
            AND CASE WHEN c.kind = 'staff' THEN true ELSE k.cancelled_at IS NULL
                AND (k.expires_at IS NULL OR k.expires_at > statement_timestamp()) END
            AND (c.works_for IS NULL OR EXISTS (SELECT FROM kernel.caller s WHERE s.id = c.works_for AND s.active)))
    SELECT c.id, c.kind = 'staff', me.id IS NOT NULL, ARRAY(
        SELECT coalesce((SELECT bool_and(EXISTS (
                SELECT FROM kernel.caller_role g JOIN kernel.role r ON r.id = g.role_id
                WHERE g.caller_id = who.id AND (r.owner OR EXISTS (
                    SELECT FROM kernel.role_permission p WHERE p.role_id = r.id AND p.permission = needs.name))))
            FROM (VALUES (me.id), (me.works_for)) who (id) WHERE who.id IS NOT NULL), false)
        FROM unnest(ARRAY['shop.view', 'shop.edit', 'kernel.manage_access']) WITH ORDINALITY needs (name, n) ORDER BY n)
    FROM kernel.caller c LEFT JOIN known me ON me.id = c.id ORDER BY c.id";

type Row = (i64, bool, bool, Vec<bool>);

/// Asks the new version about everybody.
async fn after(database: &Database, before: &[Row]) -> Vec<Row> {
    let mut all = Vec::new();
    for &(id, is_staff, ..) in before {
        let caller = if is_staff {
            Ok(Caller::staff(id))
        } else {
            database.caller_of(&format!("ecomminux_{id}")).await
        };
        let mut known = caller.is_ok();
        let mut allowed = Vec::new();
        for permission in [&SAMPLE[0], &SAMPLE[1], &MANAGE] {
            let answer = match &caller {
                Ok(caller) => database.check(caller, permission).await,
                Err(error) => Err(error.clone()),
            };
            match answer {
                Ok(()) => allowed.push(true),
                Err(CommandError::NotAllowed(_)) => allowed.push(false),
                Err(CommandError::UnknownCaller) => {
                    known = false;
                    allowed.push(false);
                }
                Err(error) => panic!("{error:?}"),
            }
        }
        all.push((id, is_staff, known, allowed));
    }
    all
}

async fn readers(db: &PgPool) -> Vec<i64> {
    let sql =
        "SELECT role_id FROM access.role_permission WHERE permission = 'audit.view' ORDER BY 1";
    sqlx::query_scalar(sql).fetch_all(db).await.unwrap()
}

async fn compare(db: &PgPool, starts: Vec<Vec<Box<dyn Module>>>) {
    // The storage of the framework is still the one of the version before.
    start(db, Vec::new()).await;
    sqlx::raw_sql(FILL).execute(db).await.unwrap();
    let before: Vec<Row> = sqlx::query_as(BEFORE).fetch_all(db).await.unwrap();
    let count = |test: fn(&Row) -> bool| before.iter().filter(|row| test(row)).count();
    // The comparison would be worth little if nearly everybody were refused.
    assert!(count(|row| !row.2) > 50 && count(|row| row.2) > 200);
    assert!(count(|row| row.3.contains(&true) && row.3.contains(&false)) > 50);
    let reader: Vec<i64> = sqlx::query_scalar("SELECT id FROM kernel.role WHERE name = 'Read'")
        .fetch_all(db)
        .await
        .unwrap();

    for modules in starts {
        let has_access = modules.iter().any(|module| module.name() == "access");
        let database = start(db, modules).await;
        if has_access {
            assert_eq!(after(&database, &before).await, before);
        }
    }
    assert_eq!(readers(db).await, reader);
    // New IDs continue after the old ones.
    let last = before.last().unwrap().0;
    let database = start(db, vec![Box::new(AccessControl), Box::new(Audit)]).await;
    let name = "Stock".to_owned();
    let id = database.execute(&TEST, &AddApp { name }).await.unwrap();
    assert_eq!(id, last + 1);
    let old = "SELECT count(*) FROM kernel.permission WHERE name = 'kernel.manage_access'";
    let old: i64 = sqlx::query_scalar(old).fetch_one(db).await.unwrap();
    assert_eq!(old, 0);
}

#[sqlx::test(migrations = false)]
async fn everybody_can_do_what_they_could_before(db: PgPool) {
    let both = || -> Vec<Box<dyn Module>> { vec![Box::new(AccessControl), Box::new(Audit)] };
    compare(&db, vec![both(), both()]).await;
}

#[sqlx::test(migrations = false)]
async fn the_record_can_move_first(db: PgPool) {
    let both: Vec<Box<dyn Module>> = vec![Box::new(Audit), Box::new(AccessControl)];
    compare(&db, vec![both]).await;
}

#[sqlx::test(migrations = false)]
async fn the_record_can_move_long_before(db: PgPool) {
    compare(
        &db,
        vec![
            vec![Box::new(Audit)],
            vec![Box::new(AccessControl), Box::new(Audit)],
        ],
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn the_record_can_move_long_after(db: PgPool) {
    compare(
        &db,
        vec![
            vec![Box::new(AccessControl)],
            vec![Box::new(AccessControl), Box::new(Audit)],
        ],
    )
    .await;
}
