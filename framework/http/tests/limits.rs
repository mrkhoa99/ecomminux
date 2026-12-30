//! One sender that sends too much does not slow down the others. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, Instant};

use ecomminux_http::Limits;
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{Answer, Request, Server, request, start_with};
use tokio::task::JoinSet;

/// The test itself is the proxy, so it can be many senders.
async fn start(db: &PgPool, per_minute: u32, at_once: u32) -> (Server, Limits) {
    let proxy = "127.0.0.1".parse().unwrap();
    let limits = Limits::new(per_minute, at_once, vec![proxy]);
    (start_with(db, Some(limits.clone())).await, limits)
}

fn from(sender: &str, request: Request) -> Request {
    request.header("X-Forwarded-For", sender)
}

fn refused(answer: &Answer) -> u64 {
    assert_eq!(answer.error(), (429, "too_many_requests".to_owned()));
    assert!(answer.header("request-id").is_some());
    answer.header("retry-after").unwrap().parse().unwrap()
}

#[sqlx::test]
async fn too_many_are_refused_before_any_work(db: PgPool) {
    // 10 at once, and then 1 each second.
    let (server, limits) = start(&db, 60, 0).await;
    let key = server.app(&["shop.edit"]).await;
    let add = |n: u32| {
        let add = request("POST", "/v1/admin/shop/items")
            .key(&key)
            .retry(&n.to_string());
        from("1.1.1.1", add.json(&json!({"name": "a"})))
    };
    let begin = Instant::now();
    let mut saved = 0;
    for n in 0..30 {
        let answer = server.send(add(n)).await;
        if answer.status == 200 {
            saved += 1;
        } else {
            assert!((1..=2).contains(&refused(&answer)));
        }
    }
    let most = 11 + begin.elapsed().as_secs();
    assert!((10..=most).contains(&saved), "{saved}");
    let count = "SELECT count(*) FROM shop.item";
    let count: i64 = sqlx::query_scalar(count).fetch_one(&db).await.unwrap();
    assert_eq!(u64::try_from(count).unwrap(), saved);
    assert_eq!(limits.status().refused, 30 - saved);

    // An address that does not exist, a wrong key and a new visitor count as well.
    for (sender, one) in [
        ("3.3.3.1", request("GET", "/v1/nothing")),
        (
            "3.3.3.2",
            request("GET", "/v1/admin/shop/items").key("wrong"),
        ),
        ("3.3.3.3", request("POST", "/v1/kernel/visitors")),
        ("3.3.3.4", request("POST", "/v1/shop/messages/bank")),
    ] {
        let mut answers = JoinSet::new();
        for _ in 0..30 {
            answers.spawn(from(sender, one.clone()).send(server.port));
        }
        let answers = answers.join_all().await;
        let count = answers.iter().filter(|answer| answer.status == 429).count();
        assert!(count >= 10, "{sender}: {count}");
    }
}

#[sqlx::test]
async fn an_expensive_endpoint_counts_more(db: PgPool) {
    let (server, _) = start(&db, 60, 0).await;
    let key = server.app(&["shop.edit"]).await;
    let secret = || {
        from(
            "1.1.1.1",
            request("POST", "/v1/admin/shop/secrets").key(&key),
        )
    };
    // Each one counts as 5.
    assert_eq!(server.send(secret()).await.status, 200);
    assert_eq!(server.send(secret()).await.status, 200);
    refused(&server.send(secret()).await);
    let other = from(
        "2.2.2.2",
        request("POST", "/v1/admin/shop/secrets").key(&key),
    );
    assert_eq!(server.send(other).await.status, 200);
}

/// SC-001: 200 slow requests of one sender would keep all 10 connections to the database busy for 6 seconds.
#[sqlx::test]
async fn a_greedy_sender_does_not_slow_down_the_others(db: PgPool) {
    let (server, _) = start(&db, 0, 4).await;
    let key = server.app(&["shop.edit"]).await;
    let mut rounds = Vec::new();
    // Other tests use the same processors, and can slow down one request. But without the limit, every round is slow.
    for round in 0..3 {
        rounds.push(longest_of_the_others(&server, &key, round).await);
        if rounds[rounds.len() - 1] < Duration::from_secs(1) {
            return;
        }
    }
    panic!("{rounds:?}");
}

async fn longest_of_the_others(server: &Server, key: &str, round: u32) -> Duration {
    let add = |sender: String, n: u32, wait: u32| {
        let retry = format!("{round} {sender} {n}");
        let add = request("POST", "/v1/admin/shop/items")
            .key(key)
            .retry(&retry);
        from(&sender, add.json(&json!({"name": "a", "wait_ms": wait})))
    };
    let mut greedy = JoinSet::new();
    for n in 0..200 {
        greedy.spawn(add("1.1.1.1".to_owned(), n, 300).send(server.port));
        if n % 20 == 19 {
            // The operating system refuses more than 128 new connections at the same moment.
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    let mut longest = Duration::ZERO;
    for n in 0..30 {
        let begin = Instant::now();
        let answer = add(format!("2.2.2.{n}"), n, 0).send(server.port).await;
        assert_eq!(answer.status, 200, "{answer:?}");
        longest = longest.max(begin.elapsed());
    }
    // The first ones wait for their turn, and the ones that wait too long are told so.
    let answers = greedy.join_all().await;
    let done = answers.iter().filter(|answer| answer.status == 200).count();
    assert!((60..=150).contains(&done), "{done}");
    let late = answers.iter().filter(|answer| answer.status != 200);
    assert!(late.map(refused).all(|wait| wait == 1));
    longest
}

/// A client that goes away gives its place back.
#[sqlx::test]
async fn nobody_keeps_a_place_for_ever(db: PgPool) {
    let (server, _) = start(&db, 0, 1).await;
    let key = server.app(&["shop.edit"]).await;
    let slow = request("POST", "/v1/admin/shop/items")
        .key(&key)
        .retry("slow");
    let slow = from("1.1.1.1", slow.json(&json!({"name": "a", "wait_ms": 200})));
    let panic = from("1.1.1.1", request("GET", "/v1/shop/broken/panic"));
    for _ in 0..3 {
        drop(slow.begin(server.port).await);
        assert_eq!(server.send(panic.clone()).await.status, 500);
    }
    let last = from("1.1.1.1", request("POST", "/v1/kernel/visitors"));
    assert_eq!(server.send(last).await.status, 200);
}
