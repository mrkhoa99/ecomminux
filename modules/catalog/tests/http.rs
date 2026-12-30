//! The catalog over HTTP, with access keys. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use access::AccessControl;
use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use axum::body::{Body, to_bytes};
use axum::http::Request;
use ecomminux_files::{Files, Storage};
use ecomminux_http::Api;
use ecomminux_kernel::Registry;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, TEST, shop, t_shirt};
use tower::ServiceExt;

/// The key of a new app with these permissions.
async fn app(shop: &Shop, permissions: &[&str]) -> String {
    let database = &shop.database;
    // A name can have 100 characters.
    let name: String = format!("App {permissions:?}").chars().take(100).collect();
    let add = AddApp { name: name.clone() };
    let caller = database.execute(&TEST, &add).await.unwrap();
    let permissions = permissions.iter().map(|&p| p.to_owned()).collect();
    let role = AddRole { name, permissions };
    let role = database.execute(&TEST, &role).await.unwrap();
    let give = GiveRole { caller, role };
    database.execute(&TEST, &give).await.unwrap();
    let create = CreateKey { caller, days: None };
    let key = database.execute(&TEST, &create).await.unwrap();
    key.reveal().to_owned()
}

/// The method, address and body.
type Call<'a> = (&'a str, &'a str, Option<&'a Value>);

async fn send(
    shop: &Shop,
    key: Option<&str>,
    retry: &str,
    (method, address, body): Call<'_>,
) -> (u16, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(format!("/v1/admin/catalog{address}"));
    if let Some(key) = key {
        request = request.header("Authorization", format!("Bearer {key}"));
    }
    if method != "GET" {
        request = request.header("Idempotency-Key", retry);
    }
    if body.is_some() {
        request = request.header("Content-Type", "application/json");
    }
    let body = body.map_or(Body::empty(), |body| Body::from(body.to_string()));
    let answer = shop.router.clone();
    let answer = answer.oneshot(request.body(body).unwrap()).await.unwrap();
    let status = answer.status().as_u16();
    let bytes = to_bytes(answer.into_body(), 10_000_000).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[sqlx::test]
async fn an_app_works_with_a_product(db: PgPool) {
    let shop = shop(&db).await;
    let key = app(&shop, &["catalog.view", "catalog.edit"]).await;
    let shirt = t_shirt("TS");
    let send = async |retry, request| send(&shop, Some(&key), retry, request).await;
    // Sent twice, but there is one product.
    for _ in 0..2 {
        let answer = send("1", ("POST", "/products", Some(&shirt))).await;
        assert_eq!(answer, (200, json!({"id": "1", "version": "1"})));
    }
    let edit = json!({"version": "1", "name": "Shirt"});
    let answer = send("2", ("PATCH", "/products/1", Some(&edit))).await;
    assert_eq!(answer, (200, json!({"id": "1", "version": "2"})));
    let state = json!({"version": "2", "state": "active"});
    let answer = send("3", ("PUT", "/products/1/state", Some(&state))).await;
    assert_eq!(answer.1["version"], "3");
    let (status, product) = send("", ("GET", "/products/1", None)).await;
    assert_eq!((status, &product["name"]), (200, &json!("Shirt")));
    let variant = json!({
        "id": product["variants"][0]["id"], "sku": "ts-s-blue", "barcode": null,
        "delivery": "shipped", "archived": false, "for_sale": true,
        "values": {"Size": "S", "Colour": "Blue"}, "attributes": {}, "images": [],
    });
    assert_eq!(product["variants"][0], variant);
    let (_, list) = send("", ("GET", "/products?sku=TS-M-RED", None)).await;
    let item =
        json!({"id": "1", "name": "Shirt", "state": "active", "version": "3", "image": null});
    assert_eq!(list, json!({"items": [item], "next": null}));

    let (status, refused) = send("4", ("PATCH", "/products/1", Some(&edit))).await;
    assert_eq!((status, &refused["code"]), (409, &json!("conflict")));
    let (status, refused) = send("5", ("POST", "/products", Some(&shirt))).await;
    assert_eq!((status, &refused["code"]), (422, &json!("invalid_input")));
    assert_eq!(refused["problems"][3]["field"], "variants[3].sku");
    let (status, missing) = send("", ("GET", "/products/9", None)).await;
    assert_eq!((status, &missing["code"]), (404, &json!("not_found")));
}

#[sqlx::test]
async fn an_app_adds_an_attribute_and_sets_it(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.create(support::book("B")).await.unwrap().id;
    let permissions = ["catalog.view", "catalog.edit", "catalog.manage_attributes"];
    let key = app(&shop, &permissions).await;
    let send = async |retry, request| send(&shop, Some(&key), retry, request).await;
    let choices = json!([{"code": "wool", "name": "Wool"}]);
    let add = json!({
        "code": "material", "name": "Material", "owner": "product", "kind": "choice",
        "choices": choices,
    });
    let answer = send("1", ("POST", "/attributes", Some(&add))).await;
    assert_eq!(answer, (200, json!({"id": "1", "version": "1"})));
    let one = format!("/products/{id}");
    let set = json!({"version": "1", "attributes": {"material": "wool"}});
    assert_eq!(send("2", ("PATCH", &one, Some(&set))).await.0, 200);
    let product = send("", ("GET", &one, None)).await.1;
    assert_eq!(product["attributes"], json!({"material": "wool"}));
    let attribute = json!({
        "id": "1", "version": "1", "code": "material", "name": "Material", "owner": "product",
        "kind": "choice", "unit": null, "max_length": null, "min": null, "max": null,
        "decimals": null, "choices": choices, "required": false, "public": false,
        "archived": false,
    });
    let answer = send("", ("GET", "/attributes/1", None)).await;
    assert_eq!(answer, (200, attribute.clone()));
    let answer = send("", ("GET", "/attributes?owner=product", None)).await;
    assert_eq!(answer.1, json!({"items": [attribute], "next": null}));

    // Codes from a client can be anything.
    let set = json!({"version": "2", "attributes": {"\0": "x", "": 1, "a'b{}\",": null}});
    let (status, refused) = send("3", ("PATCH", &one, Some(&set))).await;
    assert_eq!(status, 422, "{refused}");
    let refuse = json!({"version": "1", "choices": [{"code": "silk", "name": "Silk"}]});
    let (status, refused) = send("4", ("PATCH", "/attributes/1", Some(&refuse))).await;
    assert_eq!(
        (status, &refused["problems"][0]["code"]),
        (422, &json!("in_use"))
    );
    assert_eq!(send("", ("GET", "/attributes/9", None)).await.0, 404);
}

#[sqlx::test]
async fn an_app_builds_a_tree(db: PgPool) {
    let shop = shop(&db).await;
    shop.create(support::book("B")).await.unwrap();
    let all = app(
        &shop,
        &["catalog.view", "catalog.edit", "catalog.manage_categories"],
    )
    .await;
    let sorter = app(&shop, &["catalog.edit"]).await;
    let viewer = app(&shop, &["catalog.view"]).await;
    let men = json!({"name": "Men", "visible": true});
    let edit = json!({"version": "1", "description": "x"});
    let top = json!({"position": "first"});
    let put = json!({"put": ["1"]});
    let saved = |version: &str| json!({"id": "1", "version": version});
    let id = json!({"id": "1"});
    let requests: [(_, Call<'_>, Option<Value>); 9] = [
        (
            "tree",
            ("POST", "/categories", Some(&men)),
            Some(saved("1")),
        ),
        (
            "tree",
            ("PATCH", "/categories/1", Some(&edit)),
            Some(saved("2")),
        ),
        (
            "tree",
            ("PUT", "/categories/1/place", Some(&top)),
            Some(saved("2")),
        ),
        (
            "sort",
            ("PATCH", "/categories/1/products", Some(&put)),
            Some(id.clone()),
        ),
        ("view", ("GET", "/categories", None), None),
        ("view", ("GET", "/categories/1", None), None),
        (
            "view",
            ("GET", "/categories/1/products?inside=true", None),
            None,
        ),
        ("view", ("GET", "/products/1/categories", None), None),
        ("tree", ("DELETE", "/categories/1", None), Some(id)),
    ];
    for (n, (needs, request, expected)) in requests.into_iter().enumerate() {
        for (key, name) in [(&sorter, "sort"), (&viewer, "view")] {
            let answer = send(&shop, Some(key), &n.to_string(), request).await;
            let status = if name == needs { 200 } else { 403 };
            assert_eq!(answer.0, status, "{name} {request:?}");
        }
        // A repeat gets the same answer, also after a delete.
        for _ in 0..2 {
            let (status, answer) = send(&shop, Some(&all), &n.to_string(), request).await;
            assert_eq!(status, 200, "{request:?} {answer}");
            assert!(expected.as_ref().is_none_or(|e| *e == answer), "{answer}");
        }
    }
    for address in [
        "/categories/1",
        "/categories/1/products",
        "/products/9/categories",
    ] {
        assert_eq!(
            send(&shop, Some(&all), "", ("GET", address, None)).await.0,
            404
        );
    }
}

#[sqlx::test]
async fn an_app_opens_a_market(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.create(support::book("B")).await.unwrap().id;
    shop.set_state(id, "active").await.unwrap();
    let all = app(
        &shop,
        &["catalog.view", "catalog.edit", "catalog.manage_markets"],
    )
    .await;
    let editor = app(&shop, &["catalog.edit"]).await;
    let viewer = app(&shop, &["catalog.view"]).await;
    let market = json!({"code": "eu", "name": "Europe", "currency": "EUR"});
    let channel = json!({"code": "web", "name": "Web", "market": "1"});
    let open = json!({"version": "1", "open": true});
    let offers = json!({"market": "1", "products": ["1"], "offered": "yes"});
    let requests: [(_, Call<'_>); 9] = [
        ("market", ("POST", "/markets", Some(&market))),
        ("market", ("POST", "/channels", Some(&channel))),
        ("market", ("PATCH", "/markets/1", Some(&open))),
        ("market", ("PATCH", "/channels/web", Some(&open))),
        // Here, the market is ready.
        ("view", ("GET", "/channels/web/products", None)),
        ("view", ("GET", "/products/1/offers", None)),
        ("view", ("GET", "/markets", None)),
        ("view", ("GET", "/channels?market=1", None)),
        ("edit", ("PUT", "/offers", Some(&offers))),
    ];
    for (n, (needs, request)) in requests.into_iter().enumerate() {
        for (key, name) in [(&editor, "edit"), (&viewer, "view")] {
            let answer = send(&shop, Some(key), &n.to_string(), request).await;
            let status = if name == needs { 200 } else { 403 };
            assert_eq!(answer.0, status, "{name} {request:?}");
        }
        let (status, answer) = send(&shop, Some(&all), &n.to_string(), request).await;
        assert_eq!(status, 200, "{request:?} {answer}");
        match n {
            4 => assert_eq!(answer["items"][0]["id"], "1"),
            5 => assert_eq!(answer["items"][0]["channels"][0]["for_sale"], true),
            // The editor has already changed it.
            8 => assert_eq!(answer, json!({"changed": 0})),
            _ => {}
        }
    }
    for address in ["/channels/9/products", "/products/9/offers"] {
        assert_eq!(
            send(&shop, Some(&all), "", ("GET", address, None)).await.0,
            404
        );
    }
}

#[sqlx::test]
async fn attributes_have_their_own_permission(db: PgPool) {
    let shop = shop(&db).await;
    let products = app(&shop, &["catalog.view", "catalog.edit"]).await;
    let attributes = app(&shop, &["catalog.manage_attributes"]).await;
    let add = json!({"code": "a", "name": "A", "owner": "product", "kind": "text"});
    let edit = json!({"version": "1", "name": "B"});
    let book = support::book("B");
    let shoes = json!({"name": "Shoes", "options": [{"name": "Size", "values": ["36"]}]});
    let boot =
        json!({"name": "Boot", "type": "1", "variants": [{"sku": "S", "values": {"Size": "36"}}]});
    let requests: [(_, (&str, &str, Option<&Value>)); 10] = [
        (false, ("POST", "/product-types", Some(&shoes))),
        (true, ("POST", "/products", Some(&boot))),
        (false, ("PATCH", "/product-types/1", Some(&edit))),
        (true, ("GET", "/product-types", None)),
        (true, ("GET", "/product-types/1", None)),
        (false, ("POST", "/attributes", Some(&add))),
        (false, ("PATCH", "/attributes/1", Some(&edit))),
        (true, ("GET", "/attributes", None)),
        (true, ("GET", "/attributes/1", None)),
        (true, ("POST", "/products", Some(&book))),
    ];
    for (n, (for_products, request)) in requests.into_iter().enumerate() {
        for (key, allowed) in [(&products, for_products), (&attributes, !for_products)] {
            let answer = send(&shop, Some(key), &n.to_string(), request).await;
            let status = if allowed { 200 } else { 403 };
            assert_eq!(answer.0, status, "{request:?} {answer:?}");
        }
    }
}

#[sqlx::test]
async fn a_list_is_by_sku_or_type(db: PgPool) {
    let shop = shop(&db).await;
    let viewer = app(&shop, &["catalog.view"]).await;
    for (address, status) in [
        ("/products?type=1&sku=A", 422),
        ("/products?type=1", 200),
        ("/products?find=a&type=1&state=draft", 200),
        ("/products?find=a&sku=A", 422),
        ("/products?find=a&without_name_in=fr", 422),
        ("/products?find=a&source=x&key=1", 422),
        ("/product-types/9", 404),
        ("/products?type=1&without_name_in=fr", 422),
        ("/products?sku=A&without_name_in=fr", 422),
        ("/products?without_name_in=fr", 422),
        ("/products/9/values", 404),
        ("/products/9/values?language=fr", 422),
        ("/products/9/values?channel=web", 422),
        ("/products/9/special-values", 404),
        ("/products/9/special-values?language=fr", 422),
        ("/channels/web/products?language=fr", 422),
    ] {
        let answer = send(&shop, Some(&viewer), "", ("GET", address, None)).await;
        assert_eq!(answer.0, status, "{address} {answer:?}");
    }
}

#[sqlx::test]
async fn each_request_needs_its_permission(db: PgPool) {
    let shop = shop(&db).await;
    let id = shop.create(t_shirt("TS")).await.unwrap().id;
    let viewer = app(&shop, &["catalog.view"]).await;
    let editor = app(&shop, &["catalog.edit"]).await;
    let edit = json!({"version": "1", "name": "T-shirt"});
    let state = json!({"version": "1", "state": "draft"});
    let (one, put) = (format!("/products/{id}"), format!("/products/{id}/state"));
    let book = support::book("B");
    let requests: [(&str, &str, Option<&Value>); 6] = [
        ("GET", &one, None),
        ("GET", "/products", None),
        ("GET", "/delivery-kinds", None),
        ("POST", "/products", Some(&book)),
        ("PATCH", &one, Some(&edit)),
        ("PUT", &put, Some(&state)),
    ];
    for (n, request) in requests.into_iter().enumerate() {
        let reads = n < 3;
        let retry = n.to_string();
        for (key, status) in [
            (None, 401),
            (Some(&viewer), if reads { 200 } else { 403 }),
            (Some(&editor), if reads { 403 } else { 200 }),
        ] {
            let key = key.map(String::as_str);
            let answer = send(&shop, key, &retry, request).await;
            assert_eq!(answer.0, status, "{request:?} {answer:?}");
        }
    }
}

/// SC-001: one request adds a language, and one translates a product.
#[sqlx::test]
async fn an_app_translates_a_product(db: PgPool) {
    let shop = shop(&db).await;
    shop.create(support::book("B")).await.unwrap();
    let all = ["catalog.view", "catalog.edit", "catalog.manage_markets"];
    let all = app(&shop, &all).await;
    let editor = app(&shop, &["catalog.edit"]).await;
    let viewer = app(&shop, &["catalog.view"]).await;
    let markets = app(&shop, &["catalog.manage_markets"]).await;
    let en = json!({"code": "en", "name": "English"});
    let fr = json!({"code": "fr", "name": "French"});
    let livre = json!({"language": "fr", "name": "Livre"});
    let back = json!({"language": "fr", "version": "1", "name": ""});
    let edit = json!({"version": "1", "name": "Français"});
    let requests: [(_, Call<'_>, Option<Value>); 10] = [
        (
            "markets",
            ("POST", "/languages", Some(&en)),
            Some(json!({"id": "1", "version": "1"})),
        ),
        (
            "markets",
            ("POST", "/languages", Some(&fr)),
            Some(json!({"id": "2", "version": "1"})),
        ),
        (
            "edit",
            ("PATCH", "/products/1/special-values", Some(&livre)),
            Some(json!({"id": "1", "version": "1"})),
        ),
        (
            "view",
            ("GET", "/products/1/values?language=fr", None),
            None,
        ),
        ("view", ("GET", "/products/1/special-values", None), None),
        (
            "view",
            ("GET", "/products?without_name_in=fr", None),
            Some(json!({"items": [], "next": null})),
        ),
        (
            "edit",
            ("PATCH", "/products/1/special-values", Some(&back)),
            Some(json!({"id": "1", "version": null})),
        ),
        (
            "markets",
            ("PATCH", "/languages/2", Some(&edit)),
            Some(json!({"id": "2", "version": "2"})),
        ),
        ("view", ("GET", "/languages", None), None),
        (
            "markets",
            ("DELETE", "/languages/2", None),
            Some(json!({"id": "2"})),
        ),
    ];
    for (n, (needs, request, expected)) in requests.into_iter().enumerate() {
        for (key, name) in [(&editor, "edit"), (&viewer, "view"), (&markets, "markets")] {
            if name != needs {
                let answer = send(&shop, Some(key), &n.to_string(), request).await;
                assert_eq!(answer.0, 403, "{name} {request:?}");
            }
        }
        let (status, answer) = send(&shop, Some(&all), &n.to_string(), request).await;
        assert_eq!(status, 200, "{request:?} {answer}");
        assert!(expected.as_ref().is_none_or(|e| *e == answer), "{answer}");
        if n == 3 {
            assert_eq!(answer["name"]["value"], "Livre");
        }
    }
}

/// An app reads what is missing, translates it, and the list is empty.
#[sqlx::test]
async fn an_app_translates_all_labels(db: PgPool) {
    let shop = shop(&db).await;
    let all = [
        "catalog.view",
        "catalog.edit",
        "catalog.manage_attributes",
        "catalog.manage_categories",
        "catalog.manage_markets",
    ];
    let keys = [
        app(&shop, &all[..1]).await,
        app(&shop, &all[1..2]).await,
        app(&shop, &all[2..3]).await,
        app(&shop, &all[3..4]).await,
        app(&shop, &all[4..]).await,
    ];
    let every = app(&shop, &all).await;
    let mut shirt = support::book("B");
    shirt["options"] = json!([{"name": "Size", "values": ["S"]}]);
    shirt["variants"][0]["values"] = json!({"Size": "S"});
    let care = json!({"code": "care", "name": "Care", "owner": "product", "kind": "text"});
    for (n, call) in [
        (
            "POST",
            "/languages",
            Some(&json!({"code": "en", "name": "English"})),
        ),
        (
            "POST",
            "/languages",
            Some(&json!({"code": "fr", "name": "French"})),
        ),
        ("POST", "/categories", Some(&json!({"name": "Shirts"}))),
        ("POST", "/attributes", Some(&care)),
        ("POST", "/products", Some(&shirt)),
    ]
    .into_iter()
    .enumerate()
    {
        let answer = send(&shop, Some(&every), &format!("start {n}"), call).await;
        assert_eq!(answer.0, 200, "{answer:?}");
    }
    let missing = json!({"items": [
        {"kind": "category", "id": "1", "field": "name", "text": "Shirts"},
        {"kind": "attribute", "id": "1", "text": "Care"},
        {"kind": "option", "option": "Size", "products": 1},
        {"kind": "value", "option": "Size", "value": "S", "products": 1},
    ], "next": null});
    let shirts = json!({"language": "fr", "name": "Chemises"});
    let entretien = json!({"language": "fr", "name": "Entretien"});
    let words = json!({"language": "fr", "words": [
        {"option": "Size", "text": "Taille"}, {"option": "Size", "value": "S", "text": "P"},
    ]});
    let saved = |version: &str| Some(json!({"id": "1", "version": version}));
    let new = json!({"words": [{"id": "1", "version": "3"}, {"id": "2", "version": "4"}]});
    let none = json!({"items": [], "next": null});
    let labels = "/untranslated-labels?language=fr";
    // The number is the place of the only permission that is needed.
    let requests: [(usize, Call<'_>, Option<Value>); 10] = [
        (0, ("GET", labels, None), Some(missing)),
        (
            3,
            ("PATCH", "/categories/1/translations", Some(&shirts)),
            saved("1"),
        ),
        (
            2,
            ("PATCH", "/attributes/1/translations", Some(&entretien)),
            saved("2"),
        ),
        (1, ("PATCH", "/words", Some(&words)), Some(new)),
        (0, ("GET", labels, None), Some(none)),
        (0, ("GET", "/categories/1/translations", None), None),
        (0, ("GET", "/attributes/1/translations", None), None),
        (0, ("GET", "/words?language=fr", None), None),
        (0, ("GET", "/words/2", None), None),
        (0, ("GET", "/products/1/values?language=fr", None), None),
    ];
    for (n, (needs, request, expected)) in requests.into_iter().enumerate() {
        for (place, key) in keys.iter().enumerate() {
            if place != needs {
                let answer = send(&shop, Some(key), &n.to_string(), request).await;
                assert_eq!(answer.0, 403, "{place} {request:?}");
            }
        }
        let (status, answer) = send(&shop, Some(&keys[needs]), &n.to_string(), request).await;
        assert_eq!(status, 200, "{request:?} {answer}");
        assert!(expected.as_ref().is_none_or(|e| *e == answer), "{answer}");
        if n == 9 {
            assert_eq!(answer["options"][0]["values"][0]["value"], "P");
        }
    }
    for (address, status) in [
        ("/untranslated-labels", 422),
        ("/untranslated-labels?language=en", 422),
        ("/untranslated-labels?language=it", 422),
        ("/words", 422),
        ("/words?language=en", 422),
        ("/words/9", 404),
        ("/categories?language=it", 422),
        ("/categories/1?language=it", 422),
        ("/categories/9/translations", 404),
        ("/attributes?language=it", 422),
        ("/attributes/9/translations", 404),
        ("/products/1/categories?language=it", 422),
    ] {
        let answer = send(&shop, Some(&every), "", ("GET", address, None)).await;
        assert_eq!(answer.0, status, "{address} {answer:?}");
    }
}

#[sqlx::test]
async fn an_app_sends_photos_and_shows_them(db: PgPool) {
    let mut shop = shop(&db).await;
    let folder = std::env::temp_dir().join(format!("catalog-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let registry =
        Registry::new(vec![Box::new(AccessControl), Box::new(catalog::Catalog)]).unwrap();
    let storage = Storage::new(folder.to_str().unwrap(), None).unwrap();
    let api = Api::new(&registry).unwrap();
    let api = api.with_files(Files::new(&registry, storage));
    shop.router = api.router(shop.database.clone());
    shop.create(t_shirt("a")).await.unwrap();
    let view = app(&shop, &["catalog.view"]).await;
    let edit = app(&shop, &["catalog.edit"]).await;
    let red = shop.read(1).await["options"][1]["values"][1]["id"].clone();

    let photo = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../framework/files/tests/images/turned.jpg"
    );
    let photo = std::fs::read(photo).unwrap();
    let upload = async |key: &str| {
        let request = Request::post("/v1/admin/catalog/files/product_image")
            .header("Authorization", format!("Bearer {key}"))
            .header("File-Name", "red.jpg")
            .body(Body::from(photo.clone()));
        let answer = shop.router.clone().oneshot(request.unwrap()).await.unwrap();
        let status = answer.status().as_u16();
        let bytes = to_bytes(answer.into_body(), 10_000).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap())
    };
    assert_eq!(upload(&view).await.0, 403);
    let mut files = Vec::new();
    for _ in 0..8 {
        let (status, file) = upload(&edit).await;
        assert_eq!((status, &file["width"]), (200, &json!(40)), "{file}");
        assert_eq!(file["height"], 60);
        files.push(file["id"].clone());
    }
    // SC-001: 8 photos are added, ordered, linked and described with one request.
    let images = files.iter().rev();
    let images = images.map(|file| json!({"file": file, "linked_to": [red], "text": "Red"}));
    let images = json!({"version": "1", "images": images.collect::<Vec<_>>()});
    let put = ("PUT", "/products/1/images", Some(&images));
    assert_eq!(send(&shop, Some(&view), "1", put).await.0, 403);
    assert_eq!(send(&shop, None, "1", put).await.0, 401);
    let (status, saved) = send(&shop, Some(&edit), "1", put).await;
    assert_eq!((status, &saved["version"]), (200, &json!("2")), "{saved}");
    // The same request again, as after a lost answer.
    assert_eq!(
        send(&shop, Some(&edit), "1", put).await,
        (200, saved.clone())
    );

    for address in [
        "/products/1/images",
        "/products/1",
        "/products?without_image_text_in=fr",
    ] {
        let answer = send(&shop, Some(&edit), "", ("GET", address, None)).await;
        assert_eq!(answer.0, 403, "{address}");
    }
    let (_, product) = send(&shop, Some(&view), "", ("GET", "/products/1", None)).await;
    assert_eq!(product["variants"][1]["images"], saved["images"]);
    assert_eq!(product["variants"][0]["images"], json!([]));
    let (status, all) = send(&shop, Some(&view), "", ("GET", "/products/1/images", None)).await;
    assert_eq!((status, all["items"].as_array().unwrap().len()), (200, 8));
    let address = product["images"]["items"][7]["address"].as_str().unwrap();
    let request = Request::get(address).body(Body::empty()).unwrap();
    let answer = shop.router.clone().oneshot(request).await.unwrap();
    assert_eq!(to_bytes(answer.into_body(), 10_000).await.unwrap(), photo);
    for (address, status) in [
        ("/products/9/images", 404),
        ("/products?without_image_text_in=it", 422),
        ("/products?without_image_text_in=en&sku=a", 422),
    ] {
        let answer = send(&shop, Some(&view), "", ("GET", address, None)).await;
        assert_eq!(answer.0, status, "{address} {answer:?}");
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[sqlx::test]
async fn an_app_loads_a_file(db: PgPool) {
    let shop = shop(&db).await;
    let view = app(&shop, &["catalog.view"]).await;
    let edit = app(&shop, &["catalog.edit"]).await;
    let load = async |key: Option<&str>, source: &str, file: &str| {
        let mut request = Request::post(format!("/v1/admin/catalog/sources/{source}/products"))
            .header("Content-Type", "application/jsonl");
        if let Some(key) = key {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        let request = request.body(Body::from(file.to_owned())).unwrap();
        let answer = shop.router.clone().oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let bytes = to_bytes(answer.into_body(), 10_000).await.unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    };
    // The example of the contract.
    let file = r#"{"key": "A-1001", "name": "T-shirt", "state": "active", "options": [{"name": "Size", "values": ["S", "M"]}], "variants": [{"sku": "TS-S", "values": {"Size": "S"}}, {"sku": "TS-M", "values": {"Size": "M"}}]}
{"key": "A-1002", "description": "", "variants": [{"sku": "ts-s", "archived": true}]}"#;
    assert_eq!(load(None, "erp", file).await.0, 401);
    assert_eq!(load(Some(&view), "erp", file).await.0, 403);
    for source in ["ERP", "a.b", &"x".repeat(41)] {
        assert_eq!(load(Some(&edit), source, file).await.0, 422, "{source}");
    }
    let count = "SELECT count(*) FROM catalog.product";
    let count: i64 = sqlx::query_scalar(count).fetch_one(&db).await.unwrap();
    assert_eq!(count, 0);

    let (status, answer) = load(Some(&edit), "erp", file).await;
    assert_eq!(status, 200);
    let lines: Vec<Value> = answer
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(
        lines[0],
        json!({"line": 1, "key": "A-1001", "result": "added", "id": "1"})
    );
    let message = "Product 1 has this SKU, and this line is not for it";
    let problem = json!({"field": "variants[0].sku", "code": "taken", "message": message});
    let refused = json!({
        "line": 2, "key": "A-1002", "result": "refused", "code": "invalid_input",
        "detail": "the input is not valid", "problems": [problem],
    });
    assert_eq!(lines[1], refused);
    let end = json!({"end": {"added": 1, "changed": 0, "unchanged": 0, "refused": 1}});
    assert_eq!(lines[2..], [end]);

    for (address, status) in [
        ("/products?source=erp&key=A-1001", 200),
        ("/products?source=erp", 422),
        ("/products?key=A-1001", 422),
        ("/products?source=erp&key=A-1001&sku=ts-s", 422),
    ] {
        let answer = send(&shop, Some(&view), "", ("GET", address, None)).await;
        assert_eq!(answer.0, status, "{address} {answer:?}");
    }
    // The audit record shows who has loaded the product.
    let audit = "SELECT count(*) FROM audit.entry WHERE command = 'catalog.load_product'
        AND caller LIKE 'app%'";
    let audit: i64 = sqlx::query_scalar(audit).fetch_one(&db).await.unwrap();
    assert_eq!(audit, 2);
}
