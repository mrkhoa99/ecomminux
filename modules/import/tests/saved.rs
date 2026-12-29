//! Imports from an address, and those of every night. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ALL, PRODUCTS, Shop, add_app, erp, file, product, shop};

fn saved(name: &str, address: &str) -> Value {
    json!({"name": name, "load": PRODUCTS, "fields": erp(), "address": address, "nightly": true})
}

async fn add(shop: &Shop, body: Value) -> String {
    let (status, answer) = shop.send("POST", "/saved", body).await;
    assert_eq!(status, 200, "{answer}");
    answer["id"].as_str().unwrap().to_owned()
}

/// Runs a scheduled job of this module by hand.
async fn start(shop: &Shop, name: &str) {
    let address = format!("/v1/admin/schedule/schedules/{name}/run");
    let (status, answer) = shop.send_as(&shop.key, "POST", &address, json!({})).await;
    assert_eq!(status, 200, "{answer}");
}

async fn imports(shop: &Shop) -> Vec<Value> {
    let (_, list) = shop.get("/imports").await;
    list["items"].as_array().unwrap().clone()
}

#[sqlx::test(migrations = false)]
async fn a_file_comes_from_an_address(db: PgPool) {
    let shop = shop(&db).await;
    let address = shop.put("/products", 200, file(&[product(1), product(2)]));
    let start = |address: &str| {
        let body = json!({"load": PRODUCTS, "fields": erp(), "address": address});
        shop.start_with(body)
    };
    // The address goes as soon as the file is there.
    shop.sql("ALTER TABLE import.import ADD CHECK (state = 'waiting' OR state = 'fetching' OR address IS NULL)")
        .await;
    let id = start(&address).await;
    assert_eq!(shop.result(&id).await.0, "fetching");
    shop.work().await;
    assert_eq!(shop.result(&id).await, ("done".to_owned(), [2, 0, 0, 0]));

    // What cannot get better fails at once.
    let gone = shop.put("/gone", 404, Vec::new());
    for (address, code) in [
        (gone.as_str(), "status"),
        ("http://10.0.0.1/products", "not_public"),
    ] {
        let id = start(address).await;
        shop.work().await;
        let import = shop.import(&id).await;
        assert_eq!(import["state"], "failed");
        assert_eq!(import["code"], code, "{import}");
    }
    // Everything else is tried again.
    let busy = shop.put("/busy", 503, Vec::new());
    let id = start(&busy).await;
    shop.work().await;
    assert_eq!(shop.result(&id).await.0, "fetching");
    shop.put("/busy", 200, file(&[product(3)]));
    shop.no_pause().await;
    shop.work().await;
    assert_eq!(shop.result(&id).await, ("done".to_owned(), [1, 0, 0, 0]));
    shop.put("/busy", 503, Vec::new());
    let id = start(&busy).await;
    for _ in 0..6 {
        shop.work().await;
        shop.no_pause().await;
    }
    let import = shop.import(&id).await;
    assert_eq!(import["code"], "status", "{import}");
}

#[sqlx::test(migrations = false)]
async fn every_night_starts_the_saved_ones(db: PgPool) {
    let shop = shop(&db).await;
    let address = shop.put("/products", 200, file(&[product(1)]));
    let id = add(&shop, saved("Warehouse", &address)).await;
    let gone = shop.put("/gone", 404, Vec::new());
    add(&shop, saved("Gone", &gone)).await;
    let mut by_hand = saved("By hand", &address);
    by_hand["nightly"] = json!(false);
    let by_hand = add(&shop, by_hand).await;
    start(&shop, "import.nightly").await;
    shop.work().await;
    let states = |imports: &[Value]| -> Vec<String> {
        let state = |import: &Value| import["state"].as_str().unwrap().to_owned();
        imports.iter().map(state).collect()
    };
    let first = imports(&shop).await;
    // One that fails does not stop the others.
    assert_eq!(states(&first), ["failed", "done"]);
    assert_eq!(first[1]["saved"], id.as_str());
    assert_eq!(first[1]["added"], 1);

    // The last one still runs, so no second one is added.
    let run = format!("/saved/{id}/run");
    assert_eq!(shop.send("POST", &run, json!({})).await.0, 200);
    assert_eq!(shop.send("POST", &run, json!({})).await.0, 409);
    shop.sql(
        "UPDATE kernel.job SET next_at = now() + interval '1 hour' WHERE kind LIKE 'import.%'",
    )
    .await;
    start(&shop, "import.nightly").await;
    shop.work().await;
    let sql = format!("SELECT count(*) FROM import.import WHERE saved = {id}");
    assert_eq!(shop.text(&sql).await, "2");
    shop.no_pause().await;
    shop.work().await;
    let run = format!("/saved/{by_hand}/run");
    assert_eq!(shop.send("POST", &run, json!({})).await.0, 200);
    shop.work().await;
    let newest = &imports(&shop).await[0];
    assert_eq!(newest["unchanged"], 1, "{newest}");
}

#[sqlx::test(migrations = false)]
async fn staff_look_after_saved_ones(db: PgPool) {
    let shop = shop(&db).await;
    let address = shop.put("/products", 200, file(&[product(1)])) + "?password=secret";
    let id = add(&shop, saved("Warehouse", &address)).await;
    let list = async || shop.get("/saved").await.1["items"][0].clone();
    let shown = list().await;
    let machine = shown["machine"].as_str().unwrap();
    assert!(
        address.contains(machine) && !shown.to_string().contains("secret"),
        "{shown}"
    );
    assert_eq!(shown["runs_as"], format!("app {}", shop.app));
    assert_eq!(shown["last_import"], Value::Null);
    // Nobody can read it in the database, and it is not in the answers that are kept.
    for sql in [
        "SELECT count(*) FROM import.saved WHERE position('secret'::bytea IN address) > 0",
        "SELECT count(*) FROM kernel.request WHERE request::text LIKE '%secret%'",
        "SELECT count(*) FROM audit.entry e WHERE e::text LIKE '%secret%'",
    ] {
        assert_eq!(shop.text(sql).await, "0", "{sql}");
    }

    let (status, answer) = shop
        .send("POST", "/saved", saved(" warehouse ", &address))
        .await;
    assert_eq!(status, 422);
    assert_eq!(answer["problems"][0]["code"], "taken", "{answer}");
    // Without a new address, the old one stays. The new caller counts from now on.
    let (app, other) = add_app(&shop.database, ALL).await;
    let edit = json!({"name": "Shelf", "load": PRODUCTS, "fields": erp(), "nightly": false, "version": "1"});
    let to = format!("/v1/admin/import/saved/{id}");
    let edited = shop.send_as(&other, "PUT", &to, edit.clone()).await;
    assert_eq!(edited.0, 200, "{edited:?}");
    assert_eq!(shop.send_as(&other, "PUT", &to, edit).await.0, 409);
    let shown = list().await;
    assert_eq!(shown["name"], "Shelf");
    assert_eq!(shown["runs_as"], format!("app {app}"));
    let run = format!("/saved/{id}/run");
    assert_eq!(shop.send("POST", &run, json!({})).await.0, 200);
    // One that has begun goes on when the saved one is removed.
    assert_eq!(
        shop.send("DELETE", &format!("/saved/{id}"), json!({}))
            .await
            .0,
        200
    );
    assert_eq!(
        shop.send("DELETE", &format!("/saved/{id}"), json!({}))
            .await
            .0,
        404
    );
    shop.work().await;
    let newest = &imports(&shop).await[0];
    assert_eq!(
        (&newest["state"], &newest["saved"]),
        (&json!("done"), &Value::Null)
    );

    // Imports alone are not enough to save one for products.
    let (_, weak) = add_app(&shop.database, &["import.edit"]).await;
    let add = shop.send_as(
        &weak,
        "POST",
        "/v1/admin/import/saved",
        saved("Weak", &address),
    );
    assert_eq!(add.await.0, 403);
}

#[sqlx::test(migrations = false)]
async fn old_imports_go_every_night(db: PgPool) {
    let shop = shop(&db).await;
    let mut ids = Vec::new();
    for _ in 0..45 {
        ids.push(shop.start(b"wrong".to_vec()).await);
    }
    shop.work().await;
    let waiting = shop.start(b"wrong".to_vec()).await;
    let newest = ids.pop().unwrap();
    shop.sql(&format!(
        "UPDATE import.import SET created_at = now() - interval '60 days';
         UPDATE import.import SET ended_at = now() - interval '31 days' WHERE ended_at IS NOT NULL;
         UPDATE import.import SET ended_at = now() - interval '29 days' WHERE id = {newest}"
    ))
    .await;
    shop.sql("UPDATE kernel.job SET next_at = now() + interval '1 hour' WHERE state = 'waiting'")
        .await;
    start(&shop, "import.remove_old").await;
    shop.work().await;
    let left = imports(&shop).await;
    let left: Vec<_> = left.iter().map(|one| one["id"].as_str().unwrap()).collect();
    assert_eq!(left, [waiting, newest]);
    assert_eq!(shop.text("SELECT count(*) FROM import.refused").await, "1");
}

/// The project had a module whose files were loaded every night.
#[sqlx::test(migrations = false)]
async fn a_module_that_is_gone_is_named(db: PgPool) {
    let shop = shop(&db).await;
    let address = shop.put("/products", 200, file(&[product(1)]));
    let id = add(&shop, saved("Old", &address)).await;
    shop.sql("UPDATE import.saved SET load = 'gone.load'").await;
    start(&shop, "import.nightly").await;
    shop.work().await;
    let newest = &imports(&shop).await[0];
    assert_eq!(newest["code"], "unknown_load", "{newest}");
    let run = format!("/saved/{id}/run");
    assert_eq!(shop.send("POST", &run, json!({})).await.0, 422);
}

#[sqlx::test(migrations = false)]
async fn a_fetch_can_be_cancelled(db: PgPool) {
    let shop = shop(&db).await;
    let address = shop.put("/products", 200, file(&[product(1)]));
    let id = add(&shop, saved("Warehouse", &address)).await;
    let run = format!("/saved/{id}/run");
    let (_, started) = shop.send("POST", &run, json!({})).await;
    let import = started["id"].as_str().unwrap();
    let cancel = format!("/imports/{import}/cancel");
    assert_eq!(shop.send("POST", &cancel, json!({})).await.0, 200);
    shop.work().await;
    assert_eq!(shop.result(import).await.0, "cancelled");
    let sql = "SELECT count(*) FROM kernel.file";
    assert_eq!(shop.text(sql).await, "0");
}
