//! The cart of a guest who signs in. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use axum::body::Body;
use axum::http::Request;
use cart::api::{BEFORE_CHANGE_LINE, LineChange};
use ecomminux_kernel::Module;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::hook::{Checking, Hook};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, BEN, Shop, shop, shop_with};
use tower::ServiceExt;

const PASSWORD: &str = "correct horse";

/// `who` is a header with its value.
async fn post(shop: &Shop, who: (&str, &str), what: &str, body: Value) -> (u16, Value) {
    let request = Request::post(format!("/v1/customer/{what}")).header(who.0, who.1);
    let request = request.header("Content-Type", "application/json");
    let request = request.body(Body::from(body.to_string())).unwrap();
    let answer = shop.router.clone().oneshot(request).await.unwrap();
    let status = answer.status().as_u16();
    let body = axum::body::to_bytes(answer.into_body(), 1 << 20).await;
    (status, serde_json::from_slice(&body.unwrap()).unwrap())
}

fn session((status, answer): (u16, Value)) -> String {
    assert_eq!(status, 200, "{answer}");
    format!("Bearer {}", answer["session"].as_str().unwrap())
}

async fn register(shop: &Shop, guest: &str, name: &str) -> String {
    let new = json!({"name": name, "email": format!("{name}@example.com"), "password": PASSWORD});
    session(post(shop, ("Visitor", guest), "accounts", new).await)
}

async fn sign_in(shop: &Shop, who: (&str, &str), name: &str) -> String {
    let input = json!({"email": format!("{name}@example.com"), "password": PASSWORD});
    session(post(shop, who, "sessions", input).await)
}

/// The lines in a channel, such as `11 x 2`.
async fn lines(shop: &Shop, who: (&str, &str), channel: &str) -> Vec<String> {
    let answer = shop.request(Some(who), "GET", channel, None, &Value::Null);
    let (status, cart) = answer.await;
    assert_eq!(status, 200, "{cart}");
    let lines = cart["lines"].as_array().unwrap().iter();
    let line = |line: &Value| {
        format!(
            "{} x {}",
            line["variant"].as_str().unwrap(),
            line["quantity"]
        )
    };
    lines.map(line).collect()
}

async fn put_in(shop: &Shop, who: (&str, &str), channel: &str, variant: &str, quantity: i64) {
    let body = json!({"variant": variant, "quantity": quantity});
    let address = format!("{channel}/lines");
    let answer = shop.request(Some(who), "POST", &address, None, &body).await;
    assert_eq!(answer.0, 200, "{answer:?}");
}

#[sqlx::test]
async fn the_cart_comes_along(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["A", "B", "C"]).await;
    let [a, b, c] = [0, 1, 2].map(|place: usize| ids[place].as_str());
    let guest = ("Visitor", ANNA);
    put_in(&shop, guest, "eu_web", b, 2).await;
    put_in(&shop, guest, "jp_web", c, 1).await;
    let eva = register(&shop, ANNA, "eva").await;
    let eva = ("Authorization", &*eva);
    assert_eq!(lines(&shop, eva, "eu_web").await, [format!("{b} x 2")]);
    assert_eq!(lines(&shop, eva, "jp_web").await, [format!("{c} x 1")]);
    assert!(lines(&shop, guest, "eu_web").await.is_empty());
    assert!(lines(&shop, guest, "jp_web").await.is_empty());
    let log = [
        "1 changed",
        "2 changed",
        "3 changed",
        "1 deleted",
        "4 changed",
        "2 deleted",
    ];
    assert_eq!(shop.log().await, log);

    // Later, again as a guest: one line that is new, one with more pieces and one with fewer.
    put_in(&shop, eva, "eu_web", c, 5).await;
    put_in(&shop, guest, "eu_web", a, 1).await;
    put_in(&shop, guest, "eu_web", c, 4).await;
    put_in(&shop, guest, "eu_web", b, 3).await;
    sign_in(&shop, guest, "eva").await;
    let expected = [format!("{b} x 3"), format!("{c} x 5"), format!("{a} x 1")];
    assert_eq!(lines(&shop, eva, "eu_web").await, expected);
    // Nothing is counted twice.
    sign_in(&shop, guest, "eva").await;
    assert_eq!(lines(&shop, eva, "eu_web").await, expected);
}

#[sqlx::test]
async fn only_the_cart_of_a_guest_moves(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["A"]).await;
    let eva = register(&shop, ANNA, "eva").await;
    let max = register(&shop, BEN, "max").await;
    let (eva, max) = (("Authorization", &*eva), ("Authorization", &*max));
    put_in(&shop, eva, "eu_web", &ids[0], 1).await;
    // Eva is signed in, and signs in as Max.
    sign_in(&shop, eva, "max").await;
    assert_eq!(lines(&shop, eva, "eu_web").await.len(), 1);
    assert!(lines(&shop, max, "eu_web").await.is_empty());
    // A wrong password moves nothing.
    let guest = ("Visitor", ANNA);
    put_in(&shop, guest, "eu_web", &ids[0], 7).await;
    let wrong = json!({"email": "max@example.com", "password": "wrong horse"});
    assert_eq!(post(&shop, guest, "sessions", wrong).await.0, 422);
    assert_eq!(lines(&shop, guest, "eu_web").await.len(), 1);
    assert!(lines(&shop, max, "eu_web").await.is_empty());
}

#[sqlx::test]
async fn what_does_not_fit_stays_with_the_guest(db: PgPool) {
    let shop = shop(&db).await;
    register(&shop, BEN, "eva").await;
    let (_, ids) = shop.product(&["A"]).await;
    let guest = ("Visitor", ANNA);
    put_in(&shop, guest, "eu_web", &ids[0], 1).await;
    // 98 lines of Eva, and 5 of the guest. Two are the same.
    let sql = "INSERT INTO cart.cart (owner, channel_id) VALUES ('customer 1', 1);
         INSERT INTO cart.line (cart_id, variant_id, quantity)
             SELECT 2, n, 1 FROM generate_series(1, 98) n;
         INSERT INTO cart.line (cart_id, variant_id, quantity)
             VALUES (1, 201, 1), (1, 202, 1), (1, 203, 1), (1, 98, 9)";
    sqlx::raw_sql(sql).execute(&db).await.unwrap();
    sign_in(&shop, guest, "eva").await;
    let lines = async |cart: i64| {
        let sql = format!(
            "SELECT variant_id || ' x ' || quantity FROM cart.line
             WHERE cart_id = {cart} AND variant_id > 97 ORDER BY id"
        );
        shop.texts(&sql).await
    };
    assert_eq!(lines(2).await, ["98 x 9", "201 x 1", "202 x 1"]);
    assert_eq!(lines(1).await, ["203 x 1"]);
    let count = shop.number("SELECT count(*) FROM cart.line WHERE cart_id = 2");
    assert_eq!(count.await, 100);
}

struct TwoForEach;

impl Module for TwoForEach {
    fn name(&self) -> &'static str {
        "two_for_each"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["cart"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::check(&BEFORE_CHANGE_LINE, at_most_two)]
    }
}

async fn at_most_two(mut check: Checking<'_, LineChange>) -> Result<(), CommandError> {
    if check.input.quantity > 2 {
        check.refuse("quantity", "two_for_each", "Two for each buyer");
    }
    Ok(())
}

#[sqlx::test]
async fn no_line_gets_more_than_a_rule_allows(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(TwoForEach)]).await;
    let (_, ids) = shop.product(&["A"]).await;
    let eva = register(&shop, BEN, "eva").await;
    let (eva, guest) = (("Authorization", &*eva), ("Visitor", ANNA));
    put_in(&shop, eva, "eu_web", &ids[0], 2).await;
    put_in(&shop, guest, "eu_web", &ids[0], 2).await;
    sign_in(&shop, guest, "eva").await;
    assert_eq!(
        lines(&shop, eva, "eu_web").await,
        [format!("{} x 2", ids[0])]
    );
}

/// SC-001. Two guests sign in as the same customer, while each adds lines in another tab.
#[sqlx::test]
async fn no_line_is_lost(db: PgPool) {
    let shop = shop(&db).await;
    let skus: Vec<_> = (0..40).map(|n| format!("S{n}")).collect();
    let skus: Vec<_> = skus.iter().map(String::as_str).collect();
    let (_, ids) = shop.product(&skus).await;
    register(&shop, &"c".repeat(64), "eva").await;
    for round in ids.chunks(8) {
        let add = async |guest: &'static str, ids: &[String]| {
            for id in ids {
                put_in(&shop, ("Visitor", guest), "eu_web", id, 1).await;
            }
        };
        // The password takes a while, so both sign in twice at different moments.
        let enter = async |guest: &'static str| {
            sign_in(&shop, ("Visitor", guest), "eva").await;
            sign_in(&shop, ("Visitor", guest), "eva").await;
        };
        tokio::join!(
            add(ANNA, &round[..4]),
            add(BEN, &round[4..]),
            enter(ANNA),
            enter(BEN)
        );
    }
    let count = shop
        .number("SELECT count(DISTINCT variant_id) FROM cart.line")
        .await;
    assert_eq!(count, 40);
    for guest in [ANNA, BEN] {
        sign_in(&shop, ("Visitor", guest), "eva").await;
    }
    let sql = "SELECT count(*) FROM cart.line l JOIN cart.cart c ON c.id = l.cart_id
         WHERE c.owner = 'customer 1'";
    assert_eq!(shop.number(sql).await, 40);
    assert_eq!(shop.number("SELECT count(*) FROM cart.line").await, 40);
}
