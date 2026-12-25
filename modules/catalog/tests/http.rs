//! The catalog over HTTP, with access keys. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use ecomminux_kernel::access::{AddApp, AddRole, CreateKey, GiveRole};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, TEST, shop, t_shirt};
use tower::ServiceExt;

/// The key of a new app with these permissions.
async fn app(shop: &Shop, permissions: &[&str]) -> String {
    let database = &shop.database;
    let name = format!("App {permissions:?}");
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

async fn send(
    shop: &Shop,
    key: Option<&str>,
    retry: &str,
    (method, address, body): (&str, &str, Option<&Value>),
) -> (u16, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(format!("/v1/catalog{address}"));
    if let Some(key) = key {
        request = request.header("Authorization", format!("Bearer {key}"));
    }
    if method != "GET" {
        request = request
            .header("Idempotency-Key", retry)
            .header("Content-Type", "application/json");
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
        "values": {"Size": "S", "Colour": "Blue"}, "attributes": {},
    });
    assert_eq!(product["variants"][0], variant);
    let (_, list) = send("", ("GET", "/products?sku=TS-M-RED", None)).await;
    let item = json!({"id": "1", "name": "Shirt", "state": "active", "version": "3"});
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
async fn attributes_have_their_own_permission(db: PgPool) {
    let shop = shop(&db).await;
    let products = app(&shop, &["catalog.view", "catalog.edit"]).await;
    let attributes = app(&shop, &["catalog.manage_attributes"]).await;
    let add = json!({"code": "a", "name": "A", "owner": "product", "kind": "text"});
    let edit = json!({"version": "1", "name": "B"});
    let book = support::book("B");
    let requests: [(_, (&str, &str, Option<&Value>)); 5] = [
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
