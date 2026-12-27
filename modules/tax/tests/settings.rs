//! Rates, settings and classes, from the spec `042-tax-calculation`. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{mistakes, shop};

#[sqlx::test]
async fn staff_set_the_rates_of_a_country(db: PgPool) {
    let shop = shop(&db).await;
    let july = "2027-07-01T00:00:00Z";
    let rates = json!([{"class": "standard", "percent": "16", "starts_at": july},
        {"class": "standard", "percent": "19.0"}, {"class": "books", "percent": "0"},
        {"class": "food_2", "percent": "7.1234"}, {"class": "food_2", "percent": "100", "starts_at": "1970-01-01T00:00:00Z"}]);
    assert_eq!(shop.get("/countries/DE").await.0, 404);
    let saved = shop.put("/countries/DE", &json!({"rates": rates})).await;
    assert_eq!(saved, (200, json!({"version": "1"})));
    let sorted = json!([{"class": "books", "percent": "0", "starts_at": null},
        {"class": "food_2", "percent": "7.1234", "starts_at": null},
        {"class": "food_2", "percent": "100", "starts_at": "1970-01-01T00:00:00Z"},
        {"class": "standard", "percent": "19", "starts_at": null},
        {"class": "standard", "percent": "16", "starts_at": july}]);
    let whole =
        |version: &str, rates: &Value| json!({"country": "DE", "version": version, "rates": rates});
    assert_eq!(shop.get("/countries/DE").await, (200, whole("1", &sorted)));

    // The same rates in another order change nothing.
    let same = json!({"version": "1", "rates": sorted});
    assert_eq!(
        shop.put("/countries/DE", &same).await,
        (200, json!({"version": "1"}))
    );
    let one = json!([{"class": "standard", "percent": "19", "starts_at": null}]);
    let next = json!({"version": "1", "rates": one});
    assert_eq!(
        shop.put("/countries/DE", &next).await,
        (200, json!({"version": "2"}))
    );
    assert_eq!(shop.get("/countries/DE").await, (200, whole("2", &one)));
    // An old version, and none although there are rates.
    assert_eq!(shop.put("/countries/DE", &next).await.0, 409);
    assert_eq!(
        shop.put("/countries/DE", &json!({"rates": one})).await.0,
        409
    );
    assert_eq!(shop.put("/countries/FR", &next).await.0, 404);
    assert_eq!(
        shop.changes().await,
        ["country 1 created", "country 1 edited"]
    );

    shop.country("AT", &[("standard", "20")]).await;
    let (_, all) = shop.get("/countries").await;
    let countries: Vec<_> = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| &one["country"])
        .collect();
    assert_eq!(countries, ["DE", "AT"]);
    let (_, page) = shop.get("/countries?limit=1").await;
    let next = page["next"].as_str().unwrap();
    let (_, page) = shop.get(&format!("/countries?limit=1&after={next}")).await;
    assert_eq!(page["items"][0]["country"], "AT");
}

#[sqlx::test]
async fn wrong_rates_are_refused(db: PgPool) {
    let shop = shop(&db).await;
    let standard = json!({"class": "standard", "percent": "19"});
    let with = |more: Value| json!([standard, more]);
    let many: Vec<_> = (0..101)
        .map(|n| json!({"class": format!("c{n}"), "percent": "1"}))
        .collect();
    let january = "2027-01-01T00:00:00Z";
    for (rates, expected) in [
        (json!([]), "rates invalid"),
        (json!(many), "rates invalid"),
        (
            json!([{"class": "books", "percent": "7"}]),
            "rates required",
        ),
        (
            json!([{"class": "standard", "percent": "7", "starts_at": january}]),
            "rates required",
        ),
        (
            with(json!({"class": "", "percent": "7"})),
            "rates[1].class invalid",
        ),
        (
            with(json!({"class": "My books", "percent": "7"})),
            "rates[1].class invalid",
        ),
        (
            with(json!({"class": "a".repeat(41), "percent": "7"})),
            "rates[1].class invalid",
        ),
        (
            with(json!({"class": "books", "percent": "7%"})),
            "rates[1].percent invalid",
        ),
        (
            with(json!({"class": "books", "percent": "-1"})),
            "rates[1].percent invalid",
        ),
        (
            with(json!({"class": "books", "percent": "100.0001"})),
            "rates[1].percent invalid",
        ),
        (
            with(json!({"class": "books", "percent": "7.12345"})),
            "rates[1].percent invalid",
        ),
        (with(standard.clone()), "rates[1].starts_at repeated"),
        (
            with(json!({"class": "books", "percent": "7", "starts_at": "1969-12-31T23:59:59Z"})),
            "rates[1].starts_at invalid",
        ),
        (
            with(json!({"class": "books", "percent": "7", "starts_at": "2200-01-01T00:00:01Z"})),
            "rates[1].starts_at invalid",
        ),
    ] {
        let (status, answer) = shop.put("/countries/DE", &json!({"rates": rates})).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec![expected.to_owned()]),
            "{rates}"
        );
    }
    for country in ["XX", "de", "DEU"] {
        let answer = shop
            .put(
                &format!("/countries/{country}"),
                &json!({"rates": [standard]}),
            )
            .await;
        assert_eq!(
            (answer.0, mistakes(&answer.1)),
            (422, vec!["country unknown".to_owned()])
        );
    }
    assert!(shop.changes().await.is_empty());
    // The most that fit.
    let mut many = many[..99].to_vec();
    many.push(standard);
    many[0]["class"] = json!("a".repeat(40));
    assert_eq!(
        shop.put("/countries/DE", &json!({"rates": many})).await.0,
        200
    );
}

#[sqlx::test]
async fn staff_set_up_a_market(db: PgPool) {
    let shop = shop(&db).await;
    assert_eq!(shop.get("/markets/1").await.0, 404);
    let unknown = json!({"prices_include_tax": true, "shipping_class": "parcels"});
    let (status, answer) = shop.put("/markets/1", &unknown).await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec!["shipping_class unknown".to_owned()])
    );
    let (status, answer) = shop
        .put("/markets/9", &json!({"prices_include_tax": true}))
        .await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec!["market unknown".to_owned()])
    );

    let first = json!({"prices_include_tax": true, "shipping_class": "standard"});
    assert_eq!(
        shop.put("/markets/1", &first).await,
        (200, json!({"version": "1"}))
    );
    let whole = json!({"market": "1", "version": "1", "prices_include_tax": true, "shipping_class": "standard"});
    assert_eq!(shop.get("/markets/1").await, (200, whole));
    assert_eq!(shop.put("/markets/1", &first).await.0, 409);
    let mut same = first.clone();
    same["version"] = json!("1");
    assert_eq!(
        shop.put("/markets/1", &same).await,
        (200, json!({"version": "1"}))
    );
    shop.country("FR", &[("standard", "20"), ("parcels", "10")])
        .await;
    for (version, body) in [
        (
            "1",
            json!({"prices_include_tax": false, "shipping_class": "parcels"}),
        ),
        ("2", json!({"prices_include_tax": false})),
    ] {
        let mut edit = body.clone();
        edit["version"] = json!(version);
        assert_eq!(shop.put("/markets/1", &edit).await.0, 200);
        assert_eq!(shop.put("/markets/1", &edit).await.0, 409);
    }
    let whole =
        json!({"market": "1", "version": "3", "prices_include_tax": false, "shipping_class": null});
    assert_eq!(shop.get("/markets/1").await, (200, whole));
    assert_eq!(shop.put("/markets/2", &same).await.0, 404);
    // Staff can change the other setting after the class has gone, but nobody can choose it any more.
    let parcels = |version: &str, include: bool| json!({"version": version, "prices_include_tax": include, "shipping_class": "parcels"});
    assert_eq!(shop.put("/markets/1", &parcels("3", false)).await.0, 200);
    let rates = json!({"version": "1", "rates": [{"class": "standard", "percent": "20"}]});
    assert_eq!(shop.put("/countries/FR", &rates).await.0, 200);
    assert_eq!(shop.put("/markets/1", &parcels("4", true)).await.0, 200);
    let gone = json!({"version": "5", "prices_include_tax": true});
    assert_eq!(shop.put("/markets/1", &gone).await.0, 200);
    let (status, answer) = shop.put("/markets/1", &parcels("6", true)).await;
    assert_eq!(
        (status, mistakes(&answer)),
        (422, vec!["shipping_class unknown".to_owned()])
    );
    let expected = [
        "market 1 created",
        "country 1 created",
        "market 1 edited",
        "market 1 edited",
        "market 1 edited",
        "country 1 edited",
        "market 1 edited",
        "market 1 edited",
    ];
    assert_eq!(shop.changes().await, expected);
}

#[sqlx::test]
async fn staff_give_products_a_class(db: PgPool) {
    let shop = shop(&db).await;
    let (a, b) = (
        shop.sold("A", "").await.product,
        shop.sold("B", "").await.product,
    );
    shop.country(
        "FR",
        &[("standard", "20"), ("books", "5.5"), ("food", "10")],
    )
    .await;
    let log = shop.changes().await.len();
    let changed = |n: u32| (200, json!({"changed": n}));
    assert_eq!(shop.class("standard", &[&a]).await, changed(0));
    assert_eq!(shop.class("books", &[&b, &a]).await, changed(2));
    assert_eq!(shop.class("books", &[&a, &a]).await, changed(0));
    assert_eq!(shop.class("food", &[&a, &b]).await, changed(2));
    assert_eq!(shop.class("standard", &[&a]).await, changed(1));
    let own = shop.get(&format!("/products?products={a},{b},999")).await;
    assert_eq!(
        own,
        (200, json!({"products": [{"product": b, "class": "food"}]}))
    );
    let expected = [&a, &b, &a, &b, &a].map(|id| format!("product {id} changed"));
    assert_eq!(shop.changes().await[log..], expected);

    let many = vec![a.as_str(); 1001];
    for (class, products, expected) in [
        ("toys", &[a.as_str()][..], "class unknown"),
        ("books", &[], "products invalid"),
        ("books", &many, "products invalid"),
        ("books", &[&a, "999"], "products unknown"),
    ] {
        let (status, answer) = shop.class(class, products).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec![expected.to_owned()])
        );
    }
    for (address, expected) in [
        ("/products".to_owned(), "products required"),
        ("/products?products=1,x".to_owned(), "products invalid"),
        (
            format!("/products?products={}", many.join(",")),
            "products too_many",
        ),
    ] {
        let (status, answer) = shop.get(&address).await;
        assert_eq!(
            (status, mistakes(&answer)),
            (422, vec![expected.to_owned()])
        );
    }
}

#[sqlx::test]
async fn each_action_has_its_permission(db: PgPool) {
    let shop = shop(&db).await;
    let mug = shop.sold("MUG", "10").await;
    let viewer = shop.app(&["tax.view"]).await;
    let editor = shop.app(&["tax.edit", "pricing.edit"]).await;
    let rates = json!({"rates": [{"class": "standard", "percent": "20"}]});
    let market = json!({"prices_include_tax": true});
    let products = json!({"class": "standard", "products": [mug.product]});
    for (address, body) in [
        ("/countries/FR", &rates),
        ("/markets/1", &market),
        ("/products", &products),
    ] {
        assert_eq!(shop.send(&viewer, "PUT", address, Some(body)).await.0, 403);
        assert_eq!(shop.send(&editor, "PUT", address, Some(body)).await.0, 200);
    }
    let try_it = format!("/markets/1/tax?lines={}:1&country=FR", mug.variant);
    for address in [
        "/countries",
        "/countries/FR",
        "/markets/1",
        "/products?products=1",
        &try_it,
    ] {
        assert_eq!(
            shop.send(&viewer, "GET", address, None).await.0,
            200,
            "{address}"
        );
        assert_eq!(
            shop.send(&editor, "GET", address, None).await.0,
            403,
            "{address}"
        );
    }
}
