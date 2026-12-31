//! Addresses of customers. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, TEST, mistake, session, shop};

fn home() -> Value {
    json!({"name": "Anna Example", "company": null, "street": "1 Long Road", "city": "Paris",
        "region": null, "postcode": "75001", "country": "FR", "phone": "+33 1 23 45 67 89"})
}

/// Another street, and the rest as at home.
fn at(street: &str) -> Value {
    let mut address = home();
    address["street"] = json!(street);
    address
}

async fn customer(shop: &Shop, name: &str) -> String {
    session(shop.register(&format!("{name}@example.com")).await)
}

async fn add(shop: &Shop, who: &str, street: &str, usual: bool) -> String {
    let body = json!({"address": at(street), "usual": usual});
    let answer = shop
        .send(Some(who), "POST", "customer/addresses", body)
        .await;
    assert_eq!(
        (answer.0, &answer.1["version"]),
        (200, &json!("1")),
        "{answer:?}"
    );
    answer.1["id"].as_str().unwrap().to_owned()
}

/// Such as `1 Long Road *, 2 Short Road`, with a star for the usual one.
async fn list(shop: &Shop, who: &str) -> String {
    let (status, answer) = shop
        .send(Some(who), "GET", "customer/addresses", Value::Null)
        .await;
    assert_eq!(status, 200, "{answer}");
    let all = answer["addresses"].as_array().unwrap().iter();
    let all = all.map(|one| {
        let star = if one["usual"] == true { " *" } else { "" };
        format!("{}{star}", one["address"]["street"].as_str().unwrap())
    });
    all.collect::<Vec<_>>().join(", ")
}

#[sqlx::test(migrations = false)]
async fn a_customer_saves_and_chooses_addresses(db: PgPool) {
    let shop = shop(&db).await;
    let anna = customer(&shop, "anna").await;
    assert_eq!(list(&shop, &anna).await, "");
    let first = add(&shop, &anna, "1 Long Road", false).await;
    let second = add(&shop, &anna, "2 Short Road", false).await;
    assert_eq!(list(&shop, &anna).await, "1 Long Road *, 2 Short Road");
    let third = add(&shop, &anna, "3 New Road", true).await;
    assert_eq!(
        list(&shop, &anna).await,
        "3 New Road *, 1 Long Road, 2 Short Road"
    );
    let send = async |method, id: &str, body| {
        let address = format!("customer/addresses/{id}");
        shop.send(Some(&anna), method, &address, body).await
    };

    let usual = json!({"version": "1", "address": at("2 Short Road"), "usual": true});
    let saved = send("PUT", &second, usual.clone()).await;
    assert_eq!(saved, (200, json!({"id": second, "version": "2"})));
    assert_eq!(
        list(&shop, &anna).await,
        "2 Short Road *, 1 Long Road, 3 New Road"
    );
    assert_eq!(send("PUT", &second, usual).await.0, 409);
    // To say false takes nothing away, and the same again changes nothing.
    let same = json!({"version": "2", "address": at(" 2 Short Road "), "usual": false});
    assert_eq!(send("PUT", &second, same).await.1["version"], "2");

    assert_eq!(send("DELETE", &second, json!({})).await.0, 200);
    assert_eq!(list(&shop, &anna).await, "1 Long Road *, 3 New Road");
    assert_eq!(send("DELETE", &second, json!({})).await.0, 404);
    assert_eq!(send("DELETE", &third, json!({})).await.0, 200);
    assert_eq!(send("DELETE", &first, json!({})).await.0, 200);
    assert_eq!(list(&shop, &anna).await, "");
    let log = "SELECT concat_ws(' ', record_id, action) FROM kernel.change
         WHERE kind = 'customer.address' ORDER BY id";
    let expected = [
        "1 created",
        "2 created",
        "1 edited",
        "3 created",
        "3 edited",
        "2 edited",
        "2 deleted",
        "1 edited",
        "3 deleted",
        "1 deleted",
    ];
    assert_eq!(shop.texts(log).await, expected);
}

#[sqlx::test(migrations = false)]
async fn an_address_has_the_form_of_an_order(db: PgPool) {
    let shop = shop(&db).await;
    let anna = customer(&shop, "anna").await;
    for (field, value, expected) in [
        ("name", json!(" "), "address.name required"),
        ("street", json!(""), "address.street required"),
        ("city", json!(""), "address.city required"),
        ("city", json!("x".repeat(201)), "address.city invalid"),
        ("street", json!("1 Long\nRoad"), "address.street invalid"),
        ("phone", json!("1".repeat(51)), "address.phone invalid"),
        ("postcode", json!("75001!"), "address.postcode invalid"),
        ("country", json!("XX"), "address.country unknown"),
        ("country", json!("fr"), "address.country unknown"),
    ] {
        let mut address = home();
        address[field] = value;
        let body = json!({"address": address});
        let answer = shop
            .send(Some(&anna), "POST", "customer/addresses", body)
            .await;
        assert_eq!(mistake(&answer), expected);
    }
    assert_eq!(list(&shop, &anna).await, "");
    let body = json!({"address": home()});
    shop.send(Some(&anna), "POST", "customer/addresses", body)
        .await;
    let (_, all) = shop
        .send(Some(&anna), "GET", "customer/addresses", Value::Null)
        .await;
    let expected = json!([{"id": "1", "version": "1", "usual": true, "address": home()}]);
    assert_eq!(all["addresses"], expected);
}

/// The key of an app that may see customers.
async fn staff(shop: &Shop) -> String {
    let name = "Staff".to_owned();
    let app = AddApp { name: name.clone() };
    let caller = shop.database.execute(&TEST, &app).await.unwrap();
    let permissions = vec!["customer.view".to_owned()];
    let role = AddRole { name, permissions };
    let role = shop.database.execute(&TEST, &role).await.unwrap();
    shop.database
        .execute(&TEST, &GiveRole { caller, role })
        .await
        .unwrap();
    let create = CreateKey { caller, days: None };
    let key = shop.database.execute(&TEST, &create).await.unwrap();
    key.reveal().to_owned()
}

#[sqlx::test(migrations = false)]
async fn nobody_else_has_the_address(db: PgPool) {
    let shop = shop(&db).await;
    let anna = customer(&shop, "anna").await;
    let ben = customer(&shop, "ben").await;
    add(&shop, &anna, "1 Long Road", false).await;
    assert_eq!(list(&shop, &ben).await, "");
    let edit = json!({"version": "1", "address": at("Of Ben")});
    let one = "customer/addresses/1";
    assert_eq!(shop.send(Some(&ben), "PUT", one, edit.clone()).await.0, 404);
    assert_eq!(shop.send(Some(&ben), "DELETE", one, json!({})).await.0, 404);
    let all = "customer/addresses";
    assert_eq!(shop.send(None, "GET", all, Value::Null).await.0, 401);
    assert_eq!(
        shop.send(None, "POST", all, json!({"address": home()}))
            .await
            .0,
        401
    );
    assert_eq!(shop.send(None, "PUT", one, edit).await.0, 401);
    let key = staff(&shop).await;
    let read = async |who: &str, id: i64| {
        let address = format!("admin/customer/accounts/{id}/addresses");
        shop.send(Some(who), "GET", &address, Value::Null).await
    };
    assert_eq!(
        read(&key, 1).await.1["addresses"][0]["address"],
        at("1 Long Road")
    );
    assert_eq!(read(&key, 2).await.1, json!({"addresses": []}));
    assert_eq!(read(&key, 9).await.0, 404);
    assert_eq!(read(&ben, 1).await.0, 403);
    let one = async |who: &str, id: i64| {
        let address = format!("admin/customer/accounts/{id}");
        shop.send(Some(who), "GET", &address, Value::Null).await
    };
    let all = shop
        .send(Some(&key), "GET", "admin/customer/accounts", Value::Null)
        .await;
    assert_eq!(one(&key, 2).await, (200, all.1["items"][1].clone()));
    assert_eq!(one(&key, 9).await.0, 404);
    assert_eq!(one(&ben, 2).await.0, 403);
    assert_eq!(list(&shop, &anna).await, "1 Long Road *");
    // The change log and the audit record name only the ID.
    let sql = "SELECT count(*) FROM audit.entry a WHERE a::text LIKE '%Long Road%'";
    assert_eq!(shop.number(sql).await, 0);
}

/// SC-001.
#[sqlx::test(migrations = false)]
async fn many_at_once(db: PgPool) {
    let shop = shop(&db).await;
    let anna = customer(&shop, "anna").await;
    let mut work = tokio::task::JoinSet::new();
    let shop = std::sync::Arc::new(shop);
    for n in 0..60 {
        let (shop, anna) = (std::sync::Arc::clone(&shop), anna.clone());
        work.spawn(async move {
            let body = json!({"address": at(&format!("{n} Road")), "usual": n % 2 == 0});
            shop.send(Some(&anna), "POST", "customer/addresses", body)
                .await
        });
    }
    let answers = work.join_all().await;
    let saved = answers.iter().filter(|answer| answer.0 == 200).count();
    assert_eq!(saved, 50);
    for answer in answers.iter().filter(|answer| answer.0 != 200) {
        assert_eq!(mistake(answer), "address too_many");
    }
    let usual = "SELECT count(*) FROM customer.address WHERE usual";
    assert_eq!(shop.number(usual).await, 1);
}
