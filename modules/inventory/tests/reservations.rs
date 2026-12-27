//! The spec `038-stock-reservation`: orders reserve, release and ship. Written from the spec, before the code. Needs PostgreSQL, see
//! `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::CreateProduct;
use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx};
use inventory::api::{ReserveStock, StockLine, available_stock, reserved_stock};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, TEST, lines, mistakes, problems, selling_shop};

fn id(text: &str) -> i64 {
    text.parse().unwrap()
}

/// What is available in a market. `None` needs no stock.
async fn available(shop: &Shop, market: i64, variants: &[&str]) -> Vec<Option<i64>> {
    let ids: Vec<_> = variants.iter().map(|one| id(one)).collect();
    let found = available_stock(&shop.database, market, &ids).await.unwrap();
    assert!(found.iter().map(|one| one.variant).eq(ids));
    found.into_iter().map(|one| one.pieces).collect()
}

#[sqlx::test]
async fn an_order_reserves_everything_or_nothing(db: PgPool) {
    let shop = selling_shop(&db).await;
    let (product, ids) = shop.product(&["S", "M", "L"]).await;
    let (s, m, l) = (ids[0].as_str(), ids[1].as_str(), ids[2].as_str());
    shop.count("1", &[(s, 5, 0), (m, 2, 0)]).await;
    assert_eq!(
        available(&shop, 1, &[s, m, l]).await,
        [Some(5), Some(2), Some(0)]
    );
    let log = shop.log().await.len();

    shop.reserve(70, 1, &[(m, 2), (s, 3)]).await.unwrap();
    assert_eq!(
        available(&shop, 1, &[s, m, l]).await,
        [Some(2), Some(0), Some(0)]
    );
    assert_eq!(
        shop.reservations().await,
        [format!("70: {s} 1 3"), format!("70: {m} 1 2")]
    );
    // The shelf has not changed.
    assert_eq!(shop.levels(&product).await, ["S 1 5", "M 1 2"]);
    let expected = [s, m].map(|one| format!("inventory.variant {one} reserved"));
    assert_eq!(shop.log().await[log..], expected);
    let mine = reserved_stock(shop.database.read(), 70)
        .await
        .unwrap()
        .into_iter();
    let mine: Vec<_> = mine
        .map(|one| (one.variant, one.location, one.quantity))
        .collect();
    assert_eq!(mine, [(id(s), 1, 3), (id(m), 1, 2)]);

    // One is missing, so the other one is not reserved.
    let refused = shop.reserve(71, 1, &[(s, 1), (m, 1), (l, 1)]).await;
    let Err(CommandError::Invalid(found)) = &refused else {
        panic!("{refused:?}")
    };
    let messages: Vec<_> = found.iter().map(|one| one.message.as_str()).collect();
    assert_eq!(messages, ["Only 0 are available", "Only 0 are available"]);
    let expected = [
        "lines[1].quantity not_enough",
        "lines[2].quantity not_enough",
    ];
    assert_eq!(problems(refused), expected);
    let refused = shop.reserve(71, 1, &[(s, 3)]).await;
    assert!(
        format!("{refused:?}").contains("Only 2 are available"),
        "{refused:?}"
    );
    assert_eq!(shop.reservations().await.len(), 2);

    // Again, in another order of the lines.
    shop.reserve(70, 1, &[(s, 3), (m, 2)]).await.unwrap();
    assert_eq!(available(&shop, 1, &[s]).await, [Some(2)]);
    assert_eq!(shop.log().await.len(), log + 2);
    for other in [
        vec![(s, 3)],
        vec![(s, 3), (m, 1)],
        vec![(s, 3), (m, 2), (l, 1)],
    ] {
        let refused = shop.reserve(70, 1, &other).await;
        assert!(
            matches!(refused, Err(CommandError::Conflict(_))),
            "{refused:?}"
        );
    }
    // All that is left.
    shop.reserve(72, 1, &[(s, 2)]).await.unwrap();
    assert_eq!(available(&shop, 1, &[s]).await, [Some(0)]);
    shop.check_reservations().await;
}

#[sqlx::test]
async fn wrong_lines(db: PgPool) {
    let shop = selling_shop(&db).await;
    let (_, ids) = shop.product(&["S"]).await;
    let s = ids[0].as_str();
    shop.count("1", &[(s, 1_000_000_000, 0)]).await;
    for (wanted, expected) in [
        (vec![], vec!["lines required"]),
        (vec![(s, 0)], vec!["lines[0].quantity invalid"]),
        (vec![(s, -1)], vec!["lines[0].quantity invalid"]),
        (vec![(s, 1_000_000_001)], vec!["lines[0].quantity invalid"]),
        (vec![(s, 1), (s, 1)], vec!["lines[1].variant repeated"]),
        (vec![(s, 1), ("999", 1)], vec!["lines[1].variant unknown"]),
        (vec![(s, 1); 1001], vec!["lines too_many"]),
    ] {
        assert_eq!(problems(shop.reserve(1, 1, &wanted).await), expected);
        // A parcel with an unknown variant has nothing reserved.
        if !expected[0].ends_with("unknown") {
            assert_eq!(problems(shop.ship(1, 1, &wanted).await), expected);
        }
    }
    // 1,000 lines are not too many. None of these exists.
    let ids: Vec<_> = (5000..6000).map(|id| id.to_string()).collect();
    let most: Vec<_> = ids.iter().map(|id| (id.as_str(), 1)).collect();
    let found = problems(shop.reserve(1, 1, &most).await);
    assert_eq!(
        (found.len(), found[0].as_str()),
        (20, "lines[0].variant unknown")
    );
    assert_eq!(shop.reservations().await.len(), 0);
    shop.reserve(1, 1, &[(s, 1_000_000_000)]).await.unwrap();
}

/// Saves an order, and may fail afterwards.
#[derive(Serialize, Deserialize)]
struct PlaceOrder {
    lines: Vec<StockLine>,
    fails: bool,
}

impl Command for PlaceOrder {
    const NAME: &'static str = "test.place_order";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let (order, market, lines) = (5, 1, self.lines.clone());
        tx.run(&ReserveStock {
            order,
            market,
            lines,
        })
        .await?;
        if self.fails {
            return Err(CommandError::Conflict("the price has changed"));
        }
        Ok(())
    }
}

#[sqlx::test]
async fn an_order_that_fails_reserves_nothing(db: PgPool) {
    let shop = selling_shop(&db).await;
    let (_, ids) = shop.product(&["S"]).await;
    shop.count("1", &[(&ids[0], 3, 0)]).await;
    let mut order = PlaceOrder {
        lines: lines(&[(&ids[0], 2)]),
        fails: true,
    };
    assert!(shop.database.execute(&TEST, &order).await.is_err());
    assert_eq!(available(&shop, 1, &[&ids[0]]).await, [Some(3)]);
    assert_eq!(shop.reservations().await.len(), 0);
    order.fails = false;
    shop.database.execute(&TEST, &order).await.unwrap();
    assert_eq!(available(&shop, 1, &[&ids[0]]).await, [Some(1)]);
}

#[sqlx::test]
async fn gift_cards_need_no_stock(db: PgPool) {
    let shop = selling_shop(&db).await;
    let (_, ids) = shop.product(&["S"]).await;
    shop.count("1", &[(&ids[0], 3, 0)]).await;
    let card = json!({"name": "Gift card", "variants": [{"sku": "GIFT", "delivery": "gift_card"}]});
    shop.run::<CreateProduct>(card).await.unwrap();
    let card = shop
        .texts("SELECT id::text FROM catalog.variant WHERE sku = 'GIFT'")
        .await;
    let (s, card) = (ids[0].as_str(), card[0].as_str());
    assert_eq!(available(&shop, 1, &[s, card]).await, [Some(3), None]);
    shop.reserve(1, 1, &[(card, 500), (s, 1)]).await.unwrap();
    shop.reserve(1, 1, &[(card, 500), (s, 1)]).await.unwrap();
    shop.reserve(2, 1, &[(card, 1)]).await.unwrap();
    assert_eq!(shop.reservations().await, [format!("1: {s} 1 1")]);
    // The problem has the line of the order.
    let refused = shop.reserve(3, 1, &[(card, 1), (s, 3)]).await;
    assert_eq!(problems(refused), ["lines[1].quantity not_enough"]);

    // The module that offers this kind is gone. Nobody knows whether it needs stock, so it does.
    let old = "UPDATE catalog.variant SET delivery = 'gone' WHERE sku = 'GIFT'";
    sqlx::raw_sql(old).execute(&db).await.unwrap();
    assert_eq!(available(&shop, 1, &[card]).await, [Some(0)]);
    assert_eq!(
        problems(shop.reserve(3, 1, &[(card, 1)]).await),
        ["lines[0].quantity not_enough"]
    );
}

#[sqlx::test]
async fn an_order_is_released_once(db: PgPool) {
    let shop = selling_shop(&db).await;
    let (_, ids) = shop.product(&["S", "M"]).await;
    let (s, m) = (ids[0].as_str(), ids[1].as_str());
    shop.count("1", &[(s, 5, 0), (m, 5, 0)]).await;
    shop.reserve(1, 1, &[(s, 2), (m, 1)]).await.unwrap();
    shop.reserve(2, 1, &[(s, 1)]).await.unwrap();
    let log = shop.log().await.len();
    for _ in 0..2 {
        shop.release(1).await.unwrap();
        assert_eq!(available(&shop, 1, &[s, m]).await, [Some(4), Some(5)]);
        assert_eq!(shop.reservations().await, [format!("2: {s} 1 1")]);
    }
    let expected = [s, m].map(|one| format!("inventory.variant {one} released"));
    assert_eq!(shop.log().await[log..], expected);
    // An order without a reservation.
    shop.release(99).await.unwrap();
    // The shelf was never touched.
    assert_eq!(shop.history(s).await.len(), 1);
    shop.check_reservations().await;
}

#[sqlx::test]
async fn parcels_leave_the_shelf(db: PgPool) {
    let shop = selling_shop(&db).await;
    let (product, ids) = shop.product(&["S", "M"]).await;
    let (s, m) = (ids[0].as_str(), ids[1].as_str());
    shop.count("1", &[(s, 5, 0), (m, 5, 0)]).await;
    shop.count("2", &[(s, 5, 0)]).await;
    shop.reserve(1, 1, &[(s, 3), (m, 1)]).await.unwrap();
    shop.reserve(2, 1, &[(s, 1)]).await.unwrap();
    for (location, parcel, expected) in [
        (1, vec![(m, 1), (s, 4)], "lines[1].quantity not_reserved"),
        (2, vec![(s, 1)], "lines[0].quantity not_reserved"),
        (1, vec![("999", 1)], "lines[0].quantity not_reserved"),
    ] {
        assert_eq!(problems(shop.ship(1, location, &parcel).await), [expected]);
    }
    assert_eq!(
        problems(shop.ship(9, 1, &[(s, 1)]).await),
        ["lines[0].quantity not_reserved"]
    );
    assert_eq!(shop.levels(&product).await, ["S 1 5", "S 2 5", "M 1 5"]);

    shop.ship(1, 1, &[(m, 1), (s, 2)]).await.unwrap();
    assert_eq!(shop.levels(&product).await, ["S 1 3", "S 2 5", "M 1 4"]);
    assert_eq!(
        shop.reservations().await,
        [format!("1: {s} 1 1"), format!("2: {s} 1 1")]
    );
    // Only what nobody has reserved: 1 in Paris, and 5 in Lyon.
    assert_eq!(available(&shop, 1, &[s, m]).await, [Some(6), Some(4)]);
    assert_eq!(shop.history(s).await[0], "1 -2 = 3 shipped");
    let (_, page) = shop.get(&format!("/variants/{s}/changes")).await;
    assert_eq!(
        (&page["items"][0]["order"], &page["items"][1]["order"]),
        (&json!("1"), &Value::Null)
    );

    // The rest is cancelled.
    shop.release(1).await.unwrap();
    assert_eq!(available(&shop, 1, &[s]).await, [Some(7)]);
    assert_eq!(shop.levels(&product).await, ["S 1 3", "S 2 5", "M 1 4"]);
    shop.check_reservations().await;
    shop.check_history().await;
}

#[sqlx::test]
async fn the_shelf_has_less_than_is_reserved(db: PgPool) {
    let shop = selling_shop(&db).await;
    let (product, ids) = shop.product(&["S"]).await;
    let s = ids[0].as_str();
    shop.count("1", &[(s, 5, 0)]).await;
    shop.count("2", &[(s, 2, 0)]).await;
    shop.reserve(7, 1, &[(s, 3)]).await.unwrap();
    shop.reserve(8, 1, &[(s, 1)]).await.unwrap();
    // The version is still that of the count, because an order does not change the shelf.
    assert_eq!(shop.count("1", &[(s, 2, 1)]).await.0, 200);
    // Paris misses 2, which are not taken from Lyon.
    assert_eq!(available(&shop, 1, &[s]).await, [Some(2)]);
    assert_eq!(
        problems(shop.reserve(9, 1, &[(s, 3)]).await),
        ["lines[0].quantity not_enough"]
    );
    shop.reserve(9, 1, &[(s, 2)]).await.unwrap();
    assert!(shop.reservations().await.contains(&format!("9: {s} 2 2")));

    let (_, answer) = shop.get(&format!("/products/{product}/levels")).await;
    let paris = json!({"location": "1", "quantity": 2, "reserved": 4, "version": "2"});
    assert_eq!(answer["variants"][0]["levels"][0], paris);
    let (_, answer) = shop.get("/locations/1/levels").await;
    assert_eq!(answer["items"][0]["reserved"], 4);
    let address = format!("/locations/1/variants/{s}/reservations");
    let (_, page) = shop.get(&format!("{address}?limit=1")).await;
    assert_eq!(page["items"], json!([{"order": "7", "quantity": 3}]));
    let next = page["next"].as_str().unwrap();
    let (_, page) = shop.get(&format!("{address}?after={next}")).await;
    assert_eq!(page["items"], json!([{"order": "8", "quantity": 1}]));
    assert_eq!(
        shop.get(&format!("/locations/9/variants/{s}/reservations"))
            .await
            .0,
        404
    );
    assert_eq!(
        shop.get("/locations/1/variants/999/reservations").await.0,
        404
    );

    // The goods are there, so somebody has to correct the level first.
    assert_eq!(
        problems(shop.ship(7, 1, &[(s, 3)]).await),
        ["lines[0].quantity not_enough"]
    );
    assert_eq!(shop.correct("1", "other", &[(s, 1)]).await.0, 200);
    shop.ship(7, 1, &[(s, 3)]).await.unwrap();
    // A file and corrections may also go below.
    assert_eq!(shop.correct("1", "received", &[(s, 1)]).await.0, 200);
    assert_eq!(shop.correct("1", "lost", &[(s, -1)]).await.0, 200);
    let (answers, _) = shop
        .load(&[json!({"sku": "S", "levels": {"lyon": 1}})])
        .await;
    assert_eq!(answers[0]["result"], "changed");
    assert_eq!(available(&shop, 1, &[s]).await, [Some(0)]);
    shop.check_reservations().await;
    shop.check_history().await;
}

#[sqlx::test]
async fn one_parcel_if_possible(db: PgPool) {
    let shop = selling_shop(&db).await;
    let (_, ids) = shop.product(&["S", "M"]).await;
    let (s, m) = (ids[0].as_str(), ids[1].as_str());
    shop.count("1", &[(s, 5, 0), (m, 1, 0)]).await;
    shop.count("2", &[(s, 5, 0), (m, 3, 0)]).await;
    shop.count("3", &[(s, 50, 0)]).await;
    assert_eq!(available(&shop, 1, &[s, m]).await, [Some(10), Some(4)]);
    assert_eq!(available(&shop, 2, &[s, m]).await, [Some(50), Some(0)]);
    for (wanted, expected) in [
        // Both have it, and Paris is first.
        (
            vec![(s, 1), (m, 1)],
            vec![format!("1: {s} 1 1"), format!("1: {m} 1 1")],
        ),
        // Only Lyon has all of it.
        (
            vec![(s, 1), (m, 2)],
            vec![format!("1: {s} 2 1"), format!("1: {m} 2 2")],
        ),
        // Nobody has all of it. S does not have to be split.
        (
            vec![(s, 5), (m, 4)],
            vec![
                format!("1: {s} 1 5"),
                format!("1: {m} 1 1"),
                format!("1: {m} 2 3"),
            ],
        ),
        (
            vec![(s, 6)],
            vec![format!("1: {s} 1 5"), format!("1: {s} 2 1")],
        ),
    ] {
        shop.reserve(1, 1, &wanted).await.unwrap();
        assert_eq!(shop.reservations().await, expected);
        // Again, also if it is split.
        shop.reserve(1, 1, &wanted).await.unwrap();
        shop.release(1).await.unwrap();
    }
    // The other way round.
    let turned = json!({"version": "1", "locations": ["2", "1"]});
    assert_eq!(
        shop.send("PUT", "/markets/1/locations", &turned).await.0,
        200
    );
    shop.reserve(1, 1, &[(s, 1)]).await.unwrap();
    assert_eq!(shop.reservations().await, [format!("1: {s} 2 1")]);
    // The reservation stays, although Europe does not sell from Lyon any more.
    let paris = json!({"version": "2", "locations": ["1"]});
    assert_eq!(
        shop.send("PUT", "/markets/1/locations", &paris).await.0,
        200
    );
    assert_eq!(available(&shop, 1, &[s]).await, [Some(5)]);
    shop.ship(1, 2, &[(s, 1)]).await.unwrap();
    shop.check_reservations().await;
}

#[sqlx::test]
async fn locations_of_a_market(db: PgPool) {
    let shop = selling_shop(&db).await;
    let (_, ids) = shop.product(&["S"]).await;
    shop.count("1", &[(&ids[0], 5, 0)]).await;
    let address = "/markets/1/locations";
    let saved = json!({"version": "1", "locations": ["1", "2"]});
    assert_eq!(shop.get(address).await, (200, saved));
    let many = vec!["1"; 101];
    for (locations, expected) in [
        (json!(["1", "1"]), vec!["locations[1] repeated"]),
        (json!(["9", "1"]), vec!["locations[0] unknown"]),
        (json!(many), vec!["locations too_many"]),
    ] {
        let body = json!({"version": "1", "locations": locations});
        let (status, answer) = shop.send("PUT", address, &body).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, expected.iter().map(ToString::to_string).collect())
        );
    }
    // 100 are not too many. None of these exists.
    let most: Vec<_> = (500..600).map(|id| id.to_string()).collect();
    let body = json!({"version": "1", "locations": most});
    let (_, answer) = shop.send("PUT", address, &body).await;
    assert_eq!(mistakes(&answer)[0], "locations[0] unknown");
    let log = shop.log().await.len();
    let same = json!({"version": "1", "locations": ["1", "2"]});
    assert_eq!(
        shop.send("PUT", address, &same).await,
        (200, json!({"version": "1"}))
    );
    assert_eq!(shop.log().await.len(), log);
    let none = json!({"version": "1", "locations": []});
    assert_eq!(
        shop.send("PUT", address, &none).await,
        (200, json!({"version": "2"}))
    );
    assert_eq!(shop.log().await[log..], ["inventory.market 1 edited"]);
    assert_eq!(shop.send("PUT", address, &none).await.0, 409);
    let unread = json!({"locations": ["1"]});
    assert_eq!(shop.send("PUT", address, &unread).await.0, 409);
    assert_eq!(available(&shop, 1, &[&ids[0]]).await, [Some(0)]);
    assert_eq!(
        problems(shop.reserve(1, 1, &[(&ids[0], 1)]).await),
        ["lines[0].quantity not_enough"]
    );

    // The same location may be in several markets.
    let both = json!({"version": "1", "locations": ["3", "1"]});
    assert_eq!(shop.send("PUT", "/markets/2/locations", &both).await.0, 200);
    assert_eq!(available(&shop, 2, &[&ids[0]]).await, [Some(5)]);
    assert_eq!(shop.get("/markets/9/locations").await.0, 404);
    assert_eq!(
        shop.send("PUT", "/markets/9/locations", &unread).await.0,
        404
    );

    sqlx::raw_sql("DELETE FROM inventory.market")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(
        shop.get(address).await,
        (200, json!({"version": null, "locations": []}))
    );
    let early = json!({"version": "1", "locations": ["1"]});
    assert_eq!(shop.send("PUT", address, &early).await.0, 409);

    for (permission, reads, writes) in [
        ("inventory.view", 200, 403),
        ("inventory.edit", 403, 403),
        ("inventory.manage_locations", 403, 200),
    ] {
        let key = shop.app(&[permission]).await;
        let kind = "application/json";
        let read = shop
            .request(&key, "GET", address, kind, None, String::new())
            .await;
        assert_eq!(read.0, reads, "{permission}");
        let list = format!("/locations/1/variants/{}/reservations", ids[0]);
        let read = shop
            .request(&key, "GET", &list, kind, None, String::new())
            .await;
        assert_eq!(read.0, reads, "{permission}");
        let write = shop
            .request(&key, "PUT", address, kind, None, unread.to_string())
            .await;
        assert_eq!(write.0, writes, "{permission}");
    }
}
