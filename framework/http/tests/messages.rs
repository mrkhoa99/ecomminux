//! Messages of companies have other rules than requests of clients. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use sqlx::postgres::PgPool;
use support::{request, start};

const ADDRESS: &str = "/v1/shop/messages/bank";

/// The sample module saves what it gets as `field|header|bytes`.
async fn taken(db: &PgPool) -> Vec<String> {
    let sql = "DELETE FROM shop.item RETURNING name";
    sqlx::query_scalar(sql).fetch_all(db).await.unwrap()
}

#[sqlx::test]
async fn the_exact_bytes_arrive(db: PgPool) {
    let server = start(&db).await;
    let body = b"{ \"b\": 1,\n\"a\":\xff }";
    let message = request("POST", ADDRESS).header("Bank-Signature", "s 1");
    let answer = server.send(message.bytes(body)).await;
    assert_eq!((answer.status, answer.text.as_str()), (200, "{}"));
    assert_eq!(answer.header("idempotency-replayed"), None);
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    let expected = format!("bank|s 1|{body:?}");
    assert_eq!(taken(&db).await, [expected]);
    // Nothing is needed, and the names of headers have no form.
    let message = request("POST", ADDRESS).header("BANK-signature", "a");
    let message = message.header("bank-signature", "b");
    assert_eq!(server.send(message).await.status, 200);
    assert_eq!(taken(&db).await, ["bank|a, b|[]"]);
}

/// Headers that mean something for a client mean nothing here.
#[sqlx::test]
async fn headers_of_the_company(db: PgPool) {
    let server = start(&db).await;
    for (name, value) in [
        ("Authorization", "Basic YTpi"),
        ("Authorization", "Bearer something"),
        ("Visitor", "nobody"),
        ("Idempotency-Key", ""),
        ("Idempotency-Key", "the same"),
        ("Idempotency-Key", "the same"),
        ("Content-Type", "text/xml"),
        ("Content-Type", "application/x-www-form-urlencoded"),
    ] {
        let message = request("POST", ADDRESS).header(name, value).bytes(b"a=1");
        assert_eq!(server.send(message).await.status, 200, "{name} {value}");
        assert_eq!(taken(&db).await.len(), 1, "{name} {value}");
    }
    // Some companies add something to the address.
    let message = request("POST", format!("{ADDRESS}?try=2&try=3"));
    assert_eq!(server.send(message).await.status, 200);
    assert_eq!(taken(&db).await, ["bank||[]"]);
}

#[sqlx::test]
async fn errors_have_the_usual_form(db: PgPool) {
    let server = start(&db).await;
    let refused = request("POST", ADDRESS).bytes(b"wrong");
    let answer = server.send(refused).await;
    assert_eq!(answer.error(), (422, "invalid_input".to_owned()));
    let large = request("POST", ADDRESS).bytes(&vec![b'a'; 1024 * 1024 + 1]);
    assert_eq!(server.send(large).await.error().0, 413);
    assert_eq!(server.send(request("GET", ADDRESS)).await.error().0, 405);
    let broken = request("POST", ADDRESS).bytes(b"panic");
    assert_eq!(server.send(broken).await.error().0, 500);
    assert!(taken(&db).await.is_empty());
}
