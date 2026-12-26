//! Loading images from web addresses, with a real worker. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{StatusCode, Uri};
use catalog::Catalog;
use catalog::api::{AddLanguage, EditProduct, PRODUCT_IMAGE, RemoveLanguage, SetProductState};
use ecomminux_files::{Files, Storage};
use ecomminux_kernel::Registry;
use ecomminux_kernel::command::Database;
use ecomminux_worker::Worker;
use futures_util::stream;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, TEST, line_problems, shop, text};
use tokio::net::TcpListener;

static NUMBER: AtomicU32 = AtomicU32::new(0);

/// What a test server answers, and how often each path was asked.
type Answers = (BTreeMap<String, (u16, Vec<u8>)>, BTreeMap<String, u32>);

#[derive(Clone, Default)]
struct Web(Arc<Mutex<Answers>>);

impl Web {
    fn put(&self, path: &str, status: u16, bytes: Vec<u8>) {
        self.0
            .lock()
            .unwrap()
            .0
            .insert(path.to_owned(), (status, bytes));
    }

    /// Since the last time.
    fn asked(&self) -> Vec<(String, u32)> {
        std::mem::take(&mut self.0.lock().unwrap().1)
            .into_iter()
            .collect()
    }
}

async fn answer(State(web): State<Web>, uri: Uri) -> (StatusCode, Vec<u8>) {
    let mut web = web.0.lock().unwrap();
    *web.1.entry(uri.path().to_owned()).or_default() += 1;
    let (status, bytes) = web.0.get(uri.path()).cloned().unwrap_or((404, Vec::new()));
    (StatusCode::from_u16(status).unwrap(), bytes)
}

struct Studio {
    shop: Shop,
    files: Files,
    folder: PathBuf,
    db: PgPool,
    web: Web,
    port: u16,
}

impl Drop for Studio {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn registry() -> Registry {
    Registry::new(vec![Box::new(Catalog)]).unwrap()
}

fn image(name: &str) -> Vec<u8> {
    let folder = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../framework/files/tests/images"
    );
    std::fs::read(format!("{folder}/{name}")).unwrap()
}

/// A photo that is not the same as those with other numbers.
fn photo(number: u8) -> Vec<u8> {
    let mut photo = image("wide.jpg");
    photo.push(number);
    photo
}

/// The server has the photos `/1.jpg` to `/9.jpg`.
async fn studio(db: &PgPool) -> Studio {
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let name = format!("catalog-load-images-{}-{number}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir(&folder).unwrap();
    let storage = Storage::new(folder.to_str().unwrap(), None).unwrap();
    let files = Files::new(&registry(), storage).fetch_also_from(&["127.0.0.1".to_owned()]);
    let web = Web::default();
    for n in 1..=9 {
        web.put(&format!("/{n}.jpg"), 200, photo(n));
    }
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = Router::new().fallback(answer).with_state(web.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    Studio {
        shop: shop(db).await,
        files,
        folder,
        db: db.clone(),
        web,
        port,
    }
}

impl Studio {
    fn address(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}/{path}", self.port)
    }

    /// Runs all waiting jobs.
    async fn work(&self) -> usize {
        let database = Database::new((*self.db.connect_options()).clone(), &registry());
        let worker = Worker::new(database, &registry()).with_files(Arc::new(self.files.clone()));
        worker.run_waiting_jobs().await
    }

    /// The pause after a failure is over.
    async fn wait(&self) {
        self.sql("UPDATE kernel.job SET next_at = now() WHERE state = 'waiting'")
            .await;
    }

    async fn sql(&self, sql: &'static str) {
        sqlx::raw_sql(sql).execute(&self.db).await.unwrap();
    }

    /// Loads one line with these images, and gives the result.
    async fn load(&self, key: &str, images: Value) -> String {
        self.shop.load_one("erp", line(key, images)).await.0
    }

    /// Images with only an address.
    fn plain(&self, paths: &[&str]) -> Value {
        paths
            .iter()
            .map(|path| json!({"address": self.address(path)}))
            .collect()
    }

    /// The names of the files of a product, in their order.
    async fn names(&self, product: i64) -> Vec<String> {
        let sql =
            "SELECT f.name FROM catalog.product_image i JOIN kernel.file f ON f.id = i.file_id
                   WHERE i.product_id = $1 ORDER BY i.place";
        sqlx::query_scalar(sql)
            .bind(product)
            .fetch_all(&self.db)
            .await
            .unwrap()
    }

    async fn images(&self, product: i64) -> Value {
        self.shop.get(&format!("/products/{product}/images")).await
    }

    /// The path, state and code of each missing image.
    async fn missing(&self) -> Vec<(String, String, Option<String>)> {
        let page = self.shop.get("/sources/erp/missing-images").await;
        let items = page["items"].as_array().unwrap().iter();
        let show = |item: &Value| {
            let path = text(&item["address"])
                .rsplit('/')
                .next()
                .unwrap()
                .to_owned();
            (
                path,
                text(&item["state"]),
                item["code"].as_str().map(str::to_owned),
            )
        };
        items.map(show).collect()
    }

    /// Adds a photo as staff do, at this place.
    async fn add_by_hand(&self, product: i64, name: &str, bytes: Vec<u8>, place: usize) {
        let body = stream::iter([Ok::<_, Infallible>(Bytes::from(bytes))]);
        let sent = self
            .files
            .send(&self.shop.database, &TEST, &PRODUCT_IMAGE, name, None, body);
        let file = sent.await.unwrap().id;
        let mut all = self.kept(product).await;
        all.insert(place, json!({"file": file.to_string()}));
        self.shop
            .set_images(product, Value::Array(all))
            .await
            .unwrap();
    }

    async fn kept(&self, product: i64) -> Vec<Value> {
        let images = self.images(product).await;
        let items = images["items"].as_array().unwrap().iter();
        items.map(|image| json!({"id": image["id"]})).collect()
    }

    async fn log(&self) -> Vec<String> {
        let sql = "SELECT action FROM kernel.change WHERE kind = 'catalog.product' ORDER BY id";
        sqlx::query_scalar(sql).fetch_all(&self.db).await.unwrap()
    }
}

fn line(key: &str, images: Value) -> Value {
    json!({
        "key": key, "name": "Shirt", "images": images,
        "options": [{"name": "Colour", "values": ["Red", "Blue"]}],
        "variants": [
            {"sku": format!("{key}-r"), "values": {"Colour": "Red"}},
            {"sku": format!("{key}-b"), "values": {"Colour": "Blue"}},
        ],
    })
}

fn once(paths: &[&str]) -> Vec<(String, u32)> {
    paths.iter().map(|path| (format!("/{path}"), 1)).collect()
}

#[sqlx::test]
async fn a_file_brings_photos_with_everything(db: PgPool) {
    let studio = studio(&db).await;
    for code in ["en", "fr"] {
        let language = json!({"code": code, "name": code});
        studio.shop.run::<AddLanguage>(language).await.unwrap();
    }
    let images = json!([
        {"address": studio.address("2.jpg"), "text": "Front", "translations": {"fr": "Devant"}},
        {"address": studio.address("1.jpg"), "linked_to": {"colour ": ["RED"]}},
        {"address": studio.address("3.jpg")},
    ]);
    assert_eq!(studio.load("a", images.clone()).await, "added");
    assert_eq!(studio.names(1).await, [""; 0]);
    let waiting =
        ["2.jpg", "1.jpg", "3.jpg"].map(|path| (path.to_owned(), "waiting".to_owned(), None));
    assert_eq!(studio.missing().await, waiting);
    // Nothing is asked twice.
    assert_eq!(studio.load("a", images.clone()).await, "unchanged");
    assert_eq!(studio.work().await, 3);
    assert_eq!(studio.web.asked(), once(&["1.jpg", "2.jpg", "3.jpg"]));
    assert_eq!(studio.names(1).await, ["2.jpg", "1.jpg", "3.jpg"]);
    assert_eq!(studio.missing().await, []);
    let shown = studio.images(1).await;
    let items = &shown["items"];
    assert_eq!(items[0]["text"], "Front");
    assert_eq!(items[0]["translations"], json!({"fr": "Devant"}));
    assert_eq!(items[0]["width"], 1000);
    assert_eq!(items[0]["linked_to"], json!([]));
    let red = studio.shop.read(1).await["options"][0]["values"][0]["id"].clone();
    assert_eq!(items[1]["linked_to"], json!([red]));
    let log = [
        "created",
        "images_changed",
        "images_changed",
        "images_changed",
    ];
    assert_eq!(studio.log().await, log);

    // The first load afterwards compares everything, and the second one passes over the line.
    for _ in 0..2 {
        assert_eq!(studio.load("a", images.clone()).await, "unchanged");
    }
    assert_eq!(studio.work().await, 0);
    assert_eq!(studio.web.asked(), []);
    // Without the field, nothing changes.
    let mut without = line("a", json!([]));
    without.as_object_mut().unwrap().remove("images");
    assert_eq!(studio.shop.load_one("erp", without).await.0, "unchanged");
    assert_eq!(studio.log().await, log);

    // Another text and order, without fetching.
    let changed = json!([
        {"address": studio.address("1.jpg"), "linked_to": {}},
        {"address": studio.address("2.jpg"), "text": "", "translations": {"fr": null}},
        {"address": studio.address("3.jpg"), "text": "Back"},
    ]);
    assert_eq!(studio.load("a", changed).await, "changed");
    assert_eq!(studio.names(1).await, ["1.jpg", "2.jpg", "3.jpg"]);
    let items = &studio.images(1).await["items"];
    assert_eq!(items[0]["linked_to"], json!([]));
    assert_eq!(items[1]["text"], Value::Null);
    assert_eq!(items[1]["translations"], json!({}));
    assert_eq!(items[2]["text"], "Back");
    assert_eq!(studio.work().await, 0);
}

#[sqlx::test]
async fn new_photos_replace_old_ones_and_not_those_of_staff(db: PgPool) {
    let studio = studio(&db).await;
    studio.load("a", studio.plain(&["1.jpg", "2.jpg"])).await;
    studio.work().await;
    studio.add_by_hand(1, "staff.jpg", photo(100), 0).await;
    studio.add_by_hand(1, "last.jpg", photo(101), 3).await;
    let staff = ["staff.jpg", "1.jpg", "2.jpg", "last.jpg"];
    assert_eq!(studio.names(1).await, staff);
    let same = studio.plain(&["1.jpg", "2.jpg"]);
    assert_eq!(studio.load("a", same.clone()).await, "unchanged");
    assert_eq!(studio.names(1).await, staff);
    studio.web.asked();

    // The old photo is shown until the new one is there.
    studio.web.put("/3.jpg", 503, Vec::new());
    let new = studio.plain(&["3.jpg", "1.jpg", "4.jpg"]);
    assert_eq!(studio.load("a", new.clone()).await, "changed");
    assert_eq!(studio.names(1).await, staff);
    assert_eq!(studio.work().await, 2);
    assert_eq!(
        studio.names(1).await,
        ["staff.jpg", "1.jpg", "4.jpg", "2.jpg", "last.jpg"]
    );
    assert_eq!(
        studio.missing().await,
        [("3.jpg".to_owned(), "waiting".to_owned(), None)]
    );
    studio.web.put("/3.jpg", 200, photo(3));
    studio.wait().await;
    assert_eq!(studio.work().await, 1);
    let replaced = ["staff.jpg", "3.jpg", "1.jpg", "4.jpg", "last.jpg"];
    assert_eq!(studio.names(1).await, replaced);
    studio.web.asked();

    // Staff remove a photo of the file, and the next load brings it back.
    let mut kept = studio.kept(1).await;
    kept.remove(2);
    studio.shop.set_images(1, Value::Array(kept)).await.unwrap();
    assert_eq!(
        studio.missing().await,
        [("1.jpg".to_owned(), "removed".to_owned(), None)]
    );
    assert_eq!(studio.load("a", new.clone()).await, "unchanged");
    studio.work().await;
    assert_eq!(studio.names(1).await, replaced);
    assert_eq!(studio.web.asked(), once(&["1.jpg"]));

    // Another program has its own list.
    let other = json!({
        "key": "x", "variants": [{"sku": "a-r"}], "images": studio.plain(&["5.jpg"]),
    });
    assert_eq!(studio.shop.load_one("pim", other).await.0, "changed");
    studio.work().await;
    let both = ["staff.jpg", "3.jpg", "1.jpg", "4.jpg", "last.jpg", "5.jpg"];
    assert_eq!(studio.names(1).await, both);

    // No images at all.
    assert_eq!(studio.load("a", json!([])).await, "changed");
    assert_eq!(studio.names(1).await, ["staff.jpg", "last.jpg", "5.jpg"]);
    let left = "SELECT count(*) FROM catalog.loaded_image";
    let left: i64 = sqlx::query_scalar(left).fetch_one(&db).await.unwrap();
    assert_eq!(left, 1);
}

#[sqlx::test]
async fn the_same_photo_is_there_once(db: PgPool) {
    let studio = studio(&db).await;
    let mut without = line("a", json!([]));
    without.as_object_mut().unwrap().remove("images");
    studio.shop.load_one("erp", without).await;
    studio.add_by_hand(1, "staff.jpg", photo(1), 0).await;
    studio.web.put("/copy.jpg", 200, photo(2));
    // The first is the one of staff, and two addresses have the same photo.
    let images = studio.plain(&["2.jpg", "1.jpg", "copy.jpg"]);
    studio.load("a", images.clone()).await;
    assert_eq!(studio.work().await, 3);
    assert_eq!(studio.missing().await, []);
    let names = studio.names(1).await;
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names[0] == "2.jpg" || names[0] == "copy.jpg", "{names:?}");
    assert_eq!(names[1], "staff.jpg");
    assert_eq!(studio.load("a", images).await, "unchanged");

    studio.add_by_hand(1, "last.jpg", photo(100), 2).await;
    let names = studio.names(1).await;
    // The photo stays, at its place, when only one of its addresses goes, also when it has moved to a new one.
    studio.web.put("/moved.jpg", 200, photo(1));
    studio
        .load("a", studio.plain(&["copy.jpg", "moved.jpg"]))
        .await;
    studio.work().await;
    assert_eq!(studio.names(1).await, names);
}

#[sqlx::test]
async fn what_is_missing_is_named_and_tried_again(db: PgPool) {
    let studio = studio(&db).await;
    studio
        .web
        .put("/text.jpg", 200, b"<html>Not found</html>".to_vec());
    studio.web.put("/empty.jpg", 200, Vec::new());
    studio
        .web
        .put("/cut.jpg", 200, image("wide.jpg")[..20].to_vec());
    let mut large = photo(1);
    large.resize(21 * 1024 * 1024, 0);
    studio.web.put("/large.jpg", 200, large);
    studio.web.put("/busy.jpg", 500, Vec::new());
    let paths = [
        "gone.jpg",
        "text.jpg",
        "empty.jpg",
        "cut.jpg",
        "large.jpg",
        "busy.jpg",
        "1.jpg",
    ];
    let mut images = studio.plain(&paths);
    let private = format!("http://localhost:{}/secret.jpg", studio.port);
    images
        .as_array_mut()
        .unwrap()
        .push(json!({"address": private}));
    images
        .as_array_mut()
        .unwrap()
        .push(json!({"address": "http://[::1/broken.jpg"}));
    studio.load("a", images.clone()).await;
    studio.work().await;
    assert_eq!(studio.names(1).await, ["1.jpg"]);
    let missing = |path: &str, state: &str, code: Option<&str>| {
        (path.to_owned(), state.to_owned(), code.map(str::to_owned))
    };
    let mut expected = vec![
        missing("gone.jpg", "failed", Some("status")),
        missing("text.jpg", "failed", Some("wrong_type")),
        missing("empty.jpg", "failed", Some("required")),
        missing("cut.jpg", "failed", Some("unreadable")),
        missing("large.jpg", "failed", Some("too_large")),
        missing("busy.jpg", "waiting", None),
        missing("secret.jpg", "failed", Some("not_public")),
        missing("broken.jpg", "failed", Some("invalid")),
    ];
    assert_eq!(studio.missing().await, expected);
    let asked = studio.web.asked();
    assert!(
        asked
            .iter()
            .all(|(path, count)| *count == 1 && path != "/secret.jpg"),
        "{asked:?}"
    );
    let failed = studio
        .shop
        .get("/sources/erp/missing-images?state=waiting")
        .await;
    let item = json!({
        "id": failed["items"][0]["id"], "product": "1", "key": "a", "address": studio.address("busy.jpg"),
        "state": "waiting", "code": null, "message": null,
    });
    assert_eq!(failed, json!({"items": [item], "next": null}));
    let other = studio.shop.get("/sources/pim/missing-images").await;
    assert_eq!(other["items"], json!([]));

    // A busy server is asked 10 times.
    for _ in 0..9 {
        assert_eq!(studio.missing().await, expected);
        studio.wait().await;
        assert_eq!(studio.work().await, 1);
    }
    assert_eq!(studio.web.asked(), [("/busy.jpg".to_owned(), 10 - 1)]);
    expected[5] = missing("busy.jpg", "failed", Some("status"));
    assert_eq!(studio.missing().await, expected);
    let jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.job")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(jobs, 0);

    // The same line tries once more, and what works now arrives.
    studio.web.put("/busy.jpg", 200, photo(50));
    studio.web.put("/gone.jpg", 200, photo(51));
    assert_eq!(studio.load("a", images.clone()).await, "unchanged");
    assert_eq!(studio.work().await, 8);
    assert_eq!(studio.names(1).await, ["gone.jpg", "busy.jpg", "1.jpg"]);

    // A job that was lost, for example because an operator has removed it.
    studio.load("b", studio.plain(&["2.jpg"])).await;
    studio.sql("DELETE FROM kernel.job").await;
    studio.load("b", studio.plain(&["2.jpg"])).await;
    assert_eq!(studio.work().await, 0);
    studio
        .sql(
            "UPDATE catalog.loaded_image SET asked_at = now() - interval '25 hours'
        WHERE asked_at IS NOT NULL",
        )
        .await;
    studio.load("b", studio.plain(&["2.jpg"])).await;
    assert_eq!(studio.work().await, 1);
    assert_eq!(studio.names(2).await, ["2.jpg"]);
}

#[sqlx::test]
async fn mistakes_in_a_line_are_named(db: PgPool) {
    let studio = studio(&db).await;
    let problem = |field: &str, code: &str| (field.to_owned(), code.to_owned());
    let long = format!("https://a.b/{}", "x".repeat(2000));
    let many: Vec<_> = (0..101).map(|n| format!("{n}.jpg")).collect();
    let many: Vec<_> = many.iter().map(String::as_str).collect();
    for (images, expected) in [
        (
            json!([
                {"address": "photo.jpg"}, {"address": "ftp://a.b/c"}, {"address": "https://a.b/c d"},
                {"address": long}, {"address": "HTTPS://a.b/c"}, {"address": "https://é.b/c"},
                {"address": "https://é.b/c"}, {"address": "https:/é"},
            ]),
            vec![
                problem("images[0].address", "invalid"),
                problem("images[1].address", "invalid"),
                problem("images[2].address", "invalid"),
                problem("images[3].address", "invalid"),
                problem("images[6].address", "repeated"),
                problem("images[7].address", "invalid"),
            ],
        ),
        (
            json!([
                {"address": "https://a.b/1", "text": "x".repeat(501), "translations": {"de": "Gut"}},
                {"address": "https://a.b/2", "linked_to": {"Colour": ["Red", "Green"], "Size": ["S"]}},
            ]),
            vec![
                problem("images[0].text", "too_long"),
                problem("images[0].translations.de", "unknown"),
                problem("images[1].linked_to.Colour", "unknown"),
                problem("images[1].linked_to.Size", "unknown"),
            ],
        ),
        (studio.plain(&many), vec![problem("images", "too_many")]),
    ] {
        let (results, totals) = studio.shop.load("erp", &[line("a", images)]).await;
        assert_eq!(totals, [0, 0, 0, 1]);
        let mut found = line_problems(&results[0]);
        found.sort();
        assert_eq!(found, expected);
    }
    assert_eq!(studio.work().await, 0);
    let products: i64 = sqlx::query_scalar("SELECT count(*) FROM catalog.product")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(products, 0);

    // One of staff and 100 of the file are too many.
    let (_, id) = studio.shop.load_one("erp", line("a", json!([]))).await;
    studio.add_by_hand(id, "staff.jpg", photo(100), 0).await;
    let (results, _) = studio
        .shop
        .load("erp", &[line("a", studio.plain(&many[..100]))])
        .await;
    assert_eq!(line_problems(&results[0]), [problem("images", "too_many")]);
    assert_eq!(studio.load("a", studio.plain(&many[..99])).await, "changed");
}

/// Everything can change between the load and the moment when a photo is there.
#[sqlx::test]
async fn a_photo_arrives_after_a_change(db: PgPool) {
    let studio = studio(&db).await;
    let shop = &studio.shop;
    for code in ["en", "fr"] {
        shop.run::<AddLanguage>(json!({"code": code, "name": code}))
            .await
            .unwrap();
    }
    let address = |path: &str| studio.address(path);
    let blue = json!({"key": "a", "name": "Shirt",
        "options": [{"name": "Colour", "values": ["Red", "Blue"]}],
        "variants": [{"sku": "a", "values": {"Colour": "Red"}}],
        "images": [
            {"address": address("1.jpg"), "linked_to": {"Colour": ["Blue"]}},
            {"address": address("2.jpg"), "translations": {"fr": "Devant"}},
            {"address": address("3.jpg")},
        ],
    });
    assert_eq!(shop.load_one("erp", blue).await.0, "added");
    studio.load("b", studio.plain(&["4.jpg"])).await;
    studio.load("c", studio.plain(&["5.jpg", "6.jpg"])).await;
    let product = shop.read(1).await;
    let colour = &product["options"][0];
    let edit = json!({
        "id": "1", "version": product["version"],
        "options": [{"id": colour["id"], "name": "Colour", "values": [colour["values"][0]]}],
    });
    shop.run::<EditProduct>(edit).await.unwrap();
    let remove = json!({"id": "2"});
    shop.run::<RemoveLanguage>(remove).await.unwrap();
    let archive = json!({"id": "2", "version": shop.read(2).await["version"], "state": "archived"});
    shop.run::<SetProductState>(archive).await.unwrap();
    // This address is no longer in the list.
    studio.load("c", studio.plain(&["6.jpg"])).await;
    studio.web.asked();
    studio.work().await;
    assert_eq!(studio.names(1).await, ["3.jpg"]);
    assert_eq!(studio.names(2).await, [""; 0]);
    assert_eq!(studio.names(3).await, ["6.jpg"]);
    let failed =
        |path: &str, code: &str| (path.to_owned(), "failed".to_owned(), Some(code.to_owned()));
    let expected = [
        failed("1.jpg", "unknown"),
        failed("2.jpg", "unknown"),
        failed("4.jpg", "archived"),
    ];
    assert_eq!(studio.missing().await, expected);
    assert!(!studio.web.asked().contains(&("/5.jpg".to_owned(), 1)));
    // Nothing uses the files that came for nothing.
    let unused: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.file WHERE uses = 0")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(unused, 3);
}

/// SC-001. Run it with
/// `cargo test --release -p catalog --test load_images -- --ignored --nocapture`.
#[sqlx::test]
#[ignore = "a measurement"]
async fn loading_images_is_fast(db: PgPool) {
    use std::time::Instant;
    let studio = studio(&db).await;
    let product = |n: usize| {
        let images = [0, 1].map(|i| format!("{n}-{i}.jpg"));
        line(&n.to_string(), studio.plain(&[&images[0], &images[1]]))
    };
    let file: Vec<_> = (0..5000).map(product).collect();
    for expected in [[5000, 0, 0, 0], [0, 0, 5000, 0]] {
        let begin = Instant::now();
        assert_eq!(studio.shop.load("erp", &file).await.1, expected);
        println!(
            "5,000 products with 10,000 addresses, {expected:?}: {:?}",
            begin.elapsed()
        );
    }
    // Only 1,000 of them exist.
    studio.sql("DELETE FROM kernel.job WHERE id NOT IN (SELECT id FROM kernel.job ORDER BY id LIMIT 1000)")
        .await;
    for n in 0..500_usize {
        for i in 0..2 {
            let mut bytes = image("wide.jpg");
            bytes.extend_from_slice(format!("{n}-{i}").as_bytes());
            studio.web.put(&format!("/{n}-{i}.jpg"), 200, bytes);
        }
    }
    let begin = Instant::now();
    assert_eq!(studio.work().await, 1000);
    println!("1,000 photos: {:?}", begin.elapsed());
    let there = "SELECT count(*) FROM catalog.product_image";
    let there: i64 = sqlx::query_scalar(there).fetch_one(&db).await.unwrap();
    assert_eq!(there, 1000);
    // These lines are compared once more, and then passed over.
    for _ in 0..2 {
        let begin = Instant::now();
        assert_eq!(studio.shop.load("erp", &file).await.1, [0, 0, 5000, 0]);
        println!("the same file afterwards: {:?}", begin.elapsed());
    }
}
