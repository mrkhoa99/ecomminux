//! FR-003 to FR-009: the discounts of a cart. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::DeleteCategory;
use pricing::api::{AddPriceList, SetListPrices};
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{euro, in_hours, mistakes, shop, short};

#[sqlx::test]
async fn the_answer_is_as_in_the_contract(db: PgPool) {
    let shop = shop(&db).await;
    let ((shirt, a), (mug, _)) = (shop.priced("A", "60").await, shop.priced("M", "5").await);
    let (_, b) = shop.product("B").await;
    shop.add("Shirts", json!({"percent": "10", "products": [shirt]}))
        .await;
    shop.add("Mugs", json!({"percent": "50", "products": [mug]}))
        .await;
    let expected = json!({
        "lines": [
            {"variant": a, "quantity": 2, "total": euro("120.00"), "discount": euro("12.00")},
            {"variant": b, "quantity": 1, "total": null, "discount": null}
        ],
        "total": euro("120.00"),
        "discount": euro("12.00"),
        "discounts": [{"promotion": "1", "name": "Shirts", "coupon": null, "amount": euro("12.00"),
            "lines": [{"variant": a, "amount": euro("12.00")}]}],
        "others": [{"promotion": "2", "name": "Mugs", "reason": "no_products"}],
        "codes": []
    });
    let cart = [(a.as_str(), 2), (b.as_str(), 1)];
    assert_eq!(shop.try_cart(&cart, "").await, expected);
    // Story 3.4.
    assert_eq!(shop.try_cart(&cart, "").await, expected);
    // Nothing has a price.
    let nothing = shop.try_cart(&[(&b, 1), ("999", 1)], "").await;
    assert_eq!(nothing["total"], euro("0.00"));
    assert_eq!(nothing["discount"], euro("0.00"));
    assert_eq!(
        short(&nothing),
        ["Shirts: no_products", "Mugs: no_products"]
    );
}

#[sqlx::test]
async fn money_off_and_its_limits(db: PgPool) {
    let shop = shop(&db).await;
    let (_, a) = shop.priced("A", "80").await;
    let (_, b) = shop.priced("B", "0.05").await;
    let (_, free) = shop.priced("C", "0").await;
    let ten = json!({"percent": "10", "most": euro("50")});
    shop.add("Ten", ten).await;
    assert_eq!(shop.cart(&[(&a, 1)]).await, ["Ten 8.00 = 8.00"]);
    assert_eq!(shop.cart(&[(&a, 6)]).await, ["Ten 48.00 = 48.00"]);
    assert_eq!(shop.cart(&[(&a, 10)]).await, ["Ten 50.00 = 50.00"]);
    // Half a cent goes up, once for the promotion, not for each line.
    assert_eq!(shop.cart(&[(&b, 1)]).await, ["Ten 0.01 = 0.01"]);
    assert_eq!(
        shop.cart(&[(&a, 1), (&b, 1)]).await,
        ["Ten 8.01 = 8.00 + 0.01"]
    );
    assert_eq!(
        shop.cart(&[(&free, 1), (&a, 1)]).await,
        ["Ten 8.00 = 0 + 8.00"]
    );
    assert_eq!(shop.cart(&[(&free, 3)]).await, ["Ten: nothing_left"]);
}

#[sqlx::test]
async fn an_amount_is_never_more_than_the_cart(db: PgPool) {
    let shop = shop(&db).await;
    let (_, a) = shop.priced("A", "15").await;
    let (_, b) = shop.priced("B", "30").await;
    shop.add("Twenty", json!({"amount": euro("20")})).await;
    assert_eq!(shop.cart(&[(&a, 1)]).await, ["Twenty 15.00 = 15.00"]);
    // 6.666… and 13.333…
    assert_eq!(
        shop.cart(&[(&a, 1), (&b, 1)]).await,
        ["Twenty 20.00 = 6.67 + 13.33"]
    );
}

#[sqlx::test]
async fn categories_count_with_everything_inside(db: PgPool) {
    let shop = shop(&db).await;
    let (inside, a) = shop.priced("A", "10").await;
    let (below, b) = shop.priced("B", "20").await;
    let (_, c) = shop.priced("C", "30").await;
    let (named, d) = shop.priced("D", "40").await;
    let clothes = shop.category("Clothes", None).await;
    let shirts = shop.category("Shirts", Some(&clothes)).await;
    let sport = shop.category("Sport", Some(&shirts)).await;
    let other = shop.category("Other", None).await;
    shop.place(&shirts, &[&inside]).await;
    shop.place(&sport, &[&below]).await;
    shop.place(&clothes, &[&named]).await;
    let more = json!({"percent": "10", "categories": [shirts]});
    let id = shop.add("Shirts", more).await;
    let cart = [(a.as_str(), 1), (&b, 1), (&c, 1), (&d, 1)];
    assert_eq!(
        shop.cart(&cart).await,
        ["Shirts 3.00 = 1.00 + 2.00 + 0 + 0"]
    );
    // A product of its own counts too.
    let edit = json!({"version": "1", "name": "Shirts", "starts_at": in_hours(-1), "percent": "10",
        "categories": [shirts, other], "products": [named]});
    assert_eq!(shop.put(&id, &edit).await.0, 200);
    assert_eq!(
        shop.cart(&cart).await,
        ["Shirts 7.00 = 1.00 + 2.00 + 0 + 4.00"]
    );

    // Without its only category, it is not for all products.
    let more = json!({"percent": "50", "categories": [other]});
    shop.add("Other", more).await;
    let delete = json!({"id": other});
    shop.run::<DeleteCategory>(delete).await.unwrap();
    assert_eq!(
        shop.cart(&[(&c, 1)]).await,
        ["Shirts: no_products", "Other: no_products"]
    );
}

#[sqlx::test]
async fn from_a_value_on(db: PgPool) {
    let shop = shop(&db).await;
    let (own, a) = shop.priced("A", "50").await;
    let (_, b) = shop.priced("B", "500").await;
    let more =
        json!({"percent": "10", "products": [own], "minimum": euro("100"), "combines": true});
    shop.add("Hundred", more).await;
    // Only its own products count.
    let cart = shop.cart(&[(&a, 1), (&b, 1)]).await;
    assert_eq!(cart, ["Hundred: below_minimum"]);
    let full = [(a.as_str(), 2), (b.as_str(), 1)];
    assert_eq!(shop.cart(&full).await, ["Hundred 10.00 = 10.00 + 0"]);
    // A discount before it does not matter for the value.
    shop.add(
        "One",
        json!({"buy": 1, "free": 1, "products": [own], "combines": true}),
    )
    .await;
    assert_eq!(
        shop.cart(&full).await,
        ["One 50.00 = 50.00 + 0", "Hundred 5.00 = 5.00 + 0"]
    );
}

#[sqlx::test]
async fn only_while_it_runs(db: PgPool) {
    let shop = shop(&db).await;
    let (_, a) = shop.priced("A", "100").await;
    let (start, end) = (in_hours(2), in_hours(4));
    let five = json!({"percent": "5", "starts_at": start, "ends_at": end});
    shop.add("Later", five).await;
    let over = json!({"percent": "5", "starts_at": in_hours(-2), "ends_at": in_hours(-1)});
    shop.add("Over", over).await;
    shop.add("Draft", json!({"percent": "5", "starts_at": null}))
        .await;
    let japan = json!({"market": "2", "name": "Japan", "percent": "5", "starts_at": in_hours(-1)});
    assert_eq!(shop.post(&japan).await.0, 200);
    let none: [&str; 0] = [];
    assert_eq!(shop.cart(&[(&a, 1)]).await, none);
    for (at, counts) in [
        (in_hours(1), false),
        (start, true),
        (in_hours(3), true),
        (end, false),
    ] {
        let answer = shop.try_cart(&[(&a, 1)], &format!("&at={at}")).await;
        let expected = if counts {
            &["Later 5.00 = 5.00"][..]
        } else {
            &[]
        };
        assert_eq!(short(&answer), expected, "{at}");
    }
}

#[sqlx::test]
async fn a_later_moment_has_its_own_prices(db: PgPool) {
    let shop = shop(&db).await;
    let (_, a) = shop.priced("A", "100").await;
    shop.add("Ten", json!({"percent": "10"})).await;
    let list = json!({"market": "1", "name": "Sale", "starts_at": in_hours(2)});
    let list = shop.run::<AddPriceList>(list).await.unwrap().id.to_string();
    let prices = json!({"id": list, "prices": [{"variant": a, "price": euro("60")}]});
    shop.run::<SetListPrices>(prices).await.unwrap();
    assert_eq!(shop.cart(&[(&a, 1)]).await, ["Ten 10.00 = 10.00"]);
    let later = format!("&at={}", in_hours(3));
    let later = shop.try_cart(&[(&a, 1)], &later).await;
    assert_eq!(later["total"], euro("60.00"));
    assert_eq!(short(&later), ["Ten 6.00 = 6.00"]);
}

#[sqlx::test]
async fn buy_two_get_one(db: PgPool) {
    let shop = shop(&db).await;
    let (first, a) = shop.priced("A", "20").await;
    let (second, b) = shop.priced("B", "15").await;
    let (third, c) = shop.priced("C", "10").await;
    let (_, other) = shop.priced("O", "1").await;
    let (_, zero) = shop.priced("Z", "0").await;
    let more = json!({"buy": 2, "free": 1, "products": [first, second, third]});
    shop.add("Three", more).await;
    for (pieces, expected) in [
        (2, "Three: too_few_pieces"),
        (3, "Three 20.00 = 20.00"),
        (5, "Three 20.00 = 20.00"),
        (6, "Three 40.00 = 40.00"),
        (7, "Three 40.00 = 40.00"),
    ] {
        assert_eq!(shop.cart(&[(&a, pieces)]).await, [expected], "{pieces}");
    }
    let three = shop.cart(&[(&a, 1), (&b, 1), (&c, 1)]).await;
    assert_eq!(three, ["Three 10.00 = 0 + 0 + 10.00"]);
    // Two are free: the one of the last line, and one of the line before.
    let six = shop.cart(&[(&a, 3), (&b, 2), (&c, 1)]).await;
    assert_eq!(six, ["Three 25.00 = 0 + 15.00 + 10.00"]);
    let others = shop.cart(&[(&a, 1), (&b, 1), (&other, 5)]).await;
    assert_eq!(others, ["Three: too_few_pieces"]);
    // A present is not the free piece.
    shop.add("All", json!({"buy": 2, "free": 1})).await;
    let present = shop.cart(&[(&a, 3), (&zero, 1)]).await;
    assert_eq!(
        present,
        ["Three 20.00 = 20.00 + 0", "All: another_is_better"]
    );
}

#[sqlx::test]
async fn free_pieces_with_parts_of_a_cent(db: PgPool) {
    let shop = shop(&db).await;
    let (_, a) = shop.priced("A", "0.0125").await;
    // 300 pieces cost 3.75, and 200 cost 2.50.
    let id = shop.add("Three", json!({"buy": 2, "free": 1})).await;
    assert_eq!(shop.cart(&[(&a, 300)]).await, ["Three 1.25 = 1.25"]);
    // 3 pieces cost 0.04, and 2 cost 0.03.
    assert_eq!(shop.cart(&[(&a, 3)]).await, ["Three 0.01 = 0.01"]);
    let edit = json!({"version": "1", "name": "Three", "starts_at": in_hours(-1), "buy": 2, "free": 1,
        "most": euro("1")});
    assert_eq!(shop.put(&id, &edit).await.0, 200);
    assert_eq!(shop.cart(&[(&a, 300)]).await, ["Three 1.00 = 1.00"]);
}

#[sqlx::test]
async fn together_or_alone(db: PgPool) {
    let shop = shop(&db).await;
    let (mug, a) = shop.priced("A", "100").await;
    let (_, b) = shop.priced("B", "100").await;
    let cart = [(a.as_str(), 1), (b.as_str(), 1)];
    shop.add(
        "Five",
        json!({"amount": euro("5"), "products": [mug], "combines": true}),
    )
    .await;
    shop.add("Ten", json!({"percent": "10", "combines": true}))
        .await;
    // The percentage comes first, although it is newer.
    let both = ["Ten 20.00 = 10.00 + 10.00", "Five 5.00 = 5.00 + 0"];
    assert_eq!(shop.cart(&cart).await, both);
    // As large as both together, and not larger.
    let alone = shop.add("Alone", json!({"amount": euro("25")})).await;
    let mut expected = both.to_vec();
    expected.push("Alone: another_is_better");
    assert_eq!(shop.cart(&cart).await, expected);
    let edit = |version: &str| json!({"version": version, "name": "Alone", "starts_at": in_hours(-1), "amount": euro("25.01")});
    assert_eq!(shop.put(&alone, &edit("1")).await.0, 200);
    // A second one of its kind, which is not older.
    shop.add("Twin", json!({"amount": euro("25.01")})).await;
    shop.add(
        "Rich",
        json!({"percent": "50", "minimum": euro("500"), "combines": true}),
    )
    .await;
    assert_eq!(
        shop.cart(&cart).await,
        [
            "Alone 25.01 = 12.51 + 12.50",
            "Five: another_is_better",
            "Ten: another_is_better",
            "Twin: another_is_better",
            "Rich: below_minimum",
        ]
    );
}

#[sqlx::test]
async fn a_free_piece_counts_once(db: PgPool) {
    let shop = shop(&db).await;
    let (_, a) = shop.priced("A", "10").await;
    let more = json!({"buy": 2, "free": 1, "combines": true});
    shop.add("First", more.clone()).await;
    shop.add("Second", more).await;
    // The first leaves 2, 2 and 6 pieces that cost something.
    let few = shop.cart(&[(&a, 3)]).await;
    assert_eq!(few, ["First 10.00 = 10.00", "Second: too_few_pieces"]);
    let many = shop.cart(&[(&a, 9)]).await;
    assert_eq!(many, ["First 30.00 = 30.00", "Second 20.00 = 20.00"]);
    // Nothing is left for an amount after 100%.
    shop.add("All", json!({"percent": "100", "combines": true}))
        .await;
    shop.add("Late", json!({"amount": euro("5"), "combines": true}))
        .await;
    assert_eq!(
        shop.cart(&[(&a, 3)]).await,
        [
            "First 10.00 = 10.00",
            "All 20.00 = 20.00",
            "Second: too_few_pieces",
            "Late: nothing_left",
        ]
    );
}

#[sqlx::test]
async fn a_wrong_cart_is_explained(db: PgPool) {
    let shop = shop(&db).await;
    let (_, a) = shop.priced("A", "1000000000000").await;
    let many = |count: u32| {
        let lines: Vec<_> = (1..=count).map(|id| format!("{id}:1")).collect();
        lines.join(",")
    };
    for (lines, code) in [
        (String::new(), "required"),
        ("1".to_owned(), "invalid"),
        ("1:0".to_owned(), "invalid"),
        ("0:1".to_owned(), "invalid"),
        ("1:x".to_owned(), "invalid"),
        ("1:1,".to_owned(), "invalid"),
        ("1:1,1:2".to_owned(), "repeated"),
        (many(101), "too_many"),
        (format!("{a}:4000000000"), "too_large"),
    ] {
        let (status, answer) = shop
            .get(&format!("/markets/1/discounts?lines={lines}"))
            .await;
        assert_eq!(status, 422, "{lines}: {answer}");
        assert_eq!(mistakes(&answer), [format!("lines {code}")], "{lines}");
    }
    let (_, answer) = shop.get("/markets/1/discounts").await;
    assert_eq!(mistakes(&answer), ["lines required"]);
    let past = format!("/markets/1/discounts?lines=1:1&at={}", in_hours(-1));
    assert_eq!(mistakes(&shop.get(&past).await.1), ["at past"]);
    assert_eq!(shop.get("/markets/9/discounts?lines=1:1").await.0, 404);
    let full = format!("/markets/1/discounts?lines={}", many(100));
    assert_eq!(shop.get(&full).await.0, 200);
    // Each line fits, but not all together.
    let (_, b) = shop.priced("B", "1000000000000").await;
    let lines = format!("{a}:60000,{b}:60000");
    let (_, answer) = shop
        .get(&format!("/markets/1/discounts?lines={lines}"))
        .await;
    assert_eq!(mistakes(&answer), ["lines too_large"]);
}
