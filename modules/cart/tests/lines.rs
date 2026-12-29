//! The spec `039-cart-lines`. Written from the spec. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::Duration;

use cart::api::{BEFORE_CHANGE_LINE, EmptyCart, LineChange, lock_cart};
use catalog::api::{ChannelCode, EditChannel, SetProductState};
use ecomminux_kernel::Module;
use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx};
use ecomminux_kernel::hook::{Checking, Hook};
use pricing::api::{AddPriceList, SetListPrices};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, BEN, Shop, mistakes, shop, shop_with};

fn changed(lines: u32, pieces: u32) -> (u16, Value) {
    (200, json!({"lines": lines, "pieces": pieces}))
}

#[sqlx::test]
async fn a_guest_adds_changes_and_removes(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["S", "M", "L"]).await;
    let (s, m, l) = (ids[0].as_str(), ids[1].as_str(), ids[2].as_str());
    for id in &ids {
        shop.price(id, "10").await;
        shop.stock(id, 500).await;
    }
    assert_eq!(
        shop.send(ANNA, "GET", "eu_web", Value::Null).await,
        (200, json!({"lines": []}))
    );
    assert_eq!(shop.put_in(ANNA, m, 2).await, changed(1, 2));
    assert_eq!(shop.log().await, ["1 changed"]);
    assert_eq!(shop.put_in(ANNA, s, 1).await, changed(2, 3));
    assert_eq!(shop.put_in(ANNA, m, 3).await, changed(2, 6));
    assert_eq!(shop.put_in(ANNA, l, 1).await, changed(3, 7));
    // In the order in which they were added.
    assert_eq!(
        shop.short(ANNA).await,
        [format!("{m} x 5"), format!("{s} x 1"), format!("{l} x 1")]
    );

    let line = format!("eu_web/lines/{m}");
    assert_eq!(
        shop.send(ANNA, "PUT", &line, json!({"quantity": 1})).await,
        changed(3, 3)
    );
    assert_eq!(
        shop.send(ANNA, "PUT", &line, json!({"quantity": 4})).await,
        changed(3, 6)
    );
    let log = shop.log().await.len();
    assert_eq!(
        shop.send(ANNA, "PUT", &line, json!({"quantity": 4})).await,
        changed(3, 6)
    );
    assert_eq!(shop.log().await.len(), log);
    assert_eq!(shop.short(ANNA).await[0], format!("{m} x 4"));
    assert_eq!(
        shop.send(ANNA, "DELETE", &line, Value::Null).await,
        changed(2, 2)
    );
    assert_eq!(shop.log().await[log..], ["1 changed"]);
    // It is gone.
    assert_eq!(
        shop.send(ANNA, "DELETE", &line, Value::Null).await,
        changed(2, 2)
    );
    assert_eq!(
        shop.send(ANNA, "PUT", &line, json!({"quantity": 4}))
            .await
            .0,
        404
    );
    assert_eq!(shop.log().await.len(), log + 1);
    assert_eq!(
        shop.short(ANNA).await,
        [format!("{s} x 1"), format!("{l} x 1")]
    );

    assert_eq!(
        shop.send(ANNA, "DELETE", "eu_web/lines", Value::Null).await,
        changed(0, 0)
    );
    assert_eq!(
        shop.send(ANNA, "DELETE", "eu_web/lines", Value::Null).await,
        changed(0, 0)
    );
    assert_eq!(shop.log().await.len(), log + 2);
    assert_eq!(shop.short(ANNA).await.len(), 0);
}

#[sqlx::test]
async fn nobody_sees_the_cart_of_another_one(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["S"]).await;
    let s = ids[0].as_str();
    shop.price(s, "10").await;
    shop.stock(s, 500).await;
    let keys = [shop.app("One").await, shop.app("Two").await].map(|key| format!("Bearer {key}"));
    let everybody = [
        ("Visitor", ANNA),
        ("Visitor", BEN),
        ("Authorization", keys[0].as_str()),
        ("Authorization", keys[1].as_str()),
    ];
    for (number, who) in (1..).zip(everybody) {
        let line = json!({"variant": s, "quantity": number});
        let answer = shop
            .request(Some(who), "POST", "eu_web/lines", None, &line)
            .await;
        assert_eq!(answer, changed(1, number));
        // The same buyer has another cart in the other channel.
        let (_, other) = shop
            .request(Some(who), "GET", "jp_web", None, &Value::Null)
            .await;
        assert_eq!(other["lines"], json!([]));
    }
    // Ben can only change his own.
    shop.send(
        BEN,
        "PUT",
        &format!("eu_web/lines/{s}"),
        json!({"quantity": 50}),
    )
    .await;
    for (number, who) in [1, 50, 3, 4].into_iter().zip(everybody) {
        let (_, cart) = shop
            .request(Some(who), "GET", "eu_web", None, &Value::Null)
            .await;
        assert_eq!(cart["lines"][0]["quantity"], number);
    }
    shop.send(BEN, "DELETE", "eu_web/lines", Value::Null).await;
    assert_eq!(shop.short(ANNA).await, [format!("{s} x 1")]);
    // A change in one channel does not touch the cart in the other one.
    let line = json!({"variant": s, "quantity": 7});
    assert_eq!(
        shop.send(ANNA, "POST", "jp_web/lines", line).await,
        changed(1, 7)
    );
    assert_eq!(shop.short(ANNA).await, [format!("{s} x 1")]);
    shop.send(ANNA, "DELETE", "jp_web/lines", Value::Null).await;
    assert_eq!(shop.short(ANNA).await, [format!("{s} x 1")]);
    // Without the header, there is no cart to find again.
    let (status, cart) = shop
        .request(None, "GET", "eu_web", None, &Value::Null)
        .await;
    assert_eq!((status, cart), (200, json!({"lines": []})));
    let line = json!({"variant": s, "quantity": 1});
    let (status, _) = shop
        .request(None, "POST", "eu_web/lines", None, &line)
        .await;
    assert_eq!(status, 400);
    // The secret text of a guest is not saved.
    let secret = "SELECT count(*) FROM cart.cart WHERE owner LIKE '%aaaaaaaa%'";
    assert_eq!(shop.number(secret).await, 0);
}

#[sqlx::test]
async fn a_request_that_is_sent_twice_counts_once(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["S"]).await;
    let line = json!({"variant": ids[0], "quantity": 2});
    for _ in 0..2 {
        let who = Some(("Visitor", ANNA));
        let answer = shop
            .request(who, "POST", "eu_web/lines", Some("same"), &line)
            .await;
        assert_eq!(answer, changed(1, 2));
    }
}

#[sqlx::test]
async fn wrong_requests_change_nothing(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["S", "M"]).await;
    let draft = json!({"name": "Draft", "variants": [{"sku": "DRAFT"}]});
    shop.run::<catalog::api::CreateProduct>(draft)
        .await
        .unwrap();
    let draft = shop
        .texts("SELECT id::text FROM catalog.variant WHERE sku = 'DRAFT'")
        .await;
    let (s, m) = (ids[0].as_str(), ids[1].as_str());
    assert_eq!(shop.put_in(ANNA, s, 99_999).await, changed(1, 99_999));
    for (variant, quantity, expected) in [
        (m, 0, "quantity invalid"),
        (m, -1, "quantity invalid"),
        (m, 100_001, "quantity invalid"),
        (s, 2, "quantity too_large"),
        ("999", 1, "variant unknown"),
        (draft[0].as_str(), 1, "variant unknown"),
    ] {
        let (status, answer) = shop.put_in(ANNA, variant, quantity).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec![expected.to_owned()])
        );
    }
    let line = format!("eu_web/lines/{s}");
    for quantity in [0, 100_001] {
        let (_, answer) = shop
            .send(ANNA, "PUT", &line, json!({"quantity": quantity}))
            .await;
        assert_eq!(mistakes(&answer), ["quantity invalid"]);
    }
    assert_eq!(shop.short(ANNA).await, [format!("{s} x 99999 no_price")]);
    assert_eq!(shop.put_in(ANNA, s, 1).await, changed(1, 100_000));
    let (status, _) = shop.send(ANNA, "PUT", &line, json!({"quantity": 1})).await;
    assert_eq!(status, 200);
    let most = json!({"quantity": 100_000});
    assert_eq!(
        shop.send(ANNA, "PUT", &line, most).await,
        changed(1, 100_000)
    );
    // Ben has no cart after a mistake.
    shop.put_in(BEN, "999", 1).await;
    assert_eq!(shop.number("SELECT count(*) FROM cart.cart").await, 1);

    // 100 lines, and not one more.
    let skus: Vec<_> = (0..100).map(|n| format!("V{n}")).collect();
    for part in skus.chunks(50) {
        let part: Vec<_> = part.iter().map(String::as_str).collect();
        for id in shop.product(&part).await.1 {
            shop.put_in(BEN, &id, 1).await;
        }
    }
    assert_eq!(shop.lines(BEN).await.len(), 100);
    let (status, answer) = shop.put_in(BEN, s, 1).await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec!["lines too_many".to_owned()])
    );
    // A line that is there can still get more.
    let first = shop.lines(BEN).await[0]["variant"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(shop.put_in(BEN, &first, 1).await, changed(100, 101));
}

#[sqlx::test]
async fn a_closed_channel_has_no_cart(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["S"]).await;
    shop.put_in(ANNA, &ids[0], 1).await;
    let edit =
        |version: &str, open: bool| json!({"channel": "eu_web", "version": version, "open": open});
    shop.run::<EditChannel>(edit("2", false)).await.unwrap();
    let line = format!("eu_web/lines/{}", ids[0]);
    for (method, address, body) in [
        ("GET", "eu_web", Value::Null),
        ("GET", "9", Value::Null),
        (
            "POST",
            "eu_web/lines",
            json!({"variant": ids[0], "quantity": 1}),
        ),
        ("POST", "9/lines", json!({"variant": ids[0], "quantity": 1})),
        ("PUT", &line, json!({"quantity": 1})),
        ("DELETE", &line, Value::Null),
        ("DELETE", "eu_web/lines", Value::Null),
    ] {
        assert_eq!(
            shop.send(ANNA, method, address, body).await.0,
            404,
            "{method} {address}"
        );
    }
    shop.run::<EditChannel>(edit("3", true)).await.unwrap();
    assert_eq!(shop.lines(ANNA).await.len(), 1);
    // The market counts too.
    sqlx::raw_sql("UPDATE catalog.market SET open = false")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(shop.put_in(ANNA, &ids[0], 1).await.0, 404);
}

#[sqlx::test]
async fn a_cart_has_the_prices_and_problems_of_now(db: PgPool) {
    let shop = shop(&db).await;
    let (product, ids) = shop.product(&["S", "M"]).await;
    let (s, m) = (ids[0].as_str(), ids[1].as_str());
    let card = json!({"name": "Gift", "variants": [{"sku": "GIFT", "delivery": "gift_card"}]});
    let card = shop.add(card).await.1[0].clone();
    shop.price(s, "19.90").await;
    shop.price(&card, "50").await;
    shop.stock(s, 3).await;
    // Everything can be added, because it is only a wish.
    for (variant, quantity) in [(s, 5), (m, 1), (card.as_str(), 1000)] {
        assert_eq!(shop.put_in(ANNA, variant, quantity).await.0, 200);
    }
    let euro = |amount: &str| json!({"amount": amount, "currency": "EUR"});
    let lines = shop.lines(ANNA).await;
    let first = json!({"variant": s, "product": product, "sku": "S", "quantity": 5,
        "price": euro("19.90"), "total": euro("99.50"), "problem": "not_enough", "available": 3});
    assert_eq!(lines[0], first);
    let second = json!({"variant": m, "product": product, "sku": "M", "quantity": 1,
        "price": null, "total": null, "problem": "no_price", "available": null});
    assert_eq!(lines[1], second);
    assert_eq!(
        (&lines[2]["problem"], &lines[2]["total"]),
        (&Value::Null, &euro("50000.00"))
    );
    // Looking and adding reserve nothing.
    assert_eq!(
        shop.number("SELECT count(*) FROM inventory.reservation")
            .await,
        0
    );

    // Exactly enough.
    shop.stock(s, 2).await;
    assert_eq!(shop.short(ANNA).await[0], format!("{s} x 5"));
    shop.stock(s, -5).await;
    assert_eq!(shop.short(ANNA).await[0], format!("{s} x 5 not_enough 0"));
    shop.stock(s, 50).await;

    // From 5 pieces on, one costs less.
    let list = json!({"market": "1", "name": "Many"});
    let list = shop.run::<AddPriceList>(list).await.unwrap().id.to_string();
    let prices = json!([{"variant": s, "quantity": 5, "price": euro("15")}]);
    shop.run::<SetListPrices>(json!({"id": list, "prices": prices}))
        .await
        .unwrap();
    let begin = "UPDATE pricing.price_list SET starts_at = now() - interval '1 day', since = now() - interval '1 day';
         UPDATE pricing.list_price SET since = now() - interval '1 day'";
    sqlx::raw_sql(begin).execute(&db).await.unwrap();
    let line = shop.lines(ANNA).await.swap_remove(0);
    assert_eq!(
        (&line["price"], &line["total"]),
        (&euro("15.00"), &euro("75.00"))
    );
    shop.send(
        ANNA,
        "PUT",
        &format!("eu_web/lines/{s}"),
        json!({"quantity": 4}),
    )
    .await;
    assert_eq!(shop.lines(ANNA).await[0]["total"], euro("79.60"));

    // Nobody learns more about a product that is not for sale.
    let archive = json!({"id": product, "version": "2", "state": "archived"});
    shop.run::<SetProductState>(archive).await.unwrap();
    let gone = json!({"variant": s, "product": null, "sku": null, "quantity": 4,
        "price": null, "total": null, "problem": "not_for_sale", "available": null});
    let lines = shop.lines(ANNA).await;
    assert_eq!((&lines[0], &lines[2]["problem"]), (&gone, &Value::Null));
    // It can become less, but not more.
    let line = format!("eu_web/lines/{s}");
    assert_eq!(
        shop.send(ANNA, "PUT", &line, json!({"quantity": 2}))
            .await
            .0,
        200
    );
    let (_, answer) = shop.send(ANNA, "PUT", &line, json!({"quantity": 3})).await;
    assert_eq!(mistakes(&answer), ["variant unknown"]);
    assert_eq!(shop.send(ANNA, "DELETE", &line, Value::Null).await.0, 200);
}

/// Two pieces of each variant for a buyer.
struct TwoForEach;

impl Module for TwoForEach {
    fn name(&self) -> &'static str {
        "two_for_each"
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::check(&BEFORE_CHANGE_LINE, at_most_two)]
    }
}

async fn at_most_two(mut check: Checking<'_, LineChange>) -> Result<(), CommandError> {
    let change = check.input;
    assert_eq!((change.channel, change.market), (1, 1));
    assert!(change.cart > 0 && change.variant > 0);
    if change.quantity > 2 {
        check.refuse("quantity", "two_for_each", "Two for each buyer");
    }
    Ok(())
}

#[sqlx::test]
async fn a_module_refuses_a_change(db: PgPool) {
    let old = shop(&db).await;
    let (_, ids) = old.product(&["S", "M"]).await;
    let s = ids[0].as_str();
    old.put_in(BEN, s, 9).await;
    let shop = shop_with(&db, vec![Box::new(TwoForEach)]).await;
    assert_eq!(shop.put_in(ANNA, s, 2).await.0, 200);
    let (status, answer) = shop.put_in(ANNA, s, 1).await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec!["quantity two_for_each".to_owned()])
    );
    let line = format!("eu_web/lines/{s}");
    let (status, _) = shop.send(ANNA, "PUT", &line, json!({"quantity": 3})).await;
    assert_eq!(status, 422);
    assert_eq!(shop.short(ANNA).await, [format!("{s} x 2 no_price")]);
    // The cart is older than the rule. The buyer can take out some pieces, or all.
    assert_eq!(
        shop.send(BEN, "PUT", &line, json!({"quantity": 5})).await.0,
        200
    );
    assert_eq!(
        shop.send(BEN, "PUT", &line, json!({"quantity": 6})).await.0,
        422
    );
    assert_eq!(shop.send(BEN, "DELETE", &line, Value::Null).await.0, 200);
}

/// Takes the lines out of the cart, as an order will do it.
struct PlaceOrder;

impl Command for PlaceOrder {
    const NAME: &'static str = "test.place_order";
    const ACCESS: Access = Access::Public;
    type Output = Vec<(i64, i64)>;

    async fn run(&self, tx: &mut Tx) -> Result<Vec<(i64, i64)>, CommandError> {
        let own = lock_cart(tx, 1).await?;
        let lines = own.map(|own| own.lines).unwrap_or_default();
        tx.run(&EmptyCart {
            channel: ChannelCode::new("eu_web"),
        })
        .await?;
        Ok(lines
            .iter()
            .map(|line| (line.variant, line.quantity))
            .collect())
    }
}

#[sqlx::test]
async fn an_order_takes_the_lines(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["S", "M"]).await;
    let ids: Vec<i64> = ids.iter().map(|id| id.parse().unwrap()).collect();
    let anna = ecomminux_kernel::access::Caller::visitor("anna");
    let add = |variant, quantity| cart::api::AddLine {
        channel: ChannelCode::new("eu_web"),
        variant,
        quantity,
    };
    for (variant, quantity) in [(ids[1], 2), (ids[0], 1)] {
        shop.database
            .execute(&anna, &add(variant, quantity))
            .await
            .unwrap();
    }
    let taken = shop.database.execute(&anna, &PlaceOrder).await.unwrap();
    assert_eq!(taken, [(ids[1], 2), (ids[0], 1)]);
    assert_eq!(shop.database.execute(&anna, &PlaceOrder).await.unwrap(), []);
    let ben = ecomminux_kernel::access::Caller::visitor("ben");
    assert_eq!(shop.database.execute(&ben, &PlaceOrder).await.unwrap(), []);
}

async fn make_older(shop: &Shop, days: i32) {
    let sql = "UPDATE cart.cart SET changed_at = now() - make_interval(days => $1)";
    sqlx::query(sql).bind(days).execute(&shop.db).await.unwrap();
}

#[sqlx::test]
async fn old_carts_go_away(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["S"]).await;
    let s = ids[0].as_str();
    for guest in 0..25 {
        shop.put_in(&format!("{guest:064}"), s, 1).await;
    }
    make_older(&shop, 89).await;
    shop.put_in(ANNA, s, 1).await;
    assert_eq!(shop.number("SELECT count(*) FROM cart.cart").await, 26);
    make_older(&shop, 91).await;
    // Whoever comes back in time keeps the cart.
    let log = shop.log().await.len();
    assert_eq!(shop.put_in(ANNA, s, 1).await, changed(1, 2));
    shop.send(ANNA, "DELETE", "eu_web/lines", Value::Null).await;
    assert_eq!(shop.number("SELECT count(*) FROM cart.cart").await, 26);
    // A new cart takes ten old ones with it.
    for left in [17, 8, 4] {
        let guest = format!("{left:0>64}", left = left + 100);
        shop.put_in(&guest, s, 1).await;
        assert_eq!(shop.number("SELECT count(*) FROM cart.cart").await, left);
    }
    assert!(shop.short(ANNA).await.is_empty());
    let deleted = shop.log().await.split_off(log);
    assert_eq!(
        deleted
            .iter()
            .filter(|one| one.ends_with(" deleted"))
            .count(),
        25
    );
    assert_eq!(shop.number("SELECT count(*) FROM cart.line").await, 3);
}

#[sqlx::test]
async fn a_new_cart_does_not_wait_for_an_old_one(db: PgPool) {
    let shop = shop(&db).await;
    let (_, ids) = shop.product(&["S"]).await;
    shop.put_in(ANNA, &ids[0], 1).await;
    make_older(&shop, 91).await;
    // Anna comes back at this moment.
    let mut other = db.begin().await.unwrap();
    let hold = sqlx::query("SELECT FROM cart.cart FOR UPDATE");
    hold.execute(&mut *other).await.unwrap();
    let new = shop.put_in(BEN, &ids[0], 1);
    let new = tokio::time::timeout(Duration::from_secs(3), new).await;
    assert_eq!(new.unwrap(), changed(1, 1));
    other.rollback().await.unwrap();
    assert_eq!(shop.lines(ANNA).await.len(), 1);
}
