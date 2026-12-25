//! HTTP gives the same decision as the command itself, and a repeat has no second effect. Needs
//! PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use ecomminux_kernel::access::{AddApp, CancelKey, CreateKey, SwitchOff};
use ecomminux_kernel::command::{CommandError, Database};
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{AddItem, Answer, EDIT, JOIN, Request, Server, TEST, VIEW, request, start};

async fn count(db: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM shop.item")
        .fetch_one(db)
        .await
        .unwrap()
}

fn add(name: &str) -> Request {
    request("POST", "/v1/shop/items").json(&json!({ "name": name }))
}

fn basket(retry: &str) -> Request {
    request("POST", "/v1/shop/baskets")
        .retry(retry)
        .json(&json!({"item": "a"}))
}

async fn visitor(server: &Server) -> String {
    let answer = server.send(request("POST", "/v1/kernel/visitors")).await;
    assert_eq!(answer.status, 200);
    answer.json()["visitor"].as_str().unwrap().to_owned()
}

/// Was it refused, for want of which permission? The command itself is asked first.
async fn compare(server: &Server, key: Option<&str>, label: &str) {
    let requests = [
        ("shop.edit", add("a")),
        ("shop.view", request("GET", "/v1/shop/items")),
        (
            "club.join",
            request("POST", "/v1/club/members").json(&json!({"name": "a"})),
        ),
        ("kernel.read_audit", request("GET", "/v1/kernel/audit")),
    ];
    for (place, (permission, request)) in requests.into_iter().enumerate() {
        let caller = match key {
            Some(key) => server.database.caller_of(key).await,
            None => Ok(ecomminux_kernel::access::Caller::visitor("somebody")),
        };
        let direct = match (caller, permission) {
            (Err(error), _) => Err(error),
            (Ok(caller), "shop.edit") => {
                let (name, quantity, wait_ms) = ("a".to_owned(), None, None);
                let add = AddItem {
                    name,
                    quantity,
                    wait_ms,
                };
                server.database.execute(&caller, &add).await.map(drop)
            }
            (Ok(caller), "shop.view") => server.database.check(&caller, &VIEW).await,
            (Ok(caller), "club.join") => server.database.check(&caller, &JOIN).await,
            (Ok(caller), _) => {
                let all = ecomminux_kernel::audit::AuditSearch::default();
                server.database.audit(&caller, &all).await.map(drop)
            }
        };
        let mut request = request.retry(&format!("{label} {place}"));
        if let Some(key) = key {
            request = request.key(key);
        }
        let answer = server.send(request).await;
        let expected = match &direct {
            Ok(()) => 200,
            Err(CommandError::NotAllowed(_)) if key.is_some() => 403,
            Err(CommandError::NotAllowed(_) | CommandError::UnknownCaller) => 401,
            Err(error) => panic!("{error:?}"),
        };
        assert_eq!(answer.status, expected, "{label}, {permission}: {answer:?}");
        if let Err(error) = direct {
            assert_eq!(answer.error().1, error.kind(), "{label}, {permission}");
            assert_eq!(answer.json()["detail"], error.to_string());
        }
    }
}

#[sqlx::test]
async fn http_decides_like_the_command(db: PgPool) {
    let server = start(&db).await;
    compare(&server, None, "visitor").await;
    let all = [EDIT.name(), VIEW.name(), JOIN.name(), "kernel.read_audit"];
    // Every combination of permissions.
    for set in 0..16_u32 {
        let mine: Vec<_> = (0..4)
            .filter(|n| set >> n & 1 == 1)
            .map(|n| all[n])
            .collect();
        let app = server.app(&mine).await;
        compare(&server, Some(&app), &format!("app {set}")).await;
    }
    // An agent never has more than its staff member.
    let staff = server.staff().await;
    let agent = server.agent(staff).await;
    let key = server.key(agent).await;
    let both = server.role(&["shop.edit", "shop.view", "club.join"]).await;
    compare(&server, Some(&key), "agent without a role").await;
    server.give(agent, both).await;
    compare(&server, Some(&key), "agent of staff without a role").await;
    server.give(staff, both).await;
    compare(&server, Some(&key), "agent").await;
    let off = SwitchOff { caller: staff };
    server.database.execute(&TEST, &off).await.unwrap();
    compare(&server, Some(&key), "agent of staff that is switched off").await;
}

#[sqlx::test]
async fn a_key_that_does_not_work_is_always_refused(db: PgPool) {
    let server = start(&db).await;
    let good = server.app(&["shop.view"]).await;
    let name = "Old".to_owned();
    let app = server.database.execute(&TEST, &AddApp { name }).await;
    let caller = app.unwrap();
    let create = CreateKey { caller, days: None };
    let cancelled = server.database.execute(&TEST, &create).await.unwrap();
    let cancel = CancelKey {
        key: cancelled.id(),
    };
    server.database.execute(&TEST, &cancel).await.unwrap();
    let visitor = visitor(&server).await;

    let bearer = |key: &str| format!("Bearer {key}");
    let changed = format!("{}x", &good[..good.len() - 1]);
    let two = format!("{good} {good}");
    for header in [
        bearer(cancelled.reveal()),
        bearer(&changed),
        bearer(""),
        bearer(&two),
        good.clone(),
        format!("Basic {good}"),
        "Bearer".to_owned(),
    ] {
        // Not even what a visitor may do.
        for request in [
            request("GET", "/v1/shop/public/1"),
            request("GET", "/v1/shop/items"),
            basket("a"),
            request("POST", "/v1/shop/secrets"),
        ] {
            let request = request
                .header("Visitor", &visitor)
                .header("Authorization", &header);
            let answer = server.send(request).await;
            assert_eq!(answer.error(), (401, "unknown_caller".into()), "{header}");
            assert_eq!(answer.header("www-authenticate"), Some("Bearer"));
        }
    }
    let twice = request("GET", "/v1/shop/items").key(&good).key(&good);
    assert_eq!(server.send(twice).await.status, 401);
    // In the address, a key is not a key, but only an unknown field.
    let in_address = format!("/v1/shop/items?access_key={good}");
    let answer = server.send(request("GET", in_address)).await;
    assert_eq!(answer.error(), (401, "not_allowed".into()));
    let lower = request("GET", "/v1/shop/items").header("authorization", &format!("bearer {good}"));
    assert_eq!(server.send(lower).await.status, 200);
}

#[sqlx::test]
async fn visitors_are_recognised_and_kept_apart(db: PgPool) {
    let server = start(&db).await;
    let (anna, bo) = (visitor(&server).await, visitor(&server).await);
    assert_ne!(anna, bo);
    assert_eq!(anna.len(), 64);
    let as_visitor = |text: &str| basket("same").header("Visitor", text);
    let repeated = |answer: &Answer| {
        assert_eq!(answer.status, 200, "{answer:?}");
        answer.header("idempotency-replayed").unwrap() == "true"
    };
    assert!(!repeated(&server.send(as_visitor(&anna)).await));
    assert!(repeated(&server.send(as_visitor(&anna)).await));
    // The same retry key of somebody else is another request.
    assert!(!repeated(&server.send(as_visitor(&bo)).await));
    assert_eq!(count(&db).await, 2);

    for wrong in [
        basket("x"),
        as_visitor(""),
        as_visitor("anna"),
        as_visitor(&anna[..32]),
        as_visitor(&anna.to_uppercase().replace(char::is_numeric, "A")),
        as_visitor(&anna).header("Visitor", &bo),
    ] {
        let answer = server.send(wrong).await;
        assert_eq!(answer.error(), (400, "visitor_required".into()));
    }
    // Reading what is public needs nothing.
    let id = sqlx::query_scalar::<_, i64>("SELECT min(id) FROM shop.item");
    let id = id.fetch_one(&db).await.unwrap();
    let read = request("GET", format!("/v1/shop/public/{id}"));
    let answer = server.send(read).await;
    assert_eq!(answer.json(), json!({"id": id.to_string(), "name": "a"}));
    // Signing in comes before other missing headers.
    let answer = server.send(add("a")).await;
    assert_eq!(answer.error(), (401, "not_allowed".into()));
    assert_eq!(count(&db).await, 2);
}

#[sqlx::test]
async fn a_repeat_gets_the_same_answer_and_has_no_effect(db: PgPool) {
    let server = start(&db).await;
    let key = server.app(&["shop.edit"]).await;
    let send = |name: &str, retry: &str| server.send(add(name).key(&key).retry(retry));
    let first = send("a", "1").await;
    let second = send("a", "1").await;
    assert_eq!((first.status, second.status), (200, 200));
    assert_eq!(first.text, second.text);
    assert!(first.json().is_string(), "an ID is text: {}", first.text);
    assert_eq!(first.header("idempotency-replayed"), Some("false"));
    assert_eq!(second.header("idempotency-replayed"), Some("true"));
    assert_ne!(first.request_id(), second.request_id());
    assert_eq!(send("b", "1").await.error(), (422, "key_reused".into()));
    assert_eq!(count(&db).await, 1);

    // Many copies at the same time.
    let together: Vec<_> = (0..20)
        .map(|_| {
            let request = add("c").key(&key).retry("2");
            let port = server.port;
            tokio::spawn(async move { request.send(port).await })
        })
        .collect();
    let mut answers = Vec::new();
    for task in together {
        answers.push(task.await.unwrap());
    }
    let done: Vec<_> = answers.iter().filter(|a| a.status == 200).collect();
    let new = done
        .iter()
        .filter(|a| a.header("idempotency-replayed") == Some("false"));
    assert_eq!(new.count(), 1);
    assert!(done.iter().all(|a| a.text == done[0].text));
    assert_eq!(count(&db).await, 2);

    // A repeat of the fields in the address counts too.
    let rename = |id: &str| {
        request("PATCH", format!("/v1/shop/items/{id}"))
            .key(&key)
            .retry("3")
            .json(&json!({"name": "new"}))
    };
    let id = first.json().as_str().unwrap().to_owned();
    assert_eq!(server.send(rename(&id)).await.text, "null");
    let other = server.send(rename("999")).await;
    assert_eq!(other.error(), (422, "key_reused".into()));

    // Not saved, and the client is not told that a repeat is safe.
    let secret = server
        .send(request("POST", "/v1/shop/secrets").key(&key))
        .await;
    assert_eq!(secret.json(), json!("only-shown-once"));
    assert_eq!(secret.header("idempotency-replayed"), None);
    assert_eq!(secret.header("cache-control"), Some("no-store"));
}

/// The time that HTTP adds. Run it with `--release -- --ignored --nocapture`.
#[sqlx::test]
#[ignore = "a measurement"]
async fn how_much_time_http_adds(db: PgPool) {
    use std::time::Instant;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let server = start(&db).await;
    let key = server.app(&["shop.edit"]).await;
    let database: &Database = &server.database;
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", server.port))
        .await
        .unwrap();
    stream.set_nodelay(true).unwrap();
    let (mut direct, mut http) = (Vec::new(), Vec::new());
    let mut buffer = vec![0; 4096];
    for n in 0..3000 {
        let retry = ecomminux_kernel::command::RetryKey::new(format!("direct {n}")).unwrap();
        let item = AddItem {
            name: "a".to_owned(),
            quantity: None,
            wait_ms: None,
        };
        let begin = Instant::now();
        // An access key is also looked up without HTTP.
        let caller = database.caller_of(&key).await.unwrap();
        database.execute_once(&caller, &retry, &item).await.unwrap();
        direct.push(begin.elapsed());

        let text = format!(
            "POST /v1/shop/items HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {key}\r\n\
             Idempotency-Key: http {n}\r\nContent-Type: application/json\r\n\
             Content-Length: 12\r\n\r\n{{\"name\":\"a\"}}"
        );
        let begin = Instant::now();
        stream.write_all(text.as_bytes()).await.unwrap();
        let count = stream.read(&mut buffer).await.unwrap();
        http.push(begin.elapsed());
        assert!(buffer[..count].starts_with(b"HTTP/1.1 200"));
    }
    direct.sort();
    http.sort();
    println!(
        "middle time: direct {:?}, HTTP {:?}",
        direct[1500], http[1500]
    );
}
