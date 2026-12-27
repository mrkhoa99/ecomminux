//! Answers that are the same for everybody. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::Duration;

use serde_json::json;
use sqlx::postgres::PgPool;
use support::{Answer, Server, request, start};

async fn get(server: &Server, address: &str) -> Answer {
    server.send(request("GET", address)).await
}

/// Two items, and a cache that works.
async fn prepare(db: &PgPool) -> Server {
    let server = start(db).await;
    sqlx::raw_sql("INSERT INTO shop.item (name) VALUES ('mug'), ('pan')")
        .execute(db)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    server
}

/// Nobody clears a tag, so the old answer shows that it was kept.
async fn rename_all(db: &PgPool) {
    sqlx::raw_sql("UPDATE shop.item SET name = 'new ' || name")
        .execute(db)
        .await
        .unwrap();
}

#[sqlx::test]
async fn each_address_with_its_fields_has_its_own_answer(db: PgPool) {
    let server = prepare(&db).await;
    let first = get(&server, "/v1/shop/shared?limit=1").await.json();
    let next = first["next"].as_str().unwrap();
    let second = format!("/v1/shop/shared?limit=1&after={next}");
    let pages = [
        ("/v1/shop/shared/1", json!("mug")),
        ("/v1/shop/shared/2", json!("pan")),
        ("/v1/club/shared/1", json!("1")),
        (
            "/v1/shop/shared",
            json!({"items": ["mug", "pan"], "next": null}),
        ),
        ("/v1/shop/shared?limit=1", first.clone()),
        (&second, json!({"items": ["pan"], "next": null})),
    ];
    for round in 0..2 {
        for (address, expected) in &pages {
            let answer = get(&server, address).await;
            assert_eq!(
                (answer.status, &answer.json()),
                (200, expected),
                "{address}"
            );
        }
        if round == 0 {
            rename_all(&db).await;
        }
    }
    // One that nobody has asked for yet is new.
    let other = get(&server, "/v1/shop/shared?limit=2").await.json();
    assert_eq!(other["items"], json!(["new mug", "new pan"]));
}

#[sqlx::test]
async fn an_error_is_not_kept(db: PgPool) {
    let server = prepare(&db).await;
    let address = "/v1/shop/shared/3";
    let answer = get(&server, address).await;
    assert_eq!(answer.error(), (404, "not_found".to_owned()));
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    assert_eq!(answer.header("etag"), None);
    sqlx::raw_sql("INSERT INTO shop.item (name) VALUES ('pot')")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(get(&server, address).await.json(), json!("pot"));
    let wrong = get(&server, "/v1/shop/shared/1?colour=red").await;
    assert_eq!(wrong.status, 422);
    let wrong = get(&server, "/v1/shop/shared?limit=0").await;
    assert_eq!(wrong.status, 422);
}

#[sqlx::test]
async fn an_answer_that_depends_on_nothing_is_an_error(db: PgPool) {
    let server = prepare(&db).await;
    let answer = get(&server, "/v1/shop/forgotten").await;
    assert_eq!(answer.error(), (500, "internal".to_owned()));
}

#[sqlx::test]
async fn a_client_hears_that_its_copy_is_still_right(db: PgPool) {
    let server = prepare(&db).await;
    let address = "/v1/shop/shared/1";
    let first = get(&server, address).await;
    let mark = first.header("etag").unwrap().to_owned();
    assert_eq!(first.header("cache-control"), Some("public, no-cache"));
    let ask = async |address: &str, marks: &str| {
        let request = request("GET", address).header("If-None-Match", marks);
        server.send(request).await
    };
    let many = format!("\"other\", W/{mark}");
    for marks in [mark.as_str(), "*", &many] {
        let answer = ask(address, marks).await;
        assert_eq!((answer.status, answer.text.as_str()), (304, ""), "{marks}");
        assert_eq!(answer.header("etag"), Some(mark.as_str()));
        assert_eq!(answer.header("cache-control"), Some("public, no-cache"));
        assert!(answer.header("request-id").is_some());
    }
    for (address, marks) in [
        (address, "\"other\""),
        (address, mark.trim_matches('"')),
        ("/v1/shop/shared/2", mark.as_str()),
    ] {
        let answer = ask(address, marks).await;
        assert_eq!(answer.status, 200, "{marks}");
        assert!(!answer.text.is_empty());
    }
    // Others are as before.
    let other = server.send(request("GET", "/v1/shop/public/1").header("If-None-Match", "*"));
    let other = other.await;
    assert_eq!((other.status, other.header("etag")), (200, None));
    assert_eq!(other.header("cache-control"), Some("no-store"));
}
