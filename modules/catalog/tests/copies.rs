//! Smaller copies of images, made by a real worker. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use audit::Audit;
use axum::body::Bytes;
use catalog::Catalog;
use catalog::api::{AddCategory, PRODUCT_IMAGE, PlaceProducts};
use ecomminux_files::{Files, Storage};
use ecomminux_kernel::Registry;
use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_worker::Worker;
use futures_util::{TryStreamExt, stream};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, TEST, book, number, shop, text};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::sleep;

static NUMBER: AtomicU32 = AtomicU32::new(0);

/// A shop with a real storage.
struct Studio {
    shop: Shop,
    files: Files,
    folder: PathBuf,
    db: PgPool,
}

/// A worker that runs until the end of the test.
struct Working {
    stop: watch::Sender<bool>,
    ended: JoinHandle<()>,
}

impl Working {
    async fn stop(self) {
        self.stop.send_replace(true);
        self.ended.await.unwrap();
    }
}

impl Drop for Studio {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

async fn studio(db: &PgPool) -> Studio {
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let name = format!("catalog-copies-{}-{number}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir(&folder).unwrap();
    let storage = Storage::new(folder.to_str().unwrap(), None).unwrap();
    let shop = shop(db).await;
    let files = Files::new(&registry(), storage);
    Studio {
        shop,
        files,
        folder,
        db: db.clone(),
    }
}

fn registry() -> Registry {
    Registry::new(vec![Box::new(Audit), Box::new(Catalog)]).unwrap()
}

fn image(name: &str) -> Vec<u8> {
    let folder = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../framework/files/tests/images"
    );
    std::fs::read(format!("{folder}/{name}")).unwrap()
}

impl Studio {
    fn start(&self) -> Working {
        let options = self.db.connect_options();
        let database = Database::new((*options).clone(), &registry());
        let worker = Worker::new(database, &registry()).with_files(Arc::new(self.files.clone()));
        let (stop, stopped) = watch::channel(false);
        let ended = tokio::spawn(async move { worker.run(stopped).await });
        Working { stop, ended }
    }

    async fn send(&self, name: &str, bytes: Vec<u8>) -> i64 {
        let body = stream::iter([Ok::<_, Infallible>(Bytes::from(bytes))]);
        let sent = self
            .files
            .send(&self.shop.database, &TEST, &PRODUCT_IMAGE, name, None, body);
        sent.await.unwrap().id
    }

    async fn photo(&self, name: &str) -> i64 {
        self.send(name, image(name)).await
    }

    /// Gives a product these new images.
    async fn save(&self, product: i64, files: &[i64]) {
        let images = files.iter().map(|file| json!({"file": file.to_string()}));
        let images = images.collect();
        self.shop.set_images(product, images).await.unwrap();
    }

    async fn count(&self, sql: &'static str) -> i64 {
        let count = sqlx::query_scalar(sql);
        count.fetch_one(self.shop.database.read()).await.unwrap()
    }

    /// Waits until all images were noticed, and all jobs are done.
    async fn wait(&self) {
        let left = "SELECT (SELECT count(*) FROM kernel.job)
            + (SELECT count(*) FROM catalog.product_image WHERE copies_asked = 0)";
        for _ in 0..300 {
            if self.count(left).await == 0 {
                return;
            }
            sleep(Duration::from_millis(50)).await;
        }
        panic!("{} are left", self.count(left).await);
    }

    async fn run<C: Command>(
        &self,
        caller: &Caller,
        command: &C,
    ) -> Result<C::Output, CommandError> {
        self.shop.database.execute(caller, command).await
    }

    /// The width and height of the copies of each image.
    async fn copies(&self, product: i64) -> Vec<Vec<(i64, i64)>> {
        let product = self.shop.read(product).await;
        let images = product["images"]["items"].as_array().unwrap().iter();
        images.map(sizes).collect()
    }

    async fn clean_after_a_day(&self) -> u64 {
        let sql = "UPDATE kernel.file SET unused_since = unused_since - interval '25 hours'";
        sqlx::raw_sql(sql).execute(&self.db).await.unwrap();
        self.files.clean(&self.shop.database).await.unwrap()
    }

    /// Rows in the table, and files in the folder.
    async fn kept(&self) -> (i64, usize) {
        let files = std::fs::read_dir(&self.folder).unwrap();
        let files = files.map(|entry| match entry.unwrap().path() {
            path if path.is_dir() => std::fs::read_dir(path).unwrap().count(),
            _ => 1,
        });
        (
            self.count("SELECT count(*) FROM kernel.file").await,
            files.sum(),
        )
    }
}

fn sizes(image: &Value) -> Vec<(i64, i64)> {
    let copies = image["copies"].as_array().unwrap().iter();
    let size = |copy: &Value| (copy["width"].as_i64(), copy["height"].as_i64());
    let size = |copy| (size(copy).0.unwrap(), size(copy).1.unwrap());
    copies.map(size).collect()
}

const WIDE: [(i64, i64); 3] = [(320, 160), (640, 320), (1000, 500)];

// Stories 1 and 2
#[sqlx::test]
async fn copies_appear_a_moment_later(db: PgPool) {
    let studio = studio(&db).await;
    let shop = &studio.shop;
    let working = studio.start();
    let id = shop.create(book("a")).await.unwrap().id;
    let category = shop.run::<AddCategory>(json!({"name": "Books"})).await;
    let category = category.unwrap().id;
    let place = json!({"id": category.to_string(), "put": [id.to_string()]});
    shop.run::<PlaceProducts>(place).await.unwrap();
    let files = [
        studio.photo("wide.jpg").await,
        studio.photo("turned.jpg").await,
    ];
    studio.save(id, &files).await;
    // Nobody waits for them.
    assert_eq!(studio.copies(id).await, [vec![], vec![]]);
    let before = shop.read(id).await;

    studio.wait().await;
    assert_eq!(studio.copies(id).await, [WIDE.to_vec(), vec![(40, 60)]]);
    let mut after = shop.read(id).await;
    let main = after["images"]["items"][0].clone();
    for image in after["images"]["items"].as_array_mut().unwrap() {
        image["copies"] = json!([]);
    }
    // Nothing else is different, also not the version.
    assert_eq!(after, before);
    let list = shop.get("/products").await["items"][0]["image"].clone();
    let in_category = shop.get(&format!("/categories/{category}/products")).await;
    for image in [&list, &in_category["items"][0]["image"]] {
        assert_eq!(image["copies"], main["copies"]);
        assert_eq!(image["address"], main["address"]);
    }
    for address in ["images", "values"] {
        let answer = shop.get(&format!("/products/{id}/{address}")).await;
        let items = answer.get("items").unwrap_or(&answer["images"]["items"]);
        assert_eq!(items[0]["copies"], main["copies"], "{address}");
    }

    // Anybody can load them.
    let copy = &main["copies"][1];
    let key = text(&copy["address"]).replace("/files/", "");
    let file = studio.files.find_public(&shop.database, &key).await;
    let file = file.unwrap().unwrap();
    assert_eq!(
        (&*file.name, &*file.media_type),
        ("wide-640.webp", "image/webp")
    );
    let all = 0..u64::try_from(file.size).unwrap();
    let bytes = studio.files.read(&file, all).await.unwrap();
    let bytes: Vec<Bytes> = Box::pin(bytes).try_collect().await.unwrap();
    assert!(bytes.concat().starts_with(b"RIFF"));
    assert!(file.size < 20_000, "{}", file.size);

    // One change for each image. It does not start the work again.
    sleep(Duration::from_millis(1500)).await;
    let changes = shop.changes(id).await;
    let made = changes
        .iter()
        .filter(|action| *action == "image_copies_made");
    assert_eq!(made.count(), 2, "{changes:?}");
    assert_eq!(studio.kept().await, (6, 6));
    assert_eq!(
        studio.files.check(&shop.database, |p| panic!("{p}")).await,
        Ok(6)
    );
    working.stop().await;
}

#[sqlx::test]
async fn an_image_in_two_products_has_the_same_copies(db: PgPool) {
    let studio = studio(&db).await;
    let one = studio.shop.create(book("a")).await.unwrap().id;
    let two = studio.shop.create(book("b")).await.unwrap().id;
    let file = studio.photo("wide.jpg").await;
    studio.save(one, &[file]).await;
    studio.save(two, &[file]).await;
    let _working = studio.start();
    studio.wait().await;
    let image = |product: Value| product["images"]["items"][0]["copies"].clone();
    let (a, b) = (studio.shop.read(one).await, studio.shop.read(two).await);
    assert_eq!(sizes(&json!({"copies": image(a.clone())})), WIDE);
    assert_eq!(image(a), image(b));
    for product in [one, two] {
        let changes = studio.shop.changes(product).await;
        assert!(
            changes.contains(&"image_copies_made".to_owned()),
            "{changes:?}"
        );
        // Kept pages show the image when it is saved, and the copies when they are ready.
        let sql = "SELECT count(*) FROM kernel.cache_clear WHERE $1 = ANY (tags)";
        let clears = sqlx::query_scalar(sql).bind(catalog::api::tags::images(product));
        let clears: i64 = clears.fetch_one(&db).await.unwrap();
        assert_eq!(clears, 2);
    }
}

#[sqlx::test]
async fn an_image_without_copies_is_shown_as_before(db: PgPool) {
    let studio = studio(&db).await;
    let _working = studio.start();
    let id = studio.shop.create(book("a")).await.unwrap().id;
    let mut damaged = image("wide.jpg");
    damaged.truncate(700);
    let files = [
        studio.photo("moving.gif").await,
        studio.photo("plain.avif").await,
        studio.send("damaged.jpg", damaged).await,
    ];
    studio.save(id, &files).await;
    // They are not given up either, because no operator could repair them.
    studio.wait().await;
    let copies = studio.copies(id).await;
    assert_eq!(copies[..2], [vec![], vec![]]);
    assert_eq!(copies.len(), 3);
    let changes = studio.shop.changes(id).await;
    let made = changes
        .iter()
        .filter(|action| *action == "image_copies_made");
    assert_eq!(made.count(), usize::from(!copies[2].is_empty()));
}

// Story 3
#[sqlx::test]
async fn images_from_before_get_copies(db: PgPool) {
    let studio = studio(&db).await;
    let mut old = Vec::new();
    // More than one step of the first run.
    for n in 0..103 {
        let id = studio.shop.create(book(&format!("old-{n}"))).await.unwrap();
        old.push(id.id);
        studio.save(id.id, &[studio.photo("plain.png").await]).await;
    }
    // The first step of the first run waits for this product.
    let mut other = db.begin().await.unwrap();
    sqlx::query("SELECT FROM catalog.product WHERE id = $1 FOR UPDATE")
        .bind(old[0])
        .execute(&mut *other)
        .await
        .unwrap();
    let working = studio.start();
    let waits = "SELECT count(*) FROM pg_stat_activity
        WHERE datname = current_database() AND wait_event_type = 'Lock'";
    for _ in 0..1000 {
        if studio.count(waits).await > 0 {
            break;
        }
        sleep(Duration::from_millis(10)).await;
    }
    assert!(studio.count(waits).await > 0);
    // A new one does not wait for them, although the first run has not come to its end.
    let new = studio.shop.create(book("new")).await.unwrap().id;
    studio.save(new, &[studio.photo("wide.jpg").await]).await;
    other.commit().await.unwrap();
    studio.wait().await;
    assert_eq!(studio.copies(new).await, [WIDE]);
    for id in old {
        assert_eq!(studio.copies(id).await, [[(60, 40)]], "{id}");
    }
    let by = async |job: &str| -> i64 {
        let sql = "SELECT count(*) FROM audit.entry
            WHERE command = 'catalog.connect_copies' AND caller = $1";
        let count = sqlx::query_scalar(sql).bind(format!("system {job}"));
        count.fetch_one(&db).await.unwrap()
    };
    assert_eq!(by("catalog.make_old_copies").await, 103);
    assert_eq!(by("catalog.make_copies").await, 1);
    working.stop().await;
    // The next start does nothing again.
    let _working = studio.start();
    sleep(Duration::from_millis(1500)).await;
    assert_eq!(by("catalog.make_old_copies").await, 103);
}

#[sqlx::test]
async fn copies_go_with_their_image(db: PgPool) {
    let studio = studio(&db).await;
    let working = studio.start();
    let id = studio.shop.create(book("a")).await.unwrap().id;
    let files = [
        studio.photo("wide.jpg").await,
        studio.photo("plain.png").await,
    ];
    studio.save(id, &files).await;
    studio.wait().await;
    assert_eq!(studio.kept().await, (6, 6));
    let images = studio.shop.get(&format!("/products/{id}/images")).await;
    let keep = json!([{"id": images["items"][1]["id"]}]);
    studio.shop.set_images(id, keep).await.unwrap();
    // The original stays for a day, and so do its copies.
    assert_eq!(studio.files.clean(&studio.shop.database).await, Ok(0));
    assert_eq!(studio.kept().await, (6, 6));
    assert_eq!(studio.clean_after_a_day().await, 4);
    assert_eq!(studio.kept().await, (2, 2));
    assert_eq!(studio.copies(id).await, [[(60, 40)]]);
    working.stop().await;

    // An image that is gone before its job runs.
    let file = studio.photo("wide.jpg").await;
    studio.save(id, &[file]).await;
    let ask = "INSERT INTO kernel.job (kind, input)
        VALUES ('catalog.make_copies', json_build_object('file', $1::bigint))";
    for file in [file, 1000] {
        sqlx::query(ask).bind(file).execute(&db).await.unwrap();
    }
    studio.save(id, &[]).await;
    studio.clean_after_a_day().await;
    let _working = studio.start();
    studio.wait().await;
    assert_eq!(studio.kept().await, (0, 0));
}

/// As the last step of a job does it.
struct Connect {
    original: i64,
    copies: Vec<i64>,
}

impl Command for Connect {
    const NAME: &'static str = "test.connect";
    const ACCESS: Access = Access::Public;
    type Output = bool;

    async fn run(&self, tx: &mut Tx) -> Result<bool, CommandError> {
        tx.nothing_to_record();
        let connected = tx.connect_copies(&PRODUCT_IMAGE, self.original, &self.copies);
        connected.await
    }
}

#[sqlx::test]
async fn new_copies_replace_the_old_ones(db: PgPool) {
    let studio = studio(&db).await;
    let id = studio.shop.create(book("a")).await.unwrap().id;
    let original = studio.photo("wide.jpg").await;
    studio.save(id, &[original]).await;
    let connect = async |original, copies: &[i64]| {
        let copies = copies.to_vec();
        studio.run(&TEST, &Connect { original, copies }).await
    };
    let [a, b, c] = [
        studio.photo("plain.webp").await,
        studio.photo("plain.webp").await,
        studio.photo("turned.webp").await,
    ];
    assert_eq!(connect(original, &[a, b]).await, Ok(true));
    assert_eq!(studio.copies(id).await[0].len(), 2);
    assert_eq!(connect(original, &[c]).await, Ok(true));
    assert_eq!(studio.copies(id).await[0].len(), 1);
    // Not the files of others, not twice, and nothing half.
    let d = studio.photo("plain.webp").await;
    let other = Connect {
        original,
        copies: vec![d],
    };
    for result in [
        studio.run(&Caller::system("other"), &other).await,
        connect(original, &[d, c, 1000]).await,
    ] {
        assert!(
            matches!(result, Err(CommandError::Internal(_))),
            "{result:?}"
        );
    }
    assert_eq!(studio.copies(id).await[0].len(), 1);
    // The original and `c` stay.
    assert_eq!(studio.clean_after_a_day().await, 3);
    assert_eq!(studio.kept().await, (2, 2));
    assert_eq!(connect(1000, &[]).await, Ok(false));

    // The clean-up has begun with the original, and was stopped.
    studio.save(id, &[]).await;
    let e = studio.photo("plain.webp").await;
    let take = "UPDATE kernel.file SET unused_since = now() - interval '25 hours' WHERE id = $1";
    sqlx::query(take).bind(original).execute(&db).await.unwrap();
    let taken = studio.shop.database.take_unused_files().await.unwrap();
    assert_eq!(taken.len(), 1);
    assert_eq!(connect(original, &[e]).await, Ok(false));
    studio.clean_after_a_day().await;
    assert_eq!(studio.kept().await, (0, 0));
}

#[sqlx::test]
async fn a_worker_without_files_says_so(db: PgPool) {
    let studio = studio(&db).await;
    let ask =
        "INSERT INTO kernel.job (kind, input) VALUES ('catalog.make_copies', '{\"file\": 1}')";
    sqlx::raw_sql(ask).execute(&db).await.unwrap();
    let worker = Worker::new(studio.shop.database.clone(), &registry());
    assert_eq!(worker.run_waiting_jobs().await, 1);
    let left = studio
        .count("SELECT attempts::bigint FROM kernel.job")
        .await;
    assert_eq!(left, number(&json!("1")));
}
