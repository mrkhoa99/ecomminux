//! Copies of images from real workers, which are killed. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::convert::Infallible;
use std::time::Duration;

use bytes::Bytes;
use catalog::Catalog;
use catalog::api::{CreateProduct, ImageChange, PRODUCT_IMAGE, SetImages};
use ecomminux_files::{Files, Storage};
use ecomminux_kernel::Registry;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::{Database, Version};
use futures_util::stream;
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use support::{Copy, url};
use tokio::time::sleep;

const CALLERS: u64 = 4;
const ROUNDS: u64 = 40;
const KILLS: usize = 24;

static TEST: Caller = Caller::system("test");

fn random(state: &mut u64, below: u64) -> u64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963);
    (*state >> 33) % below
}

async fn number(db: &PgPool, sql: &str) -> i64 {
    let query = sqlx::query_scalar(AssertSqlSafe(sql.to_owned()));
    query.fetch_one(db).await.unwrap()
}

/// Adds up to 4 photos to its product in each round, and removes some others.
async fn edit_images(database: Database, files: Files, caller: u64) {
    let photo = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../framework/files/tests/images/wide.jpg"
    );
    let photo = Bytes::from(std::fs::read(photo).unwrap());
    let product: CreateProduct = serde_json::from_value(serde_json::json!({
        "name": "Mug", "variants": [{"sku": format!("mug-{caller}")}]
    }))
    .unwrap();
    let id = database.execute(&TEST, &product).await.unwrap().id;
    let (mut state, mut version, mut ids) = (caller + 1, Version::new(1), Vec::new());
    for _ in 0..ROUNDS {
        ids.retain(|_| random(&mut state, 5) > 0);
        let kept = ids.iter().map(|id| ImageChange {
            id: Some(*id),
            ..ImageChange::default()
        });
        let mut images: Vec<_> = kept.collect();
        for _ in 0..random(&mut state, 5) {
            let body = stream::iter([Ok::<_, Infallible>(photo.clone())]);
            let sent = files.send(&database, &TEST, &PRODUCT_IMAGE, "a.jpg", None, body);
            images.push(ImageChange {
                file: Some(sent.await.unwrap().id),
                ..ImageChange::default()
            });
        }
        let set = SetImages {
            id,
            version,
            images,
        };
        let saved = database.execute(&TEST, &set).await.unwrap();
        version = saved.version;
        ids = saved.images;
        sleep(Duration::from_millis(100 + random(&mut state, 200))).await;
    }
}

/// SC-003.
#[sqlx::test]
async fn killed_workers_leave_no_image_without_copies(db: PgPool) {
    let folder = std::env::temp_dir().join(format!("start-copies-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let folder_name = folder.to_str().unwrap().to_owned();
    let url = url(&db);
    let start = || {
        let arguments = ["--role=worker", "--files", &folder_name];
        let copy = Copy::start(&url, "catalog", &arguments);
        copy.port("operator");
        copy
    };
    let mut workers = vec![start(), start(), start()];
    workers[0].wait_until_ready();
    let registry = Registry::new(vec![Box::new(Catalog)]).unwrap();
    let database = Database::new((*db.connect_options()).clone(), &registry);
    let files = Files::new(&registry, Storage::new(&folder_name, None).unwrap());
    let callers: Vec<_> = (0..CALLERS)
        .map(|caller| tokio::spawn(edit_images(database.clone(), files.clone(), caller)))
        .collect();
    let (mut state, mut in_the_middle) = (7, 0);
    for kill in 0..KILLS {
        sleep(Duration::from_millis(random(&mut state, 600))).await;
        // Dropping the old one kills it.
        workers[kill % 3] = start();
        let lost = "SELECT count(*) FROM kernel.job WHERE state = 'running'";
        in_the_middle += i64::from(number(&db, lost).await > 0);
        // Nobody waits for a minute here.
        if kill % 3 == 2 {
            let sql = "UPDATE kernel.job SET next_at = now() WHERE state = 'running'";
            sqlx::raw_sql(sql).execute(&db).await.unwrap();
        }
    }
    for caller in callers {
        caller.await.unwrap();
    }
    let left = "SELECT (SELECT count(*) FROM kernel.job)
        + (SELECT count(*) FROM catalog.product_image WHERE copies_asked = 0)";
    // A busy computer needs longer than the usual few seconds.
    for _ in 0..600 {
        if number(&db, left).await == 0 {
            break;
        }
        let sql = "UPDATE kernel.job SET next_at = now()
            WHERE state = 'running' AND next_at < now() + interval '55 seconds'";
        sqlx::raw_sql(sql).execute(&db).await.unwrap();
        sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(number(&db, left).await, 0);

    sqlx::raw_sql("UPDATE kernel.file SET unused_since = unused_since - interval '25 hours'")
        .execute(&db)
        .await
        .unwrap();
    let removed = files.clean(&database).await.unwrap();
    let images = number(&db, "SELECT count(*) FROM catalog.product_image").await;
    assert!(images > 10, "{images}");
    let complete = "SELECT count(*) FROM catalog.product_image i WHERE (
        SELECT array_agg(c.width ORDER BY c.width) FROM kernel.file c WHERE c.copy_of = i.file_id
    ) = '{320, 640, 1000}'";
    assert_eq!(number(&db, complete).await, images);
    // Each image and its 3 copies, and nothing else.
    let rows = number(&db, "SELECT count(*) FROM kernel.file").await;
    assert_eq!(rows, images * 4);
    let checked = files.check(&database, |problem| panic!("{problem}")).await;
    assert_eq!(checked, Ok(u64::try_from(rows).unwrap()));
    let entries = std::fs::read_dir(&folder).unwrap();
    let entries = entries.map(|entry| match entry.unwrap().path() {
        path if path.is_dir() => std::fs::read_dir(path).unwrap().count(),
        _ => 1,
    });
    assert_eq!(i64::try_from(entries.sum::<usize>()).unwrap(), rows);
    println!("{images} images, {removed} files removed, {in_the_middle} kills during a job");
    assert!(in_the_middle > 0);
    drop(workers);
    std::fs::remove_dir_all(folder).unwrap();
}
