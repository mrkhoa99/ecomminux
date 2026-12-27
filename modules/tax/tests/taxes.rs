//! The tax of an order, from the spec `042-tax-calculation`. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::money::Amount;
use pricing::api::{AddPriceList, SetListPrices};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Sold, euro, mistakes, shop};
use tax::api::{Address, Order, TaxLine, taxes};

#[sqlx::test]
async fn prices_with_tax(db: PgPool) {
    let shop = shop(&db).await;
    shop.country("FR", &[("standard", "20")]).await;
    shop.market(true, Some("standard")).await;
    let mug = shop.sold("MUG", "12").await;
    let expected = [
        "lines 20%: 10.00 + 2.00 = 12.00",
        "rates 20%: 10.00 + 2.00 = 12.00",
        "10.00 + 2.00 = 12.00",
    ];
    assert_eq!(shop.taxes(&[(&mug, 1)], "FR").await, expected);
    let answer = shop.try_it(&[(&mug, 1)], "FR").await;
    let (net, tax, gross) = (euro("10.00"), euro("2.00"), euro("12.00"));
    let whole = json!({"prices_include_tax": true, "shipping": null,
        "lines": [{"variant": mug.variant, "percent": "20", "net": net, "tax": tax, "gross": gross}],
        "rates": [{"percent": "20", "net": net, "tax": tax, "gross": gross}],
        "net": net, "tax": tax, "gross": gross});
    assert_eq!(answer, whole);
    // 0.10 x 20 / 120 is 0.01666, and 0.03 x 20 / 120 is exactly half a cent.
    let (dime, three) = (
        shop.sold("DIME", "0.10").await,
        shop.sold("THREE", "0.03").await,
    );
    assert_eq!(
        shop.taxes(&[(&dime, 1)], "FR").await[0],
        "lines 20%: 0.08 + 0.02 = 0.10"
    );
    assert_eq!(
        shop.taxes(&[(&three, 1)], "FR").await[0],
        "lines 20%: 0.02 + 0.01 = 0.03"
    );
}

#[sqlx::test]
async fn prices_without_tax(db: PgPool) {
    let shop = shop(&db).await;
    shop.country("FR", &[("standard", "20"), ("odd", "2.5")])
        .await;
    shop.market(false, None).await;
    let mug = shop.sold("MUG", "12").await;
    let expected = [
        "lines 20%: 12.00 + 2.40 = 14.40",
        "rates 20%: 12.00 + 2.40 = 14.40",
        "12.00 + 2.40 = 14.40",
    ];
    assert_eq!(shop.taxes(&[(&mug, 1)], "FR").await, expected);
    // Ten pens have tax together, although one alone has less than half a cent.
    let mut pens = Vec::new();
    for n in 0..10 {
        pens.push(shop.sold(&format!("PEN{n}"), "0.02").await);
    }
    let lines: Vec<(&Sold, u32)> = pens.iter().map(|pen| (pen, 1)).collect();
    let answer = shop.taxes(&lines, "FR").await;
    assert_eq!(answer[10], "rates 20%: 0.20 + 0.04 = 0.24");
    let with_tax = answer[..10]
        .iter()
        .filter(|line| line.contains("+ 0.01"))
        .count();
    assert_eq!(with_tax, 4, "{answer:?}");
    assert_eq!(shop.taxes(&lines[..1], "FR").await[2], "0.02 + 0.00 = 0.02");
    // Exactly half a cent goes up: 0.20 x 2.5%.
    shop.class("odd", &[&pens[0].product]).await;
    assert_eq!(
        shop.taxes(&[(&pens[0], 10)], "FR").await[0],
        "lines 2.5%: 0.20 + 0.01 = 0.21"
    );
}

#[sqlx::test]
async fn a_class_has_its_rate_in_each_country(db: PgPool) {
    let shop = shop(&db).await;
    shop.country("FR", &[("standard", "20"), ("books", "5.5")])
        .await;
    shop.country("BE", &[("standard", "21"), ("food", "6")])
        .await;
    shop.country("JP", &[("standard", "0")]).await;
    shop.market(false, Some("standard")).await;
    let (mug, book) = (
        shop.sold("MUG", "100").await,
        shop.sold("BOOK", "100").await,
    );
    shop.class("books", &[&book.product]).await;
    let lines = [(&book, 1), (&mug, 1)];
    let france = shop.taxes(&lines, "FR").await;
    let expected = [
        "lines 5.5%: 100.00 + 5.50 = 105.50",
        "lines 20%: 100.00 + 20.00 = 120.00",
        "rates 20%: 100.00 + 20.00 = 120.00",
        "rates 5.5%: 100.00 + 5.50 = 105.50",
        "200.00 + 25.50 = 225.50",
    ];
    assert_eq!(france, expected);
    // Belgium has nothing special for books, so both have the same rate.
    let expected = [
        "lines 21%: 100.00 + 21.00 = 121.00",
        "lines 21%: 100.00 + 21.00 = 121.00",
        "rates 21%: 200.00 + 42.00 = 242.00",
        "200.00 + 42.00 = 242.00",
    ];
    assert_eq!(shop.taxes(&lines, "BE").await, expected);
    let expected = [
        "lines 0%: 100.00 + 0.00 = 100.00",
        "rates 0%: 100.00 + 0.00 = 100.00",
        "100.00 + 0.00 = 100.00",
    ];
    assert_eq!(shop.taxes(&[(&mug, 1)], "JP").await, expected);
}

#[sqlx::test]
async fn a_new_rate_counts_from_its_start_on(db: PgPool) {
    let shop = shop(&db).await;
    let rates = json!([{"class": "standard", "percent": "19"},
        {"class": "standard", "percent": "16", "starts_at": "2090-07-01T00:00:00Z"},
        {"class": "standard", "percent": "18", "starts_at": "2091-01-01T00:00:00Z"},
        {"class": "standard", "percent": "17", "starts_at": "2000-01-01T00:00:00Z"},
        {"class": "books", "percent": "5", "starts_at": "2090-07-01T00:00:00Z"}]);
    assert_eq!(
        shop.put("/countries/FR", &json!({"rates": rates})).await.0,
        200
    );
    shop.market(false, None).await;
    let (mug, book) = (
        shop.sold("MUG", "100").await,
        shop.sold("BOOK", "100").await,
    );
    shop.class("books", &[&book.product]).await;
    for (at, standard, books) in [
        ("", "17", "17"),
        ("&at=2090-06-30T23:59:59Z", "17", "17"),
        ("&at=2090-07-01T00:00:00Z", "16", "5"),
        ("&at=2090-12-31T23:59:59Z", "16", "5"),
        ("&at=2091-01-01T00:00:00Z", "18", "5"),
    ] {
        let answer = shop
            .try_it(&[(&mug, 1), (&book, 1)], &format!("FR{at}"))
            .await;
        let percent = |line: usize| answer["lines"][line]["percent"].as_str().unwrap();
        assert_eq!((percent(0), percent(1)), (standard, books), "{at}");
    }
}

#[sqlx::test]
async fn shipping_has_a_class_or_goes_with_the_goods(db: PgPool) {
    let shop = shop(&db).await;
    shop.country(
        "FR",
        &[("standard", "19"), ("books", "7"), ("parcels", "10")],
    )
    .await;
    shop.market(false, Some("standard")).await;
    let (mug, book) = (shop.sold("MUG", "20").await, shop.sold("BOOK", "10").await);
    let gift = shop.sold("GIFT", "0").await;
    shop.class("books", &[&book.product]).await;
    let set = async |version: &str, class: Value| {
        let body =
            json!({"version": version, "prices_include_tax": false, "shipping_class": class});
        assert_eq!(shop.put("/markets/1", &body).await.0, 200);
    };
    let shipping = async |lines: &[(&Sold, u32)]| {
        let answer = shop.taxes(lines, "FR&shipping=6").await;
        let from = answer
            .iter()
            .position(|one| one.starts_with("shipping"))
            .unwrap();
        answer[from..].to_vec()
    };
    let expected = [
        "shipping: 6.00 + 1.14 = 7.14",
        "rates 19%: 6.00 + 1.14 = 7.14",
        "rates 7%: 10.00 + 0.70 = 10.70",
        "16.00 + 1.84 = 17.84",
    ];
    assert_eq!(shipping(&[(&book, 1)]).await, expected);
    set("1", json!("parcels")).await;
    assert_eq!(
        shipping(&[(&book, 1)]).await[0],
        "shipping: 6.00 + 0.60 = 6.60"
    );
    // Two thirds and one third: 4.00 with 19% and 2.00 with 7%.
    set("2", Value::Null).await;
    let expected = [
        "shipping: 6.00 + 0.90 = 6.90",
        "rates 19%: 24.00 + 4.56 = 28.56",
        "rates 7%: 12.00 + 0.84 = 12.84",
        "36.00 + 5.40 = 41.40",
    ];
    assert_eq!(shipping(&[(&book, 1), (&mug, 1)]).await, expected);
    assert_eq!(
        shipping(&[(&book, 1)]).await[0],
        "shipping: 6.00 + 0.42 = 6.42"
    );
    // Free goods have no value to go with.
    assert_eq!(
        shipping(&[(&gift, 1)]).await[0],
        "shipping: 6.00 + 1.14 = 7.14"
    );
    // Free shipping is not the same as no shipping.
    let answer = shop.taxes(&[(&book, 1)], "FR&shipping=0").await;
    assert_eq!(answer[1], "shipping: 0.00 + 0.00 = 0.00");
}

#[sqlx::test]
async fn what_is_missing_never_counts_as_zero(db: PgPool) {
    let shop = shop(&db).await;
    let mug = shop.sold("MUG", "100").await;
    let refused = async |more: &str| {
        let lines = if more.contains("lines=") {
            String::new()
        } else {
            format!("lines={}:1&", mug.variant)
        };
        let (status, answer) = shop.get(&format!("/markets/1/tax?{lines}{more}")).await;
        assert_eq!(status, 422, "{answer}");
        mistakes(&answer).join(",")
    };
    shop.country("FR", &[("standard", "20")]).await;
    assert_eq!(refused("country=FR").await, "market no_tax_settings");
    shop.market(true, None).await;
    for (question, expected) in [
        ("country=BE".to_owned(), "country no_tax_rates"),
        ("country=".to_owned(), "country no_tax_rates"),
        ("shipping=1".to_owned(), "country no_tax_rates"),
        ("country=FR&shipping=-1".to_owned(), "shipping invalid"),
        ("country=FR&shipping=1.234".to_owned(), "shipping invalid"),
        ("country=FR&at=2020-01-01T00:00:00Z".to_owned(), "at past"),
        ("country=FR&lines=".to_owned(), "lines required"),
        ("country=FR&lines=1".to_owned(), "lines invalid"),
        ("country=FR&lines=1:0".to_owned(), "lines invalid"),
        ("country=FR&lines=1:1,1:2".to_owned(), "lines repeated"),
        ("country=FR&lines=999:1".to_owned(), "lines unknown"),
        (
            format!("country=FR&lines={}", vec!["1:1"; 101].join(",")),
            "lines too_many",
        ),
    ] {
        assert_eq!(refused(&question).await, expected, "{question}");
    }
    let (status, _) = shop
        .get(&format!(
            "/markets/9/tax?lines={}:1&country=FR",
            mug.variant
        ))
        .await;
    assert_eq!(status, 404);
    // A sum that does not fit, with the tax on top.
    let gold = shop.sold("GOLD", "1000000000000").await;
    let edit = json!({"version": "1", "prices_include_tax": false});
    assert_eq!(shop.put("/markets/1", &edit).await.0, 200);
    let lines = format!("country=FR&lines={}:90000", gold.variant);
    assert_eq!(refused(&lines).await, "lines too_large");
    let without = shop.sold("CUP", "").await;
    assert_eq!(
        shop.taxes(&[(&without, 3)], "FR").await[2],
        "0.00 + 0.00 = 0.00"
    );
}

/// A caller with a mistake gets an error, and not a wrong tax.
#[sqlx::test]
async fn other_modules_give_their_own_values(db: PgPool) {
    let shop = shop(&db).await;
    shop.country("FR", &[("standard", "20")]).await;
    shop.market(true, None).await;
    let mug = shop.sold("MUG", "100").await;
    let money = |minor, currency: &str| Amount::from_minor(minor, currency.parse().unwrap());
    let ask = async |value: Amount, shipping: Option<Amount>| {
        let line = TaxLine {
            variant: mug.variant.parse().unwrap(),
            value,
        };
        let order = Order {
            market: 1,
            address: Address {
                country: "FR".to_owned(),
                postcode: None,
            },
            lines: vec![line, line],
            shipping,
            at: None,
        };
        let tax = taxes(&shop.database, &order).await;
        tax.map(|tax| (tax.sums.tax.minor(), tax.sums.gross.minor()))
    };
    // The same variant can be in two lines, and its price in the shop does not matter.
    assert_eq!(ask(money(600, "EUR"), None).await.unwrap(), (200, 1200));
    for (value, shipping) in [
        (money(-1, "EUR"), None),
        (money(1, "JPY"), None),
        (money(1, "EUR"), Some(money(-1, "EUR"))),
        (money(1, "EUR"), Some(money(1, "JPY"))),
    ] {
        assert!(matches!(
            ask(value, shipping).await,
            Err(CommandError::Internal(_))
        ));
    }
}

#[sqlx::test]
async fn a_later_moment_has_its_price(db: PgPool) {
    let shop = shop(&db).await;
    shop.country("FR", &[("standard", "20")]).await;
    shop.market(true, None).await;
    let mug = shop.sold("MUG", "12").await;
    let sale = json!({"market": "1", "name": "Sale", "starts_at": "2090-01-01T00:00:00Z"});
    let list = shop.run::<AddPriceList>(sale).await.unwrap().id;
    let prices = json!([{"variant": mug.variant, "price": euro("6")}]);
    let prices = json!({"id": list.to_string(), "prices": prices});
    shop.run::<SetListPrices>(prices).await.unwrap();
    for (more, expected) in [
        ("FR", "10.00 + 2.00 = 12.00"),
        ("FR&at=2090-01-01T00:00:00Z", "5.00 + 1.00 = 6.00"),
    ] {
        assert_eq!(shop.taxes(&[(&mug, 1)], more).await[2], expected);
    }
}
