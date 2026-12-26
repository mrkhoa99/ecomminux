//! What a command can do with files, without the bytes.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use ecomminux_kernel::access::{Access, AddRole, AddStaff, Caller, GiveRole, Permission};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::file::{Accept, File, FileKind, FileType, MB};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use sqlx::postgres::PgPool;
use tokio::task::JoinSet;

static TEST: Caller = Caller::system("test");
const EDIT: Permission = Permission::new("shop.edit", "Edit");
const PHOTO: FileKind = FileKind::new("shop.photo", &EDIT, &[FileType::Png], MB);
const PAPER: FileKind = FileKind::new("shop.paper", &EDIT, &[FileType::Pdf], MB);

struct Shop;

const NONE: [i64; 0] = [];

impl Module for Shop {
    fn name(&self) -> &'static str {
        "shop"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[EDIT]
    }
    fn file_kinds(&self) -> Vec<Accept> {
        vec![Accept::public(PHOTO), Accept::public(PAPER)]
    }
}

struct Use(FileKind, i64);
struct Release(FileKind, i64);
/// Uses a file, and then fails.
struct UseAndFail(i64);

impl Command for Use {
    const NAME: &'static str = "shop.use";
    const ACCESS: Access = Access::Public;
    type Output = File;
    async fn run(&self, tx: &mut Tx) -> Result<File, CommandError> {
        tx.nothing_to_record();
        tx.use_file(&self.0, "photo", self.1).await
    }
}

impl Command for Release {
    const NAME: &'static str = "shop.release";
    const ACCESS: Access = Access::Public;
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        tx.release_file(&self.0, self.1).await
    }
}

impl Command for UseAndFail {
    const NAME: &'static str = "shop.use_and_fail";
    const ACCESS: Access = Access::Public;
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.use_file(&PHOTO, "photo", self.0).await?;
        Err(CommandError::Conflict("no"))
    }
}

async fn database(db: &PgPool) -> Database {
    let registry = Registry::new(vec![Box::new(Shop)]).unwrap();
    let options = db.connect_options();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    Database::new((*options).clone(), &registry)
}

async fn send(database: &Database, caller: &Caller) -> i64 {
    let file = database.begin_file(caller, &PHOTO, "a.png").await.unwrap();
    finish(database, caller, file.id).await.unwrap();
    file.id
}

async fn finish(database: &Database, caller: &Caller, id: i64) -> Result<File, CommandError> {
    database
        .finish_file(caller, id, "image/png", 9, &[7; 32], None)
        .await
}

/// Moves the time of all files back, because a test cannot wait for a day.
async fn wait(db: &PgPool, hours: i32) {
    sqlx::query("UPDATE kernel.file SET unused_since = unused_since - make_interval(hours => $1)")
        .bind(hours)
        .execute(db)
        .await
        .unwrap();
}

async fn uses(db: &PgPool, id: i64) -> Option<(i32, bool)> {
    sqlx::query_as("SELECT uses, unused_since IS NULL FROM kernel.file WHERE id = $1")
        .bind(id)
        .fetch_optional(db)
        .await
        .unwrap()
}

/// A clean-up without a storage.
async fn clean(database: &Database) -> Vec<i64> {
    let files = database.take_unused_files().await.unwrap();
    let ids: Vec<_> = files.iter().map(|file| file.id).collect();
    database.forget_files(&ids).await.unwrap();
    ids
}

fn is_refused(result: Result<File, CommandError>) -> bool {
    let Err(CommandError::Invalid(problems)) = result else {
        return false;
    };
    let problems: Vec<_> = problems.iter().map(|p| (&*p.field, p.code)).collect();
    problems == [("photo", "not_found")]
}

#[sqlx::test]
async fn a_file_is_kept_while_it_is_used(db: PgPool) {
    let database = database(&db).await;
    let id = send(&database, &TEST).await;
    let file = database.execute(&TEST, &Use(PHOTO, id)).await.unwrap();
    assert_eq!((file.id, file.size), (id, 9));
    assert_eq!((&*file.name, &*file.media_type), ("a.png", "image/png"));
    assert!(file.address.starts_with("/files/") && file.address.len() == 39);
    database.execute(&TEST, &Use(PHOTO, id)).await.unwrap();
    assert_eq!(uses(&db, id).await, Some((2, true)));
    wait(&db, 100).await;
    assert_eq!(clean(&database).await, NONE);

    // It is still there after one of two uses, and for a day after the last one.
    let release = Release(PHOTO, id);
    database.execute(&TEST, &release).await.unwrap();
    wait(&db, 100).await;
    assert_eq!(clean(&database).await, NONE);
    database.execute(&TEST, &release).await.unwrap();
    wait(&db, 23).await;
    assert_eq!(clean(&database).await, NONE);
    assert_eq!(database.files(&[id]).await.unwrap(), [file]);
    wait(&db, 2).await;
    assert_eq!(clean(&database).await, [id]);
    assert_eq!(database.files(&[id]).await.unwrap(), []);
    // More releases than uses are a mistake in the module.
    let id = send(&database, &TEST).await;
    let wrong = database.execute(&TEST, &Release(PHOTO, id)).await;
    assert_eq!(wrong.unwrap_err().kind(), "internal");
}

#[sqlx::test]
async fn only_a_complete_file_of_the_same_kind_and_caller_is_used(db: PgPool) {
    let database = database(&db).await;
    let staff = AddStaff { name: "Bo".into() };
    let bo = Caller::staff(database.execute(&TEST, &staff).await.unwrap());
    let refused = database.begin_file(&bo, &PHOTO, "a.png").await;
    let missing = CommandError::NotAllowed("shop.edit".into());
    assert_eq!(refused.unwrap_err(), missing);
    let role = AddRole {
        name: "Editor".into(),
        permissions: vec!["shop.edit".into()],
    };
    let role = database.execute(&TEST, &role).await.unwrap();
    let caller = bo.id().unwrap();
    let give = GiveRole { caller, role };
    database.execute(&TEST, &give).await.unwrap();

    let unfinished = database.begin_file(&bo, &PHOTO, "a.png").await.unwrap().id;
    assert!(is_refused(
        database.execute(&bo, &Use(PHOTO, unfinished)).await
    ));
    // Nobody else can finish it.
    assert!(finish(&database, &TEST, unfinished).await.is_err());
    finish(&database, &bo, unfinished).await.unwrap();
    let id = unfinished;
    assert!(is_refused(database.execute(&TEST, &Use(PHOTO, id)).await));
    assert!(is_refused(database.execute(&bo, &Use(PAPER, id)).await));
    assert!(is_refused(database.execute(&bo, &Use(PHOTO, id + 1)).await));
    assert_eq!(uses(&db, id).await, Some((0, false)));
    database.execute(&bo, &Use(PHOTO, id)).await.unwrap();
}

#[sqlx::test]
async fn a_failed_command_uses_nothing(db: PgPool) {
    let database = database(&db).await;
    let id = send(&database, &TEST).await;
    let failed = database.execute(&TEST, &UseAndFail(id)).await;
    assert_eq!(failed, Err(CommandError::Conflict("no")));
    assert_eq!(uses(&db, id).await, Some((0, false)));
    database.execute(&TEST, &Use(PHOTO, id)).await.unwrap();
}

#[sqlx::test]
async fn a_stopped_clean_up_is_continued(db: PgPool) {
    let database = database(&db).await;
    let mut ids = vec![send(&database, &TEST).await];
    let unfinished = database.begin_file(&TEST, &PHOTO, "a.png").await.unwrap();
    ids.push(unfinished.id);
    database.save_upload(unfinished.id, "u1").await.unwrap();
    wait(&db, 25).await;
    // Stopped after the first step.
    let key = database.stored_files(0).await.unwrap()[0].key.clone();
    assert_eq!(database.take_unused_files().await.unwrap().len(), 2);
    // Its bytes may already be gone, so nobody can read it.
    assert!(database.stored_file(&key).await.unwrap().is_none());
    assert!(database.stored_files(0).await.unwrap().is_empty());
    for &id in &ids {
        assert!(is_refused(database.execute(&TEST, &Use(PHOTO, id)).await));
    }
    assert!(finish(&database, &TEST, unfinished.id).await.is_err());
    let again = database.take_unused_files().await.unwrap();
    let upload = again.iter().find(|file| file.id == unfinished.id).unwrap();
    assert_eq!(upload.upload.as_deref(), Some("u1"));
    let mut cleaned = clean(&database).await;
    cleaned.sort_unstable();
    assert_eq!(cleaned, ids);
}

#[sqlx::test]
async fn giving_up_never_touches_a_sent_file(db: PgPool) {
    let database = database(&db).await;
    let id = send(&database, &TEST).await;
    // The answer of the last step can be lost, and then the sender does not know that it was saved.
    assert!(database.give_up_file(id).await.unwrap().is_none());
    database.forget_files(&[id]).await.unwrap();
    database.execute(&TEST, &Use(PHOTO, id)).await.unwrap();
}

#[sqlx::test]
async fn a_command_and_a_clean_up_at_the_same_moment(db: PgPool) {
    let database = database(&db).await;
    let mut kept = 0;
    let mut removed = 0;
    for _ in 0..15 {
        let mut ids = Vec::new();
        for _ in 0..20 {
            ids.push(send(&database, &TEST).await);
        }
        wait(&db, 25).await;
        let mut commands = JoinSet::new();
        for id in ids {
            let database = database.clone();
            commands.spawn(async move {
                let used = database.execute(&TEST, &Use(PHOTO, id)).await;
                (id, used)
            });
        }
        let (first, second) = tokio::join!(clean(&database), clean(&database));
        while let Some(result) = commands.join_next().await {
            let (id, used) = result.unwrap();
            let cleaned = first.contains(&id) || second.contains(&id);
            if used.is_ok() {
                assert!(!cleaned, "a used file was removed");
                assert_eq!(uses(&db, id).await, Some((1, true)));
                kept += 1;
            } else {
                assert!(is_refused(used));
                assert_eq!(uses(&db, id).await, None, "a refused file is gone");
                removed += 1;
            }
        }
    }
    println!("kept {kept}, removed {removed}");
    assert!(kept > 0 && removed > 0, "both must happen in this test");
}
