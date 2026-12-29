//! Importing files, with a real worker. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod office;
mod support;

use std::time::Duration;

use office::Office;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ALL, PRODUCTS, add_app, erp, file, product, shop, shop_and_more, shop_with};

fn done(totals: [i64; 4]) -> (String, [i64; 4]) {
    ("done".to_owned(), totals)
}

#[sqlx::test(migrations = false)]
async fn a_file_is_loaded_in_the_background(db: PgPool) {
    let shop = shop(&db).await;
    let products: Vec<_> = (0..250).map(product).collect();
    let id = shop.start(file(&products)).await;
    let import = shop.import(&id).await;
    assert_eq!(import["state"], "running", "{import}");
    assert_eq!(import["line"], 0);
    assert_eq!(import["started_by"], format!("app {}", shop.app));
    assert!(
        import["started_by_name"]
            .as_str()
            .unwrap()
            .starts_with("App ")
    );
    shop.work().await;
    let import = shop.import(&id).await;
    assert_eq!(import["percent"], 100, "{import}");
    assert_eq!(import["line"], 250);
    assert!(import["ended_at"].is_string());
    assert_eq!(shop.result(&id).await, done([250, 0, 0, 0]));
    assert_eq!(
        shop.text("SELECT count(*) FROM catalog.product").await,
        "250"
    );
    // Each change belongs to the app, and not to the platform.
    let sql = "SELECT count(*) FROM audit.entry WHERE command = 'catalog.load_product' AND caller LIKE 'app %'";
    assert_eq!(shop.text(sql).await, "250");
    // Nothing is left, and the file can be removed.
    assert_eq!(shop.text("SELECT count(*) FROM import.fresh").await, "0");
    let sql = "SELECT count(*) FROM kernel.file WHERE uses = 0 AND was_used";
    assert_eq!(shop.text(sql).await, "1");

    let mut products = products;
    products[7]["name"] = json!("Another name");
    let id = shop.start(file(&products)).await;
    shop.work().await;
    assert_eq!(shop.result(&id).await, done([0, 1, 249, 0]));
    // An empty file has nothing to do.
    let id = shop.start(b"\n \n".to_vec()).await;
    shop.work().await;
    assert_eq!(shop.result(&id).await, done([0, 0, 0, 0]));
}

#[sqlx::test(migrations = false)]
async fn refused_lines_are_the_same_as_over_a_connection(db: PgPool) {
    let shop = shop(&db).await;
    let mut lines = file(&[product(1), json!({"key": "A-2"}), product(1)]);
    lines.extend_from_slice(b"\nnot JSON\n\n[1]\n");
    lines.extend(vec![b'x'; 1024 * 1024 + 1]);
    lines.extend_from_slice(b"\n{\"key\": \"A\\u0000\", \"name\": 5}\n");
    lines.extend(file(&[
        json!({"key": "A-3", "name": "B\u{0}", "variants": [{"sku": ""}]}),
        product(4),
    ]));
    let id = shop.start(lines.clone()).await;
    shop.work().await;
    assert_eq!(shop.result(&id).await, done([2, 0, 0, 7]));
    let refused = shop.refused(&id).await;

    let direct = shop.load_directly(lines).await;
    let direct: Vec<_> = direct
        .into_iter()
        .filter(|line| line["result"] == "refused")
        .collect();
    let same = |line: &Value| {
        // PostgreSQL cannot save a zero byte.
        let text = |name: &str| line[name].to_string().replace("\\u0000", "\u{fffd}");
        let names = ["line", "key", "code", "detail", "problems"];
        names.map(text)
    };
    assert_eq!(refused.len(), 7);
    let refused: Vec<_> = refused.iter().map(same).collect();
    let direct: Vec<_> = direct.iter().map(same).collect();
    assert_eq!(refused, direct);

    // In pages, in the order of the file.
    let (_, page) = shop.get(&format!("/imports/{id}/refused?limit=2")).await;
    assert_eq!(page["items"][1]["line"], 3, "{page}");
    let next = page["next"].as_str().unwrap();
    let next = format!("/imports/{id}/refused?limit=2&after={next}");
    let (_, page) = shop.get(&next).await;
    assert_eq!(page["items"][0]["line"], 4, "{page}");
    assert_eq!(shop.get("/imports/999/refused").await.0, 404);
}

#[sqlx::test(migrations = false)]
async fn a_file_that_is_all_wrong_stops(db: PgPool) {
    let shop = shop(&db).await;
    let lines = "wrong\n".repeat(10_250);
    let id = shop.start(lines.into_bytes()).await;
    shop.work().await;
    let import = shop.import(&id).await;
    assert_eq!(import["state"], "failed");
    assert_eq!(import["code"], "too_many_refused", "{import}");
    assert_eq!(import["refused"], 10_000);
    assert_eq!(
        shop.text("SELECT count(*) FROM import.refused").await,
        "10000"
    );
    // The next one is not blocked.
    let id = shop.start(file(&[product(1)])).await;
    shop.work().await;
    assert_eq!(shop.result(&id).await, done([1, 0, 0, 0]));
}

#[sqlx::test(migrations = false)]
async fn one_of_a_kind_runs_at_a_time(db: PgPool) {
    let shop = shop(&db).await;
    let mut ids = Vec::new();
    for name in ["One", "Two", "Three", "Four"] {
        let mut product = product(1);
        product["name"] = json!(name);
        ids.push(shop.start(file(&[product])).await);
    }
    let mut states = Vec::new();
    for id in &ids {
        states.push(shop.result(id).await.0);
    }
    assert_eq!(states, ["running", "waiting", "waiting", "waiting"]);
    let (status, _) = shop
        .send("POST", &format!("/imports/{}/cancel", ids[1]), json!({}))
        .await;
    assert_eq!(status, 200);
    shop.work().await;
    assert_eq!(shop.result(&ids[1]).await.0, "cancelled");
    assert_eq!(shop.result(&ids[2]).await, done([0, 1, 0, 0]));
    assert_eq!(shop.result(&ids[3]).await, done([0, 1, 0, 0]));
    // In the order of their start.
    let sql = "SELECT name FROM catalog.product";
    let name = shop.text(sql).await;
    assert_eq!(name, "Four");
    let (_, list) = shop.get("/imports?state=done").await;
    let list: Vec<_> = list["items"].as_array().unwrap().iter().collect();
    assert_eq!(list.len(), 3);
    assert_eq!(list[0]["id"], ids[3].as_str());
}

#[sqlx::test(migrations = false)]
async fn a_cancelled_one_stops(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.start(file(&[product(1)])).await;
    let cancel = format!("/imports/{id}/cancel");
    assert_eq!(shop.send("POST", &cancel, json!({})).await.0, 200);
    let import = shop.import(&id).await;
    assert_eq!(import["cancelling"], true, "{import}");
    shop.work().await;
    assert_eq!(
        shop.result(&id).await,
        ("cancelled".to_owned(), [0, 0, 0, 0])
    );
    assert_eq!(shop.send("POST", &cancel, json!({})).await.0, 409);
    assert_eq!(
        shop.send("POST", "/imports/999/cancel", json!({})).await.0,
        404
    );
    // Its job is gone, so it ends at once.
    let id = shop.start(file(&[product(1)])).await;
    shop.sql("DELETE FROM kernel.job").await;
    let cancel = format!("/imports/{id}/cancel");
    assert_eq!(shop.send("POST", &cancel, json!({})).await.0, 200);
    assert_eq!(shop.result(&id).await.0, "cancelled");
}

#[sqlx::test(migrations = false)]
async fn wrong_input_is_refused(db: PgPool) {
    let shop = shop(&db).await;
    let file = shop.upload(file(&[product(1)])).await;
    let address = "https://erp.example.com/a";
    for (body, field) in [
        (json!({"load": PRODUCTS, "fields": erp()}), "file"),
        (
            json!({"load": PRODUCTS, "fields": erp(), "file": file, "address": address}),
            "file",
        ),
        (json!({"load": "catalog.nothing", "file": file}), "load"),
        (json!({"load": PRODUCTS, "file": file}), "fields.source"),
        (
            json!({"load": PRODUCTS, "fields": {"source": "erp", "a": "b"}, "file": file}),
            "fields.a",
        ),
        (
            json!({"load": PRODUCTS, "fields": {"source": "E R P"}, "file": file}),
            "fields.source",
        ),
        (
            json!({"load": PRODUCTS, "fields": erp(), "file": "999"}),
            "file",
        ),
        (
            json!({"load": PRODUCTS, "fields": erp(), "address": "ftp://a.example/b"}),
            "address",
        ),
    ] {
        let (status, answer) = shop.send("POST", "/imports", body).await;
        assert_eq!(status, 422, "{field}: {answer}");
        assert_eq!(answer["problems"][0]["field"], field, "{answer}");
    }
    assert_eq!(shop.text("SELECT count(*) FROM import.import").await, "0");
    let (_, loads) = shop.get("/loads").await;
    let expected =
        json!({"loads": [{"name": PRODUCTS, "fields": ["source"], "permission": "catalog.edit"}]});
    assert_eq!(loads, expected);
}

#[sqlx::test(migrations = false)]
async fn permissions_count_all_the_time(db: PgPool) {
    // Imports alone are not enough to change products.
    let shop = shop_with(&db, &["import.view", "import.edit"]).await;
    let file_id = shop.upload(file(&[product(1)])).await;
    let body = json!({"load": PRODUCTS, "fields": erp(), "file": file_id});
    assert_eq!(shop.send("POST", "/imports", body.clone()).await.0, 403);
    // Somebody else cannot use the file.
    let (_, other) = add_app(&shop.database, ALL).await;
    let start = shop.send_as(&other, "POST", "/v1/admin/import/imports", body);
    assert_eq!(start.await.0, 422);
    let (_, viewer) = add_app(&shop.database, &["import.view", "catalog.edit"]).await;
    let body = json!({"load": PRODUCTS, "fields": erp(), "address": "https://a.example/b"});
    let start = shop.send_as(&viewer, "POST", "/v1/admin/import/imports", body);
    assert_eq!(start.await.0, 403);
    let (_, nobody) = add_app(&shop.database, &["catalog.edit"]).await;
    let read = shop.send_as(&nobody, "GET", "/v1/admin/import/imports", Value::Null);
    assert_eq!(read.await.0, 403);
}

#[sqlx::test(migrations = false)]
async fn a_lost_permission_or_key_stops_the_import(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.start(file(&[product(1)])).await;
    shop.sql("DELETE FROM access.role_permission WHERE permission = 'catalog.edit'")
        .await;
    shop.work().await;
    let import = shop.import(&id).await;
    assert_eq!(
        (&import["state"], &import["code"], &import["refused"]),
        (&json!("failed"), &json!("not_allowed"), &json!(0)),
        "{import}"
    );
    shop.sql(
        "INSERT INTO access.role_permission (role_id, permission) SELECT id, 'catalog.edit' FROM access.role",
    )
    .await;
    let id = shop.start(file(&[product(1)])).await;
    // It is cancelled in the database, because staff still want to look.
    let cancel = |when: &str| format!("UPDATE access.access_key SET cancelled_at = {when}");
    shop.sql(&cancel("now()")).await;
    shop.work().await;
    shop.sql(&cancel("NULL")).await;
    let import = shop.import(&id).await;
    assert_eq!(import["code"], "unknown_caller", "{import}");
    assert_eq!(shop.text("SELECT count(*) FROM catalog.product").await, "0");
}

#[sqlx::test(migrations = false)]
async fn several_can_start_at_the_same_moment(db: PgPool) {
    let shop = shop(&db).await;
    for _ in 0..5 {
        let mut files = Vec::new();
        for number in 0..8 {
            files.push(shop.upload(file(&[product(number)])).await);
        }
        let start = |file: &Value| {
            let body = json!({"load": PRODUCTS, "fields": erp(), "file": file});
            let shop = &shop;
            async move { shop.start_with(body).await }
        };
        let (a, b, c, d, e, f, g, h) = tokio::join!(
            start(&files[0]),
            start(&files[1]),
            start(&files[2]),
            start(&files[3]),
            start(&files[4]),
            start(&files[5]),
            start(&files[6]),
            start(&files[7]),
        );
        let active = "SELECT count(*) FROM import.import WHERE state = 'running'";
        assert_eq!(shop.text(active).await, "1");
        shop.work().await;
        for id in [a, b, c, d, e, f, g, h] {
            assert_eq!(shop.result(&id).await.0, "done");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_cancel_does_not_wait_for_the_whole_file(db: PgPool) {
    let shop = shop_and_more(&db, ALL, || vec![Box::new(Office)]).await;
    // About 5 seconds.
    let lines: Vec<_> = (0..1000)
        .map(|n| json!({"key": n.to_string(), "wait": 20}))
        .collect();
    let file = shop.upload(file(&lines)).await;
    let id = shop
        .start_with(json!({"load": "office.a", "file": file}))
        .await;
    let cancel = async {
        while shop.import(&id).await["line"] == 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let address = format!("/imports/{id}/cancel");
        assert_eq!(shop.send("POST", &address, json!({})).await.0, 200);
    };
    tokio::join!(shop.work(), cancel);
    let import = shop.import(&id).await;
    assert_eq!(import["state"], "cancelled", "{import}");
    // What is done stays, and is counted.
    let line = import["line"].as_i64().unwrap();
    assert!((100..1000).contains(&line), "{import}");
    assert_eq!(import["added"], line);
}

#[sqlx::test(migrations = false)]
async fn a_command_can_find_nothing_to_change(db: PgPool) {
    let shop = shop_and_more(&db, ALL, || vec![Box::new(Office)]).await;
    let lines = [json!({"key": "1", "same": true}), json!({"key": "2"})];
    let file = shop.upload(file(&lines)).await;
    let id = shop
        .start_with(json!({"load": "office.a", "file": file}))
        .await;
    shop.work().await;
    assert_eq!(shop.result(&id).await, done([1, 0, 1, 0]));
}
