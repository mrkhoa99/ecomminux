//! A client asks what a change would do. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Request, request, start};

async fn number(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

const ITEMS: &str = "SELECT count(*) FROM shop.item";

fn dry(request: Request) -> Request {
    request.header("Dry-Run", "true")
}

#[sqlx::test]
async fn the_answer_has_the_changes(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit"]).await;
    let add = || {
        let add = request("POST", "/v1/admin/shop/items").key(&key);
        add.json(&json!({"name": "mug"}))
    };
    // With and without a retry key, which stays free.
    for one in [add(), add().retry("a"), add().retry("a")] {
        let answer = server.send(dry(one)).await;
        let body = answer.json();
        assert_eq!(
            (answer.status, answer.header("dry-run")),
            (200, Some("true"))
        );
        assert_eq!(answer.header("idempotency-replayed"), None);
        let id = &body["output"];
        assert!(id.is_string(), "{body}");
        let changes = json!([{"kind": "shop.item", "record_id": id, "action": "created"}]);
        assert_eq!(body, json!({"output": id, "changes": changes}));
    }
    assert_eq!(number(&db, ITEMS).await, 0);
    assert_eq!(number(&db, "SELECT count(*) FROM kernel.request").await, 0);
    let real = server
        .send(add().retry("a").header("Dry-Run", "false"))
        .await;
    assert_eq!((real.status, real.header("dry-run")), (200, None));
    assert_eq!(real.header("idempotency-replayed"), Some("false"));
    assert_eq!(number(&db, ITEMS).await, 1);

    // The errors are the same.
    let rename = |name: &str| {
        let rename = request("PATCH", "/v1/admin/shop/items/99")
            .key(&key)
            .retry("b");
        rename.json(&json!({ "name": name }))
    };
    let (tried, real) = (
        server.send(dry(rename("a"))).await,
        server.send(rename("a")).await,
    );
    assert_eq!(tried.error(), (404, "not_found".to_owned()));
    assert_eq!(tried.error(), real.error());
    let wrong = server
        .send(dry(request("POST", "/v1/admin/shop/items").key(&key)))
        .await;
    assert_eq!(wrong.status, 422);
    let visitor = dry(request("POST", "/v1/admin/shop/items").json(&json!({"name": "a"})));
    assert_eq!(
        server.send(visitor).await.error(),
        (401, "not_allowed".to_owned())
    );
    // A visitor may try what a visitor may do.
    let basket = dry(request("POST", "/v1/shop/baskets").json(&json!({"item": "a"})));
    assert_eq!(server.send(basket).await.status, 200);
    assert_eq!(number(&db, ITEMS).await, 1);
}

/// Nobody gets a real change who has asked for a dry run.
#[sqlx::test]
async fn it_is_never_ignored(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit", "shop.view"]).await;
    let add = || {
        let add = request("POST", "/v1/admin/shop/items").key(&key).retry("a");
        add.json(&json!({"name": "mug"}))
    };
    for value in ["", "1", "yes", "True", "true, true"] {
        let answer = server.send(add().header("Dry-Run", value)).await;
        assert_eq!(answer.error(), (400, "wrong_dry_run".to_owned()), "{value}");
    }
    let twice = add().header("Dry-Run", "false").header("Dry-Run", "true");
    assert_eq!(server.send(twice).await.error().0, 400);
    let load = request("POST", "/v1/admin/shop/shelves/a/items").key(&key);
    let load = load.header("Content-Type", "application/jsonl");
    for one in [
        request("POST", "/v1/admin/shop/secrets").key(&key),
        load.bytes(b"{\"key\": \"a\"}\n"),
    ] {
        let answer = server.send(dry(one)).await;
        assert_eq!(answer.error(), (400, "dry_run_not_supported".to_owned()));
    }
    assert_eq!(number(&db, ITEMS).await, 0);
    assert_eq!(
        number(
            &db,
            "SELECT count(*) FROM kernel.change WHERE kind LIKE 'shop.%'"
        )
        .await,
        0
    );
    let read = dry(request("GET", "/v1/admin/shop/items").key(&key));
    let read = server.send(read).await;
    assert_eq!(
        (read.status, &read.json()["items"]),
        (200, &Value::Array(vec![]))
    );
}
