//! All endpoints answer in the same form, whatever is wrong. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "../../kernel/tests/support/mod.rs"]
mod proxy;
mod support;

use std::collections::HashSet;
use std::time::{Duration, Instant};

use serde_json::json;
use sqlx::postgres::PgPool;
use support::{Answer, Request, request, start};
use tokio::io::AsyncWriteExt;

const CHANGES: [(&str, &str); 6] = [
    ("POST", "/v1/admin/shop/items"),
    ("PATCH", "/v1/admin/shop/items/1"),
    ("POST", "/v1/shop/baskets"),
    ("POST", "/v1/admin/shop/secrets"),
    ("PUT", "/v1/admin/shop/broken"),
    ("POST", "/v1/admin/club/members"),
];
const READS: [&str; 4] = [
    "/v1/admin/shop/items",
    "/v1/admin/shop/items/1",
    "/v1/shop/public/1",
    "/v1/shop/broken/panic",
];

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|&(field, code)| (field.to_owned(), code.to_owned()))
        .collect()
}

#[sqlx::test]
async fn every_wrong_request_gets_the_same_form(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.view", "shop.edit", "club.join"]).await;
    let mut ids = HashSet::new();
    let mut check = |answer: Answer, status: u16, code: &str| {
        assert_eq!(answer.error(), (status, code.to_owned()), "{answer:?}");
        assert!(ids.insert(answer.request_id().to_owned()));
        answer
    };

    for (method, address) in CHANGES {
        let without_retry_key = address == "/v1/admin/shop/secrets";
        // A complete request, except for the body.
        let good = || {
            let request = request(method, address).key(&key);
            if without_retry_key {
                request
            } else {
                request.retry("wrong")
            }
        };
        let json = "application/json";
        let send = |request: Request| request.send(server.port);
        let text = good().header("Content-Type", "text/plain").bytes(b"{}");
        check(send(text).await, 415, "wrong_content_type");
        check(send(good().bytes(b"{}")).await, 415, "wrong_content_type");
        for body in [&b"{"[..], b"[]", b"5", b"", b"{} {}", b"{\"a\": \"\xff\"}"] {
            let broken = good().header("Content-Type", json).bytes(body);
            check(send(broken).await, 400, "unreadable_body");
        }
        let large = vec![b' '; 1024 * 1024 + 1];
        let large = good().header("Content-Type", json).bytes(&large);
        check(send(large).await, 413, "body_too_large");
        let unknown = good().json(&json!({"nmae": 1}));
        let answer = check(send(unknown).await, 422, "invalid_input");
        let wrong = ("nmae".to_owned(), "unknown_field".to_owned());
        assert!(answer.problems().contains(&wrong), "{answer:?}");
        let mut in_address = good().json(&json!({}));
        in_address = in_address.at(&format!("{address}?name=x"));
        let answer = check(send(in_address).await, 422, "invalid_input");
        assert_eq!(answer.problems(), pairs(&[("name", "unknown_field")]));
        if !without_retry_key {
            let long = "x".repeat(256);
            let start = || request(method, address).key(&key).json(&json!({}));
            for wrong in [
                start(),
                start().retry(""),
                start().retry(&long),
                start().retry("a").retry("b"),
            ] {
                check(send(wrong).await, 400, "retry_key_required");
            }
        }
    }
    let secret = request("POST", "/v1/admin/shop/secrets")
        .key(&key)
        .retry("x");
    let answer = server.send(secret).await;
    check(answer, 400, "retry_key_not_supported");

    for address in READS {
        let get = |more: &str| request("GET", format!("{address}{more}")).key(&key);
        let answer = check(server.send(get("?typo=1")).await, 422, "invalid_input");
        assert_eq!(answer.problems(), pairs(&[("typo", "unknown_field")]));
        let answer = server.send(get("?a=1&a=2")).await;
        let answer = check(answer, 422, "invalid_input");
        assert!(answer.problems().contains(&("a".into(), "invalid".into())));
        let answer = server.send(request("DELETE", address).key(&key)).await;
        check(answer, 405, "wrong_method");
    }
    for address in [
        "/",
        "/v1",
        "/v2/shop/items",
        "/v1/shop",
        "/v1/x/items",
        "/v1/shop/items/1/2",
    ] {
        check(
            server.send(request("GET", address)).await,
            404,
            "unknown_address",
        );
    }
    let bad_text = request("GET", "/v1/shop/public/%ff");
    check(server.send(bad_text).await, 404, "unknown_address");
    let missing = request("GET", "/v1/shop/public/77");
    check(server.send(missing).await, 404, "not_found");
    let answer = server.send(request("GET", "/v1/shop/public/x")).await;
    let answer = check(answer, 422, "invalid_input");
    assert_eq!(answer.problems(), pairs(&[("id", "invalid")]));
    let wrong = server.send(request("PUT", "/v1/admin/shop/items")).await;
    let allowed = wrong.header("allow").unwrap();
    assert!(
        allowed.contains("GET") && allowed.contains("POST"),
        "{allowed}"
    );
}

#[sqlx::test]
async fn a_mistake_in_the_platform_shows_no_details(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit"]).await;
    for (how, status, code) in [
        ("panic", 500, "internal"),
        ("database", 500, "internal"),
        ("internal", 500, "internal"),
        ("conflict", 409, "conflict"),
        ("not_found", 404, "not_found"),
    ] {
        let read = request("GET", format!("/v1/shop/broken/{how}"));
        let change = request("PUT", "/v1/admin/shop/broken")
            .key(&key)
            .retry(how)
            .json(&json!({ "how": how }));
        for request in [read, change] {
            let answer = server.send(request).await;
            assert_eq!(answer.error(), (status, code.to_owned()), "{answer:?}");
        }
    }
    let after = server.send(request("POST", "/v1/kernel/visitors")).await;
    assert_eq!(after.status, 200);
}

#[sqlx::test]
async fn a_database_that_is_away_means_try_again(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit", "shop.view"]).await;
    let away = support::serve(server.options.clone().port(1)).await;
    let add = |retry| {
        request("POST", "/v1/admin/shop/items")
            .key(&key)
            .retry(retry)
            .json(&json!({"name": "a"}))
    };
    let begin = Instant::now();
    let (change, list, public) = tokio::join!(
        add("1").send(away),
        request("GET", "/v1/admin/shop/items").key(&key).send(away),
        request("GET", "/v1/shop/public/1").send(away),
    );
    for answer in [change, list, public] {
        assert_eq!(answer.error(), (503, "temporary".into()));
    }
    assert!(begin.elapsed() < Duration::from_secs(8));

    // PostgreSQL gets every COMMIT, but its answer never arrives.
    let cut = support::serve(proxy::proxy(&server.options, |_| Some(true)).await).await;
    let first = add("2").send(cut).await;
    let (status, code) = first.error();
    assert_eq!((status, code.as_str()), (503, "unknown_result"));
    // The same key gives the answer of the first one.
    let second = server.send(add("2")).await;
    assert_eq!(second.status, 200);
    assert_eq!(second.header("idempotency-replayed"), Some("true"));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM shop.item")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test]
async fn a_slow_body_is_refused_and_delays_nobody(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit"]).await;
    let begin = Instant::now();
    let head = format!(
        "POST /v1/admin/shop/items HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: 90\r\n\
         Content-Type: application/json\r\nIdempotency-Key: a\r\nAuthorization: Bearer {key}\r\n\r\n{{"
    );
    let mut slow = Vec::new();
    for _ in 0..50 {
        let address = ("127.0.0.1", server.port);
        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        stream.write_all(head.as_bytes()).await.unwrap();
        slow.push(stream);
    }
    let fast = server.send(request("POST", "/v1/kernel/visitors")).await;
    assert_eq!(fast.status, 200);
    assert!(begin.elapsed() < Duration::from_secs(3));
    let answer = Answer::read(slow.pop().unwrap()).await;
    assert_eq!(answer.error(), (408, "too_slow".into()));
    assert!(begin.elapsed() > Duration::from_secs(9));
}

#[sqlx::test]
async fn a_client_that_leaves_never_gets_half_a_change(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit"]).await;
    let add = |retry: u64, wait: u64| {
        request("POST", "/v1/admin/shop/items")
            .key(&key)
            .retry(&retry.to_string())
            .json(&json!({"name": format!("item {retry}"), "wait_ms": wait}))
    };
    let leave = (0..40).map(|n| {
        let request = add(n, 20);
        let port = server.port;
        tokio::spawn(async move {
            let stream = request.begin(port).await;
            tokio::time::sleep(Duration::from_millis(n * 2)).await;
            drop(stream);
        })
    });
    for task in leave.collect::<Vec<_>>() {
        task.await.unwrap();
    }
    // Every request can be sent again, also while the first one still runs.
    for n in 0..40 {
        let begin = Instant::now();
        loop {
            let answer = server.send(add(n, 20)).await;
            if answer.status == 200 {
                break;
            }
            assert_eq!(answer.error().0, 503, "{answer:?}");
            assert!(begin.elapsed() < Duration::from_secs(20));
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    let (items, names, changes): (i64, i64, i64) = sqlx::query_as(
        "SELECT count(*), count(DISTINCT name),
            (SELECT count(*) FROM kernel.change WHERE kind = 'shop.item') FROM shop.item",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!((items, names, changes), (40, 40, 40));
}

/// A proxy closes `/v1/admin`. So nothing else may lead there, not even with a good key.
#[sqlx::test(migrations = false)]
async fn staff_have_one_address(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.view"]).await;
    let get = async |address: &str| server.send(request("GET", address).key(&key)).await.status;
    assert_eq!(get("/v1/admin/shop/items").await, 200);
    for other in [
        "/v1/shop/items",
        "/v1/Admin/shop/items",
        "/v1/%61dmin/shop/items",
        "/v1/admin%2Fshop/items",
        "/v1//admin/shop/items",
        "//v1/admin/shop/items",
        "/v1/shop/../admin/shop/items",
        "/v1/./admin/shop/items",
        "/v1/admin/shop/items/",
        "/admin/shop/items",
    ] {
        assert_eq!(get(other).await, 404, "{other}");
    }
}

/// Everybody on the internet can read it.
#[sqlx::test(migrations = false)]
async fn strangers_read_only_the_public_description(db: PgPool) {
    let server = start(&db).await;
    let answer = server.send(request("GET", "/v1/kernel/description")).await;
    let description = answer.json();
    let paths = description["paths"].as_object().unwrap();
    assert!(paths.contains_key("/v1/shop/baskets"));
    assert!(paths.keys().all(|address| !address.contains("/admin/")));
}
