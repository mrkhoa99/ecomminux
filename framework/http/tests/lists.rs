//! Pages of a list. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;
use sqlx::postgres::PgPool;
use support::{AddItem, Answer, Server, TEST, request, start};

async fn get(server: &Server, key: &str, address: &str) -> Answer {
    server.send(request("GET", address).key(key)).await
}

/// Follows the pages to the end, and gives the IDs.
async fn all(server: &Server, key: &str, address: &str) -> Vec<i64> {
    let mut ids = Vec::new();
    let mut after = String::new();
    for _ in 0..1000 {
        let answer = get(server, key, &format!("{address}{after}")).await;
        assert_eq!(answer.status, 200, "{answer:?}");
        let page = answer.json();
        let items = page["items"].as_array().unwrap();
        assert!(items.len() <= 100);
        let id = |item: &Value| item["id"].as_str().unwrap().parse::<i64>().unwrap();
        ids.extend(items.iter().map(id));
        let Some(next) = page["next"].as_str() else {
            assert!(page["next"].is_null());
            return ids;
        };
        assert!(!items.is_empty());
        after = format!("&after={next}");
    }
    panic!("the list has no end");
}

async fn fill(db: &PgPool, count: i32) {
    sqlx::query(
        "INSERT INTO shop.item (name) SELECT 'item ' || n % 2 FROM generate_series(1, $1) n",
    )
    .bind(count)
    .execute(db)
    .await
    .unwrap();
}

#[sqlx::test]
async fn pages_have_everything_once_while_the_list_grows(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.view"]).await;
    fill(&db, 250).await;
    for limit in ["", "limit=1", "limit=50", "limit=100", "limit=99"] {
        let ids = all(&server, &key, &format!("/v1/admin/shop/items?{limit}")).await;
        assert_eq!(ids, (1..=250).collect::<Vec<_>>(), "{limit}");
    }
    let odd = all(&server, &key, "/v1/admin/shop/items?name=item%201&limit=25").await;
    assert_eq!(odd.len(), 125);

    // New items arrive while a client reads the list.
    let stop = Arc::new(AtomicBool::new(false));
    let add = |n: u32| AddItem {
        name: format!("new {n}"),
        quantity: None,
        wait_ms: None,
    };
    let writer = {
        let (stop, database) = (Arc::clone(&stop), server.database.clone());
        tokio::spawn(async move {
            let mut n = 1000;
            while !stop.load(Ordering::SeqCst) {
                database.execute(&TEST, &add(n)).await.unwrap();
                n += 1;
            }
        })
    };
    for _ in 0..5 {
        let mut ids = all(&server, &key, "/v1/admin/shop/items?limit=7").await;
        assert!(
            ids.is_sorted_by(|a, b| a < b),
            "twice or in the wrong order"
        );
        ids.retain(|id| *id <= 250);
        assert_eq!(ids, (1..=250).collect::<Vec<_>>());
    }
    stop.store(true, Ordering::SeqCst);
    writer.await.unwrap();
}

#[sqlx::test]
async fn a_changed_place_is_an_input_error(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.view"]).await;
    fill(&db, 5).await;
    let page = get(&server, &key, "/v1/admin/shop/items?limit=2")
        .await
        .json();
    let next = page["next"].as_str().unwrap();
    let short = &next[..next.len() - 1];
    for address in [
        format!("/v1/admin/shop/items?after={next}&name=a"),
        format!("/v1/admin/shop/items?after={next}ff"),
        format!("/v1/admin/shop/items?after={next}41"),
        format!("/v1/admin/shop/items?after={short}"),
        "/v1/admin/shop/items?after=1".to_owned(),
        "/v1/admin/shop/items?after=".to_owned(),
    ] {
        let answer = get(&server, &key, &address).await;
        assert_eq!(answer.error(), (422, "invalid_input".into()), "{address}");
        assert_eq!(answer.problems(), [("after".into(), "invalid".into())]);
    }
    for limit in ["0", "101", "x", ""] {
        let answer = get(
            &server,
            &key,
            &format!("/v1/admin/shop/items?limit={limit}"),
        )
        .await;
        assert_eq!(answer.problems(), [("limit".into(), "invalid".into())]);
    }
}
