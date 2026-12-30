//! Who may do what, on a real PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use access::AccessControl;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use access::api::{
    AddAgent, AddApp, AddOwner, AddRole, AddStaff, CancelKey, CreateKey, EditRole, GiveRole,
    MANAGE, RemoveRole, RenewAgent, SwitchOff, SwitchOn, TakeRole,
};
use ecomminux_kernel::access::{Access, Caller, Permission, Question};
use ecomminux_kernel::command::{Command, CommandError, Database, RetryKey, Tx, Version};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use serde::Serialize;
use sqlx::postgres::PgPool;
use tokio::task::JoinSet;

static SYSTEM: Caller = Caller::system("test");

static SAMPLE: [Permission; 4] = [
    Permission::new("shop.view", "See products"),
    Permission::new("shop.edit", "Edit products"),
    Permission::new("shop.refund", "Refund orders"),
    Permission::new("shop.export", "Export orders"),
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

async fn prepare(db: &PgPool) -> Database {
    let registry = Registry::new(vec![Box::new(AccessControl), Box::new(Shop)]).unwrap();
    set_up(&registry, &db.connect_options(), &Status::new(&registry))
        .await
        .unwrap();
    sqlx::raw_sql("CREATE TABLE done (what text)")
        .execute(db)
        .await
        .unwrap();
    Database::new((*db.connect_options()).clone(), &registry)
}

async fn number(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

const DONE: &str = "SELECT count(*) FROM done";

async fn write(tx: &mut Tx) -> Result<(), CommandError> {
    let caller = tx.caller().to_string();
    sqlx::query("INSERT INTO done VALUES ($1)")
        .bind(caller)
        .execute(tx.db())
        .await?;
    tx.nothing_to_record();
    Ok(())
}

/// Needs the sample permission with this number.
#[derive(Serialize)]
struct Work<const N: usize>;

impl<const N: usize> Command for Work<N> {
    const NAME: &'static str = "shop.work";
    const ACCESS: Access = Access::Needs(&SAMPLE[N]);
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        write(tx).await
    }
}

/// Runs a command that needs a permission, inside one that needs none.
struct Open;

impl Command for Open {
    const NAME: &'static str = "shop.open";
    const ACCESS: Access = Access::Public;
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.run(&Work::<0>).await
    }
}

async fn run<C: Command>(database: &Database, command: C) -> C::Output {
    database.execute(&SYSTEM, &command).await.unwrap()
}

async fn role(database: &Database, name: &str, permissions: &[&str]) -> i64 {
    let add = AddRole {
        name: name.to_owned(),
        permissions: permissions.iter().map(|&p| p.to_owned()).collect(),
    };
    run(database, add).await
}

async fn staff(database: &Database, roles: &[i64]) -> i64 {
    let name = "Anna".to_owned();
    let caller = run(database, AddStaff { name }).await;
    give(database, caller, roles).await;
    caller
}

async fn app(database: &Database, roles: &[i64]) -> i64 {
    let name = "Stock".to_owned();
    let caller = run(database, AddApp { name }).await;
    give(database, caller, roles).await;
    caller
}

async fn agent(database: &Database, works_for: i64, roles: &[i64]) -> i64 {
    let add = AddAgent {
        name: "Writer".to_owned(),
        works_for,
        days: 30,
    };
    let caller = run(database, add).await;
    give(database, caller, roles).await;
    caller
}

async fn give(database: &Database, caller: i64, roles: &[i64]) {
    for &role in roles {
        run(database, GiveRole { caller, role }).await;
    }
}

/// Creates a key and uses it. Returns the ID of the key too.
async fn sign_in(database: &Database, caller: i64) -> (Caller, i64) {
    let key = run(database, CreateKey { caller, days: None }).await;
    (database.caller_of(key.reveal()).await.unwrap(), key.id())
}

async fn owner_role(db: &PgPool) -> i64 {
    number(db, "SELECT id FROM access.role WHERE owner").await
}

fn refused<T>(permission: &str) -> Result<T, CommandError> {
    Err(CommandError::NotAllowed(permission.to_owned()))
}

/// What should happen, without a database.
#[derive(Clone, Copy)]
enum Expect {
    /// One bit for each sample permission.
    Allowed(usize),
    Unknown,
}

async fn compare(database: &Database, db: &PgPool, caller: &Caller, expect: Expect) {
    let results = [
        database.execute(caller, &Work::<0>).await,
        database.execute(caller, &Work::<1>).await,
        database.execute(caller, &Work::<2>).await,
        database.execute(caller, &Work::<3>).await,
    ];
    let mut done = 0;
    for (number, result) in results.into_iter().enumerate() {
        let expected = match expect {
            Expect::Unknown => Err(CommandError::UnknownCaller),
            Expect::Allowed(set) if set & (1 << number) != 0 => Ok(()),
            Expect::Allowed(_) => refused(SAMPLE[number].name()),
        };
        assert_eq!(result, expected, "{caller} {number}");
        let read = database.check(caller, &SAMPLE[number]).await;
        assert_eq!(read, expected, "reading: {caller} {number}");
        done += i64::from(expected.is_ok());
    }
    let open = database.execute(caller, &Open).await;
    if matches!(expect, Expect::Unknown) {
        assert_eq!(open, Err(CommandError::UnknownCaller), "{caller}");
    } else {
        assert_eq!(open, Ok(()), "{caller}");
        done += 1;
    }
    assert_eq!(number(db, DONE).await, done, "{caller}");
    sqlx::raw_sql("TRUNCATE done").execute(db).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn every_caller_can_do_exactly_what_its_permissions_allow(db: PgPool) {
    let database = prepare(&db).await;
    // One role for each permission, so callers have several roles.
    let mut roles = Vec::new();
    for permission in &SAMPLE {
        roles.push(role(&database, permission.name(), &[permission.name()]).await);
    }
    let of = |set: usize| -> Vec<i64> {
        let chosen = roles
            .iter()
            .enumerate()
            .filter(|(n, _)| set & (1 << n) != 0);
        chosen.map(|(_, &role)| role).collect()
    };
    for set in 0..16 {
        let person = staff(&database, &of(set)).await;
        let caller = Caller::staff(person);
        compare(&database, &db, &caller, Expect::Allowed(set)).await;
        let (caller, _) = sign_in(&database, app(&database, &of(set)).await).await;
        compare(&database, &db, &caller, Expect::Allowed(set)).await;
        for own in 0..16 {
            let agent = agent(&database, person, &of(own)).await;
            let (caller, _) = sign_in(&database, agent).await;
            compare(&database, &db, &caller, Expect::Allowed(set & own)).await;
        }
    }

    let name = "Owner".to_owned();
    let owner = run(&database, AddOwner { name }).await;
    compare(&database, &db, &Caller::staff(owner), Expect::Allowed(15)).await;
    let (helper, _) = sign_in(&database, agent(&database, owner, &of(5)).await).await;
    compare(&database, &db, &helper, Expect::Allowed(5)).await;
    compare(&database, &db, &SYSTEM, Expect::Allowed(15)).await;
    compare(&database, &db, &Caller::visitor("7f"), Expect::Allowed(0)).await;

    let off = staff(&database, &of(15)).await;
    run(&database, SwitchOff { caller: off }).await;
    compare(&database, &db, &Caller::staff(off), Expect::Unknown).await;
    compare(&database, &db, &Caller::staff(999_999), Expect::Unknown).await;
    // An app is not a staff member, even when somebody mixes up the IDs.
    let mixed_up = Caller::staff(app(&database, &of(15)).await);
    compare(&database, &db, &mixed_up, Expect::Unknown).await;
}

#[sqlx::test(migrations = false)]
async fn a_permission_that_no_module_declares_is_a_mistake_in_the_code(db: PgPool) {
    static LOST: Permission = Permission::new("shop.lost", "Not in the list");
    struct Forgets;
    impl Command for Forgets {
        const NAME: &'static str = "shop.forgets";
        const ACCESS: Access = Access::Needs(&LOST);
        type Output = ();
        async fn run(&self, _: &mut Tx) -> Result<(), CommandError> {
            panic!("must not run")
        }
    }
    let database = prepare(&db).await;
    let name = "Owner".to_owned();
    let owner = Caller::staff(run(&database, AddOwner { name }).await);
    for caller in [&owner, &SYSTEM, &Caller::visitor("1")] {
        let error = database.execute(caller, &Forgets).await.unwrap_err();
        assert_eq!(error.kind(), "internal", "{caller}");
        let text = format!("{error:?}");
        assert!(
            text.contains("shop.forgets") && text.contains("shop.lost"),
            "{text}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn declared_permissions_are_saved_and_a_removed_module_breaks_no_role(db: PgPool) {
    let database = prepare(&db).await;
    let both = role(&database, "Both", &["shop.view", "shop.edit"]).await;
    let person = Caller::staff(staff(&database, &[both]).await);
    let saved = "SELECT count(*) FROM kernel.permission WHERE name LIKE 'shop.%'";
    assert_eq!(number(&db, saved).await, 4);

    // Later, the description changes. Another module is gone, and its permission is still in a role.
    sqlx::raw_sql(
        "UPDATE kernel.permission SET description = 'old';
         INSERT INTO access.role_permission SELECT id, 'gone.edit' FROM access.role
             WHERE name = 'Both';",
    )
    .execute(&db)
    .await
    .unwrap();
    let registry = Registry::new(vec![Box::new(AccessControl), Box::new(Shop)]).unwrap();
    set_up(&registry, &db.connect_options(), &Status::new(&registry))
        .await
        .unwrap();
    let old = "SELECT count(*) FROM kernel.permission WHERE description = 'old'";
    assert_eq!(number(&db, old).await, 0);
    assert_eq!(database.execute(&person, &Work::<1>).await, Ok(()));

    // The role can still be edited, but nobody can add a permission that does not exist.
    let edit = |version, permissions: &[&str]| EditRole {
        role: both,
        version: Version::new(version),
        name: "Both".to_owned(),
        permissions: permissions.iter().map(|&p| p.to_owned()).collect(),
    };
    let kept = edit(1, &["gone.edit", "shop.view"]);
    let kept = database.execute(&SYSTEM, &kept).await;
    assert_eq!(kept, Ok(Version::new(2)));
    let wrong = edit(2, &["shop.view", "shop.veiw"]);
    let error = database.execute(&SYSTEM, &wrong).await.unwrap_err();
    let CommandError::Invalid(problems) = error else {
        panic!("{error:?}")
    };
    let fields: Vec<_> = problems.iter().map(|p| p.field.as_str()).collect();
    assert_eq!(fields, ["permissions[1]"]);
}

#[sqlx::test(migrations = false)]
async fn a_repeat_after_losing_access_gets_no_saved_answer(db: PgPool) {
    let database = prepare(&db).await;
    let viewer = role(&database, "Viewer", &["shop.view"]).await;
    let person = staff(&database, &[viewer]).await;
    let caller = Caller::staff(person);
    let key = RetryKey::new("a").unwrap();
    let send = || database.execute_once(&caller, &key, &Work::<0>);
    assert!(!send().await.unwrap().repeated);
    assert!(send().await.unwrap().repeated);
    let take = TakeRole {
        caller: person,
        role: viewer,
    };
    run(&database, take).await;
    assert_eq!(send().await, refused("shop.view"));
    run(&database, SwitchOff { caller: person }).await;
    assert_eq!(send().await, Err(CommandError::UnknownCaller));
    assert_eq!(number(&db, DONE).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_new_key_of_the_same_app_finds_its_earlier_requests(db: PgPool) {
    let database = prepare(&db).await;
    let viewer = role(&database, "Viewer", &["shop.view"]).await;
    let stock = app(&database, &[viewer]).await;
    let key = RetryKey::new("a").unwrap();
    for repeated in [false, true] {
        let (caller, _) = sign_in(&database, stock).await;
        assert_eq!(caller.id(), Some(stock));
        let answer = database.execute_once(&caller, &key, &Work::<0>).await;
        assert_eq!(answer.unwrap().repeated, repeated);
    }
}

#[sqlx::test(migrations = false)]
async fn unknown_expired_and_cancelled_keys_give_the_same_error(db: PgPool) {
    let database = prepare(&db).await;
    let stock = app(&database, &[]).await;
    let create = |days| CreateKey {
        caller: stock,
        days,
    };
    let expired = run(&database, create(Some(1))).await;
    let cancelled = run(&database, create(None)).await;
    // Two usable keys are allowed, and a third is not.
    let third = database.execute(&SYSTEM, &create(None)).await;
    assert_eq!(third.unwrap_err().kind(), "conflict");
    for key in [&expired, &cancelled] {
        let text = key.reveal();
        assert!(text.starts_with("ecomminux_") && text.len() == 74);
        assert!(database.caller_of(text).await.is_ok());
        assert!(!format!("{key:?}").contains(&text[10..]));
    }
    assert_ne!(expired.reveal(), cancelled.reveal());

    run(
        &database,
        CancelKey {
            key: cancelled.id(),
        },
    )
    .await;
    sqlx::query("UPDATE access.access_key SET expires_at = now() WHERE id = $1")
        .bind(expired.id())
        .execute(&db)
        .await
        .unwrap();
    let unknown = format!("ecomminux_{}", "0".repeat(64));
    for text in [expired.reveal(), cancelled.reveal(), &unknown, "", "\0"] {
        let error = database.caller_of(text).await.unwrap_err();
        assert_eq!(error, CommandError::UnknownCaller);
    }
    // Neither of them counts now, so there is room for a new one.
    let (caller, _) = sign_in(&database, stock).await;
    run(&database, SwitchOff { caller: stock }).await;
    let result = database.execute(&caller, &Open).await;
    assert_eq!(result, Err(CommandError::UnknownCaller));

    let person = staff(&database, &[]).await;
    let for_staff = CreateKey {
        caller: person,
        days: None,
    };
    let result = database.execute(&SYSTEM, &for_staff).await;
    assert_eq!(result.unwrap_err().kind(), "conflict");
}

#[derive(Clone, Copy, Debug)]
enum Removal {
    KeyCancelled,
    AgentSwitchedOff,
    StaffSwitchedOff,
    AgentExpired,
    RoleTaken,
}

#[sqlx::test(migrations = false)]
async fn no_request_that_starts_after_a_removal_is_allowed(db: PgPool) {
    let database = prepare(&db).await;
    let viewer = role(&database, "Viewer", &["shop.view"]).await;
    // As in two running copies of the program.
    let copies = [
        Database::new(
            (*db.connect_options()).clone(),
            &Registry::new(vec![Box::new(AccessControl)]).unwrap(),
        ),
        Database::new(
            (*db.connect_options()).clone(),
            &Registry::new(vec![Box::new(AccessControl)]).unwrap(),
        ),
    ];
    for removal in [
        Removal::KeyCancelled,
        Removal::AgentSwitchedOff,
        Removal::StaffSwitchedOff,
        Removal::AgentExpired,
        Removal::RoleTaken,
    ] {
        let person = staff(&database, &[viewer]).await;
        let agent = agent(&database, person, &[viewer]).await;
        let (caller, key) = sign_in(&database, agent).await;
        let count = Arc::new(AtomicU32::new(0));
        let removed = Arc::new(AtomicBool::new(false));
        let mut senders = JoinSet::new();
        for sender in 0..8 {
            let (database, caller) = (copies[sender % 2].clone(), caller.clone());
            let (count, removed) = (Arc::clone(&count), Arc::clone(&removed));
            senders.spawn(async move {
                let (mut results, mut count_after) = (Vec::new(), 0);
                // On a busy computer, the removal can come after the first 1,000.
                while count.fetch_add(1, Ordering::SeqCst) < 1000 || count_after < 20 {
                    let after = removed.load(Ordering::SeqCst);
                    count_after += u32::from(after);
                    results.push((after, database.execute(&caller, &Work::<0>).await));
                }
                results
            });
        }
        while count.load(Ordering::SeqCst) < 300 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        match removal {
            Removal::KeyCancelled => run(&database, CancelKey { key }).await,
            Removal::AgentSwitchedOff => run(&database, SwitchOff { caller: agent }).await,
            Removal::StaffSwitchedOff => run(&database, SwitchOff { caller: person }).await,
            Removal::RoleTaken => {
                let take = TakeRole {
                    caller: person,
                    role: viewer,
                };
                run(&database, take).await;
            }
            Removal::AgentExpired => {
                sqlx::query("UPDATE access.caller SET expires_at = now() WHERE id = $1")
                    .bind(agent)
                    .execute(&db)
                    .await
                    .unwrap();
            }
        }
        removed.store(true, Ordering::SeqCst);

        let expected = match removal {
            Removal::RoleTaken => refused("shop.view"),
            _ => Err(CommandError::UnknownCaller),
        };
        let results: Vec<_> = senders.join_all().await.into_iter().flatten().collect();
        assert!(results.len() >= 1000);
        let (after, before): (Vec<_>, Vec<_>) = results.into_iter().partition(|(after, _)| *after);
        // Both sides of the moment were really tested.
        assert!(after.len() >= 100, "{removal:?} {}", after.len());
        let allowed = before.iter().filter(|(_, result)| result.is_ok()).count();
        assert!(allowed >= 100, "{removal:?} {allowed}");
        for (_, result) in after {
            assert_eq!(result, expected, "{removal:?}");
        }
        for (_, result) in before {
            assert!(result.is_ok() || result == expected, "{result:?}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn nobody_can_give_a_permission_that_they_do_not_have(db: PgPool) {
    let database = prepare(&db).await;
    let manage = MANAGE.name();
    let manager = role(&database, "Manager", &[manage, "shop.view", "shop.edit"]).await;
    let viewer = role(&database, "Viewer", &["shop.view"]).await;
    let refunds = role(&database, "Refunds", &["shop.refund"]).await;
    let me = staff(&database, &[manager]).await;
    let caller = Caller::staff(me);
    let other = staff(&database, &[]).await;
    let strong_app = app(&database, &[refunds]).await;
    let strong_agent = agent(&database, other, &[refunds]).await;
    let strong_staff = staff(&database, &[refunds]).await;
    let mine = app(&database, &[]).await;

    let no = || refused::<()>("shop.refund");
    for target in [me, other, mine] {
        let give = GiveRole {
            caller: target,
            role: refunds,
        };
        assert_eq!(database.execute(&caller, &give).await, no());
    }
    let add = AddRole {
        name: "New".to_owned(),
        permissions: vec!["shop.view".to_owned(), "shop.refund".to_owned()],
    };
    assert_eq!(database.execute(&caller, &add).await.map(|_| ()), no());
    let edit = |role, permissions: &[&str]| EditRole {
        role,
        version: Version::new(1),
        name: format!("Role {role}"),
        permissions: permissions.iter().map(|&p| p.to_owned()).collect(),
    };
    let more = edit(viewer, &["shop.view", "shop.refund"]);
    assert_eq!(database.execute(&caller, &more).await.map(|_| ()), no());
    for target in [strong_app, strong_agent] {
        let key = CreateKey {
            caller: target,
            days: None,
        };
        assert_eq!(database.execute(&caller, &key).await.map(|_| ()), no());
    }
    let renew = RenewAgent {
        agent: strong_agent,
        days: 1,
    };
    assert_eq!(database.execute(&caller, &renew).await, no());

    // Taking away needs only the permission to manage access. Undoing it needs more.
    for target in [strong_app, strong_agent, strong_staff] {
        let off = SwitchOff { caller: target };
        assert_eq!(database.execute(&caller, &off).await, Ok(()));
        let on = SwitchOn { caller: target };
        assert_eq!(database.execute(&caller, &on).await, no());
    }

    // What the manager has, they can give.
    let give = GiveRole {
        caller: other,
        role: viewer,
    };
    assert_eq!(database.execute(&caller, &give).await, Ok(()));
    let more = edit(viewer, &["shop.view", "shop.edit"]);
    assert!(database.execute(&caller, &more).await.is_ok());
    // Removing a permission that they do not have is allowed too.
    let less = edit(refunds, &[]);
    assert!(database.execute(&caller, &less).await.is_ok());
    let remove = RemoveRole { role: viewer };
    assert_eq!(database.execute(&caller, &remove).await, Ok(()));
    let result = database.execute(&Caller::staff(other), &Work::<0>).await;
    assert_eq!(result, refused("shop.view"));
}

#[sqlx::test(migrations = false)]
async fn only_an_owner_can_change_an_owner(db: PgPool) {
    let database = prepare(&db).await;
    let owner_role = owner_role(&db).await;
    let all: Vec<_> = SAMPLE.iter().map(Permission::name).collect();
    let all = [all, vec![MANAGE.name(), "kernel.maintain"]].concat();
    // This manager has every permission, and is still not an owner.
    let manager = role(&database, "Manager", &all).await;
    let me = staff(&database, &[manager]).await;
    let caller = Caller::staff(me);
    let [anna, bo] = [staff(&database, &[]).await, staff(&database, &[]).await];
    for person in [anna, bo] {
        give(&database, person, &[owner_role, manager]).await;
    }
    let no = || refused::<()>("owner");
    let make = |caller| GiveRole {
        caller,
        role: owner_role,
    };
    let take = |caller, role| TakeRole { caller, role };
    assert_eq!(database.execute(&caller, &make(me)).await, no());
    let name = "Me".to_owned();
    let new_owner = database.execute(&caller, &AddOwner { name }).await;
    assert_eq!(new_owner.map(|_| ()), no());
    for role in [owner_role, manager] {
        let result = database.execute(&caller, &take(anna, role)).await;
        assert_eq!(result, no());
        let again = GiveRole { caller: anna, role };
        assert_eq!(database.execute(&caller, &again).await, no());
    }
    let off = SwitchOff { caller: anna };
    assert_eq!(database.execute(&caller, &off).await, no());
    run(&database, SwitchOff { caller: anna }).await;
    let on = SwitchOn { caller: anna };
    assert_eq!(database.execute(&caller, &on).await, no());

    // `bo` is now the last active owner. Not even the system can remove them.
    let last = CommandError::Conflict("the last active owner must stay");
    let owner = Caller::staff(bo);
    for caller in [&owner, &SYSTEM] {
        let result = database.execute(caller, &SwitchOff { caller: bo }).await;
        assert_eq!(result, Err(last.clone()));
        let result = database.execute(caller, &take(bo, owner_role)).await;
        assert_eq!(result, Err(last.clone()));
    }
    // An owner who is switched off does not count, and can be removed.
    let result = database.execute(&owner, &take(anna, owner_role)).await;
    assert_eq!(result, Ok(()));
    assert_eq!(database.execute(&owner, &make(me)).await, Ok(()));
    let off = SwitchOff { caller: bo };
    assert_eq!(database.execute(&caller, &off).await, Ok(()));

    // The role itself is fixed, and only for staff.
    let robot = agent(&database, me, &[]).await;
    for target in [app(&database, &[]).await, robot] {
        let error = database.execute(&SYSTEM, &make(target)).await.unwrap_err();
        assert_eq!(error, CommandError::Conflict("only staff can be owners"));
    }
    let edit = EditRole {
        role: owner_role,
        version: Version::new(1),
        name: "Owner".to_owned(),
        permissions: vec![],
    };
    let fixed = CommandError::Conflict("the owner role cannot be changed");
    let result = database.execute(&SYSTEM, &edit).await;
    assert_eq!(result, Err(fixed.clone()));
    let remove = RemoveRole { role: owner_role };
    assert_eq!(database.execute(&SYSTEM, &remove).await, Err(fixed));
}

/// Lets a caller use every command that manages access, inside a public one.
struct Around<C>(C);

impl<C: Command> Command for Around<C> {
    const NAME: &'static str = "shop.around";
    const ACCESS: Access = Access::Public;
    type Output = C::Output;
    async fn run(&self, tx: &mut Tx) -> Result<C::Output, CommandError> {
        tx.run(&self.0).await
    }
}

async fn try_both<C: Command + Clone>(database: &Database, caller: &Caller, command: C) {
    let no = || refused::<()>(MANAGE.name());
    let direct = database.execute(caller, &command).await.map(|_| ());
    assert_eq!(direct, no(), "{} {caller}", C::NAME);
    let around = database.execute(caller, &Around(command)).await;
    assert_eq!(around.map(|_| ()), no(), "around {} {caller}", C::NAME);
}

#[sqlx::test(migrations = false)]
async fn an_agent_cannot_manage_access_at_all(db: PgPool) {
    let database = prepare(&db).await;
    let name = || "New".to_owned();
    let owner = run(&database, AddOwner { name: name() }).await;
    let manager = role(&database, "Manager", &[MANAGE.name()]).await;
    let robot = agent(&database, owner, &[manager]).await;
    let (robot_caller, key) = sign_in(&database, robot).await;
    for caller in [&robot_caller, &Caller::visitor("1")] {
        let (days, permissions) = (1, vec![]);
        try_both(&database, caller, AddStaff { name: name() }).await;
        try_both(&database, caller, AddApp { name: name() }).await;
        let add = AddAgent {
            name: name(),
            works_for: owner,
            days,
        };
        try_both(&database, caller, add).await;
        try_both(&database, caller, AddOwner { name: name() }).await;
        try_both(&database, caller, SwitchOff { caller: robot }).await;
        try_both(&database, caller, SwitchOn { caller: robot }).await;
        try_both(&database, caller, RenewAgent { agent: robot, days }).await;
        let add = AddRole {
            name: name(),
            permissions: permissions.clone(),
        };
        try_both(&database, caller, add).await;
        let edit = EditRole {
            role: manager,
            version: Version::new(1),
            name: name(),
            permissions,
        };
        try_both(&database, caller, edit).await;
        try_both(&database, caller, RemoveRole { role: manager }).await;
        let (target, role) = (robot, manager);
        let give = GiveRole {
            caller: target,
            role,
        };
        try_both(&database, caller, give).await;
        let take = TakeRole {
            caller: target,
            role,
        };
        try_both(&database, caller, take).await;
        let create = CreateKey {
            caller: target,
            days: None,
        };
        try_both(&database, caller, create).await;
        try_both(&database, caller, CancelKey { key }).await;
    }
    // An app with the permission can.
    let (admin, _) = sign_in(&database, app(&database, &[manager]).await).await;
    assert!(
        database
            .execute(&admin, &AddApp { name: name() })
            .await
            .is_ok()
    );
}

#[sqlx::test(migrations = false)]
async fn two_owners_who_remove_each_other_leave_one(db: PgPool) {
    let database = prepare(&db).await;
    let role = owner_role(&db).await;
    let [a, b] = [
        staff(&database, &[role]).await,
        staff(&database, &[role]).await,
    ];
    let last = CommandError::Conflict("the last active owner must stay");
    let mut refusals = [0, 0];
    for round in 0..1000 {
        let (anna, bo) = (Caller::staff(a), Caller::staff(b));
        let off = SwitchOff { caller: b };
        let take = TakeRole { caller: a, role };
        let also_off = SwitchOff { caller: a };
        let first = database.execute(&anna, &off);
        let second = async {
            if round % 2 == 0 {
                database.execute(&bo, &take).await
            } else {
                database.execute(&bo, &also_off).await
            }
        };
        let (first, second) = tokio::join!(first, second);
        let owners = "SELECT count(*) FROM access.caller c
            JOIN access.caller_role g ON g.caller_id = c.id
            JOIN access.role r ON r.id = g.role_id WHERE r.owner AND c.active";
        let results = [first, second];
        assert_eq!(number(&db, owners).await, 1, "round {round} {results:?}");
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        for (count, result) in refusals.iter_mut().zip(results) {
            if let Err(error) = result {
                // The other one came too late, or was no longer active or an owner.
                let late = matches!(
                    error,
                    CommandError::UnknownCaller | CommandError::NotAllowed(_)
                );
                assert!(late || error == last, "round {round} {error:?}");
                *count += u32::from(error == last);
            }
        }
        run(&database, SwitchOn { caller: a }).await;
        run(&database, SwitchOn { caller: b }).await;
        give(&database, a, &[role]).await;
    }
    // The dangerous moment really happened.
    assert!(refusals[0] + refusals[1] >= 20, "{refusals:?}");
}

#[sqlx::test(migrations = false)]
async fn changes_of_access_are_in_the_change_log_and_input_is_checked(db: PgPool) {
    let database = prepare(&db).await;
    let viewer = role(&database, "Viewer", &["shop.view", "shop.view"]).await;
    let stock = app(&database, &[viewer]).await;
    // Nothing changes the second time.
    give(&database, stock, &[viewer]).await;
    let (_, key) = sign_in(&database, stock).await;
    run(&database, CancelKey { key }).await;
    run(&database, CancelKey { key }).await;
    run(&database, SwitchOff { caller: stock }).await;
    run(&database, SwitchOn { caller: stock }).await;
    run(&database, RemoveRole { role: viewer }).await;
    let entries: Vec<(String, String)> =
        sqlx::query_as("SELECT kind, action FROM kernel.change ORDER BY id")
            .fetch_all(&db)
            .await
            .unwrap();
    let entries: Vec<_> = entries
        .iter()
        .map(|(kind, action)| (kind.as_str(), action.as_str()))
        .collect();
    let caller = "access.caller";
    assert_eq!(
        entries,
        [
            ("access.role", "created"),
            (caller, "created"),
            (caller, "edited"),
            (caller, "edited"),
            (caller, "edited"),
            (caller, "switched_off"),
            (caller, "switched_on"),
            ("access.role", "removed"),
        ]
    );

    let person = staff(&database, &[]).await;
    let add = |name: &str, works_for, days| AddAgent {
        name: name.to_owned(),
        works_for,
        days,
    };
    for (command, kind) in [
        (add("", person, 1), "invalid_input"),
        (add(&"x".repeat(101), person, 1), "invalid_input"),
        (add("a\0", person, 1), "invalid_input"),
        (add("a", person, 0), "invalid_input"),
        (add("a", person, 366), "invalid_input"),
        (add("a", stock, 1), "not_found"),
    ] {
        let error = database.execute(&SYSTEM, &command).await.unwrap_err();
        assert_eq!(error.kind(), kind, "{command:?}");
    }
    let year = add(&"é".repeat(100), person, 365);
    assert!(database.execute(&SYSTEM, &year).await.is_ok());
    let renew = RenewAgent {
        agent: person,
        days: 1,
    };
    let error = database.execute(&SYSTEM, &renew).await.unwrap_err();
    assert_eq!(error, CommandError::NotFound("agent"));
    let copy = AddRole {
        name: "OWNER".to_owned(),
        permissions: vec![],
    };
    let error = database.execute(&SYSTEM, &copy).await.unwrap_err();
    assert_eq!(error, CommandError::Conflict("another role has this name"));
}

#[sqlx::test(migrations = false)]
async fn an_expired_agent_works_again_after_it_is_renewed(db: PgPool) {
    let database = prepare(&db).await;
    let viewer = role(&database, "Viewer", &["shop.view"]).await;
    let person = staff(&database, &[viewer]).await;
    let robot = agent(&database, person, &[viewer]).await;
    let (caller, _) = sign_in(&database, robot).await;
    sqlx::raw_sql("UPDATE access.caller SET expires_at = now() WHERE kind = 'agent'")
        .execute(&db)
        .await
        .unwrap();
    let result = database.execute(&caller, &Work::<0>).await;
    assert_eq!(result, Err(CommandError::UnknownCaller));
    let (agent, days) = (robot, 10);
    run(&database, RenewAgent { agent, days }).await;
    assert_eq!(database.execute(&caller, &Work::<0>).await, Ok(()));
    let left = "SELECT count(*) FROM access.caller
        WHERE expires_at BETWEEN now() + interval '9 days' AND now() + interval '11 days'";
    assert_eq!(number(&db, left).await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_check_adds_less_than_a_millisecond(db: PgPool) {
    let database = prepare(&db).await;
    let viewer = role(&database, "Viewer", &["shop.view"]).await;
    let person = staff(&database, &[viewer]).await;
    let (robot, _) = sign_in(&database, agent(&database, person, &[viewer]).await).await;
    let mut rounds = Vec::new();
    // Other tests use the same processors. They can only make it look slower, so one good round is enough, and the fastest time of
    // each kind counts. A check that is really slow is slow in every round.
    for _ in 0..5 {
        let mut fastest = [Duration::MAX; 2];
        for _ in 0..200 {
            let start = Instant::now();
            database.execute(&SYSTEM, &Around(Work::<0>)).await.unwrap();
            fastest[0] = fastest[0].min(start.elapsed());
            let start = Instant::now();
            database.execute(&robot, &Work::<0>).await.unwrap();
            fastest[1] = fastest[1].min(start.elapsed());
        }
        rounds.push(fastest);
        if fastest[1] < fastest[0] + Duration::from_millis(1) {
            return;
        }
    }
    panic!("without the check and with it: {rounds:?}");
}

#[sqlx::test(migrations = false)]
async fn a_key_counts_only_for_its_own_caller(db: PgPool) {
    let database = prepare(&db).await;
    let viewer = role(&database, "Viewer", &["shop.view"]).await;
    let (one, two) = (
        app(&database, &[viewer]).await,
        app(&database, &[viewer]).await,
    );
    let (_, key) = sign_in(&database, one).await;
    let gatekeeper = AccessControl.gatekeeper().unwrap();
    for (caller, known) in [(one, true), (two, false)] {
        let question = Question {
            caller,
            key: Some(key),
            sign_in: None,
            permission: Some("shop.view"),
        };
        let mut connection = db.acquire().await.unwrap();
        let decision = gatekeeper.ask(&mut connection, question).await.unwrap();
        assert_eq!((decision.known, decision.allowed), (known, known));
    }
}

#[sqlx::test(migrations = false)]
async fn a_sign_in_counts_only_for_its_own_staff_member(db: PgPool) {
    let database = prepare(&db).await;
    let viewer = role(&database, "Viewer", &["shop.view"]).await;
    let one = staff(&database, &[viewer]).await;
    let two = staff(&database, &[viewer]).await;
    let sql = "INSERT INTO access.session (caller_id, fingerprint, expires_at)
         VALUES ($1, 'x', now() + interval '1 hour') RETURNING id";
    let sign_in: i64 = sqlx::query_scalar(sql)
        .bind(one)
        .fetch_one(&db)
        .await
        .unwrap();
    let gatekeeper = AccessControl.gatekeeper().unwrap();
    for (caller, key, known) in [(one, None, true), (two, None, false), (one, Some(1), false)] {
        let question = Question {
            caller,
            key,
            sign_in: Some(sign_in),
            permission: Some("shop.view"),
        };
        let mut connection = db.acquire().await.unwrap();
        let decision = gatekeeper.ask(&mut connection, question).await.unwrap();
        assert_eq!((decision.known, decision.allowed), (known, known));
    }
}
