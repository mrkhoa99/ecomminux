//! Pages, and the audit record as the first list. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ecomminux_kernel::audit::AuditSearch;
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
    let key = server.app(&["shop.view", "kernel.read_audit"]).await;
    fill(&db, 250).await;
    for limit in ["", "limit=1", "limit=50", "limit=100", "limit=99"] {
        let ids = all(&server, &key, &format!("/v1/shop/items?{limit}")).await;
        assert_eq!(ids, (1..=250).collect::<Vec<_>>(), "{limit}");
    }
    let odd = all(&server, &key, "/v1/shop/items?name=item%201&limit=25").await;
    assert_eq!(odd.len(), 125);

    // New entries arrive while a client reads the audit record.
    let stop = Arc::new(AtomicBool::new(false));
    let add = |n: u32| AddItem {
        name: format!("new {n}"),
        quantity: None,
        wait_ms: None,
    };
    for n in 0..60 {
        server.database.execute(&TEST, &add(n)).await.unwrap();
    }
    let sql = "SELECT id FROM kernel.audit ORDER BY id DESC";
    let before: Vec<i64> = sqlx::query_scalar(sql).fetch_all(&db).await.unwrap();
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
        let mut ids = all(&server, &key, "/v1/kernel/audit?limit=7").await;
        assert!(
            ids.is_sorted_by(|a, b| a > b),
            "twice or in the wrong order"
        );
        ids.retain(|id| *id <= before[0]);
        assert_eq!(ids, before);
    }
    stop.store(true, Ordering::SeqCst);
    writer.await.unwrap();
}

#[sqlx::test]
async fn a_changed_place_is_an_input_error(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.view", "kernel.read_audit"]).await;
    fill(&db, 5).await;
    let page = get(&server, &key, "/v1/shop/items?limit=2").await.json();
    let next = page["next"].as_str().unwrap();
    let entry = "/v1/kernel/audit/1/changes";
    let short = &next[..next.len() - 1];
    for address in [
        format!("/v1/shop/items?after={next}&name=a"),
        format!("/v1/shop/items?after={next}ff"),
        format!("/v1/shop/items?after={next}41"),
        format!("/v1/shop/items?after={short}"),
        "/v1/shop/items?after=1".to_owned(),
        "/v1/shop/items?after=".to_owned(),
        format!("/v1/kernel/audit?after={next}"),
        format!("{entry}?after={next}"),
    ] {
        let answer = get(&server, &key, &address).await;
        assert_eq!(answer.error(), (422, "invalid_input".into()), "{address}");
        assert_eq!(answer.problems(), [("after".into(), "invalid".into())]);
    }
    for limit in ["0", "101", "x", ""] {
        let answer = get(&server, &key, &format!("/v1/shop/items?limit={limit}")).await;
        assert_eq!(answer.problems(), [("limit".into(), "invalid".into())]);
    }
}

#[sqlx::test]
async fn the_audit_record_is_the_same_as_on_the_command_line(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["kernel.read_audit"]).await;
    let staff = server.staff().await;
    server.agent(staff).await;
    for name in ["a", ""] {
        let item = AddItem {
            name: name.to_owned(),
            quantity: None,
            wait_ms: None,
        };
        let _ = server.database.execute(&TEST, &item).await;
    }
    let owned = |text: &str| Some(text.to_owned());
    let base = AuditSearch {
        limit: 100,
        ..AuditSearch::default()
    };
    let middle: (i64, String) = sqlx::query_as(
        "SELECT id, to_char(ended_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"')
         FROM kernel.audit ORDER BY id OFFSET 2 LIMIT 1",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    let time = humantime::parse_rfc3339(&middle.1).unwrap();
    for (address, search) in [
        (String::new(), base.clone()),
        (
            "caller=system%20test".into(),
            AuditSearch {
                caller: owned("system test"),
                ..base.clone()
            },
        ),
        (
            "command=shop.add_item&result=saved".into(),
            AuditSearch {
                command: owned("shop.add_item"),
                result: owned("saved"),
                ..base.clone()
            },
        ),
        (
            "result=invalid_input".into(),
            AuditSearch {
                result: owned("invalid_input"),
                ..base.clone()
            },
        ),
        (
            "record=shop.item:1".into(),
            AuditSearch {
                record: Some(("shop.item".to_owned(), 1)),
                ..base.clone()
            },
        ),
        (
            format!("staff={staff}"),
            AuditSearch {
                staff: Some(staff),
                ..base.clone()
            },
        ),
        (
            format!("since={}", middle.1),
            AuditSearch {
                since: Some(time),
                ..base.clone()
            },
        ),
        (
            format!("until={}", middle.1),
            AuditSearch {
                until: Some(time),
                ..base.clone()
            },
        ),
    ] {
        let expected = server.database.audit(&TEST, &search).await.unwrap();
        let expected: Vec<i64> = expected.iter().map(|entry| entry.id).collect();
        let found = all(
            &server,
            &key,
            &format!("/v1/kernel/audit?limit=2&{address}"),
        )
        .await;
        assert_eq!(found, expected, "{address}");
        assert_eq!(found.is_empty(), address.starts_with("staff"), "{address}");
    }

    let record = "/v1/kernel/audit?record=shop.item:1";
    let entry = &get(&server, &key, record).await.json()["items"][0];
    assert_eq!(entry["command"], "shop.add_item");
    assert_eq!(entry["caller"], "system test");
    assert_eq!(entry["result"], "saved");
    assert_eq!(entry["change_count"], "1");
    assert!(entry["ended_at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(entry["changes"][0]["record_id"], "1");
    for wrong in ["record=x", "record=x:y", "staff=x", "since=yesterday"] {
        let answer = get(&server, &key, &format!("/v1/kernel/audit?{wrong}")).await;
        let field = wrong.split('=').next().unwrap().to_owned();
        assert_eq!(answer.problems(), [(field, "invalid".into())]);
    }

    // An entry with many changes.
    let id = entry["id"].as_str().unwrap();
    sqlx::query(
        "INSERT INTO kernel.audit_change (audit_id, position, kind, record_id, action)
         SELECT $1, n, 'shop.item', n, 'changed' FROM generate_series(2, 120) n",
    )
    .bind(id.parse::<i64>().unwrap())
    .execute(&db)
    .await
    .unwrap();
    let changes = format!("/v1/kernel/audit/{id}/changes?limit=50");
    let mut found = Vec::new();
    let mut after = String::new();
    for size in [50, 50, 20] {
        let page = get(&server, &key, &format!("{changes}{after}"))
            .await
            .json();
        let items = page["items"].as_array().unwrap();
        assert_eq!(items.len(), size);
        found.extend(
            items
                .iter()
                .map(|i| i["record_id"].as_str().unwrap().to_owned()),
        );
        after = format!("&after={}", page["next"].as_str().unwrap_or_default());
    }
    assert_eq!(after, "&after=");
    found.sort();
    found.dedup();
    assert_eq!(found.len(), 120);
}
