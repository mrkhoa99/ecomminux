//! Groups of customers. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use customer::api::{AddGroup, DeleteGroup, GENERAL, SetGroup, group_of};
use ecomminux_kernel::command::Version;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, TEST, session, shop};
use tokio::task::JoinSet;

/// The key of an app with these permissions.
async fn key(shop: &Shop, permissions: &[&str]) -> String {
    let name = format!("App {}", permissions.join(" "));
    let app = AddApp { name: name.clone() };
    let caller = shop.database.execute(&TEST, &app).await.unwrap();
    let permissions = permissions.iter().map(|&one| one.to_owned()).collect();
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

/// A shop with three customers, and the key of staff who may do everything here.
async fn start(db: &PgPool) -> (Shop, String) {
    let shop = shop(db).await;
    for name in ["anna", "ben", "eva"] {
        let answer = shop.register(&format!("{name}@example.com")).await;
        assert_eq!(answer.0, 200, "{answer:?}");
    }
    let staff = key(&shop, &["customer.view", "customer.edit"]).await;
    (shop, staff)
}

async fn add(shop: &Shop, staff: &str, code: &str) -> Value {
    let body = json!({"code": code, "name": code.to_uppercase()});
    let (status, group) = shop
        .send(Some(staff), "POST", "admin/customer/groups", body)
        .await;
    assert_eq!(status, 200, "{group}");
    group
}

/// The IDs of the customers in a list.
async fn ids(shop: &Shop, staff: &str, search: &str) -> Value {
    let address = format!("admin/customer/accounts{search}");
    let (status, list) = shop.send(Some(staff), "GET", &address, Value::Null).await;
    assert_eq!(status, 200, "{list}");
    let ids = list["items"].as_array().unwrap().iter();
    ids.map(|one| one["id"].clone()).collect()
}

#[sqlx::test(migrations = false)]
async fn staff_add_rename_and_delete_a_group(db: PgPool) {
    let (shop, staff) = start(&db).await;
    let group = add(&shop, &staff, "resellers").await;
    let staff = Some(&*staff);
    assert_eq!(group, json!({"id": "5", "version": "1"}));
    for (body, field) in [
        (json!({"code": "wholesale", "name": "Again"}), "code"),
        (json!({"code": "Whole Sale", "name": "x"}), "code"),
        (json!({"code": "1st", "name": "x"}), "code"),
        (json!({"code": "x".repeat(41), "name": "x"}), "code"),
        (json!({"code": "other", "name": " "}), "name"),
        (json!({"code": "other", "name": "x".repeat(101)}), "name"),
    ] {
        let (status, answer) = shop
            .send(staff, "POST", "admin/customer/groups", body)
            .await;
        assert_eq!(
            (status, &answer["problems"][0]["field"]),
            (422, &json!(field))
        );
    }
    let rename = json!({"version": "1", "name": " Other shops "});
    let first = shop
        .send(staff, "PUT", "admin/customer/groups/5", rename.clone())
        .await;
    assert_eq!(first, (200, json!({"id": "5", "version": "2"})));
    assert_eq!(
        shop.send(staff, "PUT", "admin/customer/groups/5", rename)
            .await
            .0,
        409
    );
    let same = json!({"version": "2", "name": "Other shops"});
    let same = shop
        .send(staff, "PUT", "admin/customer/groups/5", same)
        .await;
    assert_eq!(same.1["version"], "2");
    let list = shop
        .send(staff, "GET", "admin/customer/groups", Value::Null)
        .await
        .1;
    let expected = json!([
        {"id": "1", "version": "1", "code": "general", "name": "General"},
        {"id": "2", "version": "1", "code": "wholesale", "name": "Wholesale"},
        {"id": "3", "version": "1", "code": "retailer", "name": "Retailer"},
        {"id": "4", "version": "1", "code": "vip", "name": "VIP"},
        {"id": "5", "version": "2", "code": "resellers", "name": "Other shops"},
    ]);
    assert_eq!(list["items"], expected);
    let old = shop
        .send(
            staff,
            "DELETE",
            "admin/customer/groups/5",
            json!({"version": "1"}),
        )
        .await;
    assert_eq!(old.0, 409);
    let delete = json!({"version": "2"});
    assert_eq!(
        shop.send(staff, "DELETE", "admin/customer/groups/5", delete.clone())
            .await
            .0,
        200
    );
    assert_eq!(
        shop.send(staff, "DELETE", "admin/customer/groups/5", delete)
            .await
            .0,
        404
    );
    // The groups from the beginning are like any other, but not the first one, also when it is empty.
    let version = json!({"version": "1"});
    let vip = shop
        .send(staff, "DELETE", "admin/customer/groups/4", version.clone())
        .await;
    assert_eq!(vip.0, 200);
    shop.sql("UPDATE customer.account SET group_id = 2").await;
    let general = shop
        .send(staff, "DELETE", "admin/customer/groups/1", version)
        .await;
    assert_eq!(general.0, 409);
    let rename = json!({"version": "1", "name": "Shoppers"});
    let general = shop
        .send(staff, "PUT", "admin/customer/groups/1", rename)
        .await;
    assert_eq!(general.0, 200);
    let sql = "SELECT count(*) FROM kernel.change WHERE kind = 'customer.customer_group'";
    assert_eq!(shop.number(sql).await, 5);
}

#[sqlx::test(migrations = false)]
async fn staff_find_customers_and_move_them(db: PgPool) {
    let (shop, staff) = start(&db).await;
    let put = async |group: &str, customers: Value| {
        let body = json!({"group": group, "customers": customers});
        shop.send(Some(&staff), "PUT", "admin/customer/group-members", body)
            .await
    };
    let group = async |customer| group_of(&db, customer).await.unwrap();
    assert_eq!((group(1).await, group(9).await), (Some(GENERAL), None));
    assert_eq!(ids(&shop, &staff, "?group=1").await, json!(["1", "2", "3"]));
    assert_eq!(
        put("2", json!(["1", "2", "2"])).await,
        (200, json!({"changed": 2}))
    );
    assert_eq!(
        put("2", json!(["1", "3"])).await,
        (200, json!({"changed": 1}))
    );
    assert_eq!(put("3", json!(["2"])).await, (200, json!({"changed": 1})));
    assert_eq!(put("3", json!(["2"])).await, (200, json!({"changed": 0})));
    assert_eq!(ids(&shop, &staff, "").await, json!(["1", "2", "3"]));
    assert_eq!(ids(&shop, &staff, "?group=1").await, json!([]));
    assert_eq!(ids(&shop, &staff, "?group=2").await, json!(["1", "3"]));
    assert_eq!(ids(&shop, &staff, "?group=3").await, json!(["2"]));
    assert_eq!(
        ids(&shop, &staff, "?email=Ben@example.com").await,
        json!(["2"])
    );
    assert_eq!(
        ids(&shop, &staff, "?email=ben@example.com&group=2").await,
        json!([])
    );
    assert_eq!(ids(&shop, &staff, "?email=ben").await, json!([]));
    let (_, page) = shop
        .send(
            Some(&staff),
            "GET",
            "admin/customer/accounts?limit=2",
            Value::Null,
        )
        .await;
    let next = format!("?limit=2&after={}", page["next"].as_str().unwrap());
    assert_eq!(ids(&shop, &staff, &next).await, json!(["3"]));
    // One that does not exist: nothing is saved.
    for (group, customers, field) in [
        ("2", json!(["2", "9"]), "customers"),
        ("9", json!(["2"]), "group"),
        ("2", json!([]), "customers"),
        ("2", json!(vec!["2"; 1001]), "customers"),
    ] {
        let (status, answer) = put(group, customers).await;
        assert_eq!(
            (status, &answer["problems"][0]["field"]),
            (422, &json!(field))
        );
    }
    assert_eq!((group(1).await, group(2).await), (Some(2), Some(3)));
    let delete = json!({"version": "1"});
    let full = shop
        .send(
            Some(&staff),
            "DELETE",
            "admin/customer/groups/3",
            delete.clone(),
        )
        .await;
    assert_eq!(full.0, 409);
    assert_eq!(put("1", json!(["2"])).await, (200, json!({"changed": 1})));
    assert_eq!(group(2).await, Some(GENERAL));
    let empty = shop
        .send(Some(&staff), "DELETE", "admin/customer/groups/3", delete)
        .await;
    assert_eq!(empty.0, 200);
    let sql = "SELECT count(*) FROM kernel.change WHERE action = 'group_changed'";
    assert_eq!(shop.number(sql).await, 5);
}

#[sqlx::test(migrations = false)]
async fn only_staff_see_customers_and_groups(db: PgPool) {
    let (shop, staff) = start(&db).await;
    let rename = json!({"version": "1", "name": "Pays late"});
    let rename = shop
        .send(Some(&staff), "PUT", "admin/customer/groups/1", rename)
        .await;
    assert_eq!(rename.0, 200);
    let viewer = key(&shop, &["customer.view"]).await;
    let customer = session(shop.sign_in("anna@example.com", support::PASSWORD).await);
    let body = json!({"group": "1", "customers": ["1"]});
    for who in [&viewer, &customer] {
        let put = shop
            .send(
                Some(who),
                "PUT",
                "admin/customer/group-members",
                body.clone(),
            )
            .await;
        assert_eq!(put.0, 403);
        let new = json!({"code": "a", "name": "a"});
        assert_eq!(
            shop.send(Some(who), "POST", "admin/customer/groups", new)
                .await
                .0,
            403
        );
    }
    let put = shop
        .send(Some(&staff), "PUT", "admin/customer/group-members", body)
        .await;
    assert_eq!(put.0, 200);
    for address in ["admin/customer/accounts", "admin/customer/groups"] {
        assert_eq!(
            shop.send(Some(&viewer), "GET", address, Value::Null)
                .await
                .0,
            200
        );
        assert_eq!(
            shop.send(Some(&customer), "GET", address, Value::Null)
                .await
                .0,
            403
        );
        assert!(shop.send(None, "GET", address, Value::Null).await.0 >= 401);
    }
    let me = shop.me(&customer).await.1;
    assert!(
        me.get("group").is_none() && !me.to_string().contains("Pays"),
        "{me}"
    );
    let shown = shop
        .send(Some(&viewer), "GET", "admin/customer/accounts", Value::Null)
        .await
        .1;
    let anna = shown["items"][0].as_object().unwrap();
    let fields: Vec<_> = anna.keys().map(String::as_str).collect();
    assert_eq!(fields, ["created_at", "email", "group", "id", "name"]);
}

/// Otherwise it would see the old group, and say that there is nothing to change.
#[sqlx::test(migrations = false)]
async fn a_move_waits_for_the_one_before(db: PgPool) {
    let (shop, _) = start(&db).await;
    let mut other = db.begin().await.unwrap();
    let sql = "UPDATE customer.account SET group_id = 2 WHERE id = 1";
    sqlx::query(sql).execute(&mut *other).await.unwrap();
    let put = SetGroup {
        group: GENERAL,
        customers: vec![1],
    };
    let shop = Arc::new(shop);
    let copy = Arc::clone(&shop);
    let work = tokio::spawn(async move { copy.database.execute(&TEST, &put).await });
    let waiting = "SELECT count(*) FROM pg_stat_activity
         WHERE datname = current_database() AND wait_event_type = 'Lock'";
    let begin = Instant::now();
    while shop.number(waiting).await == 0 && !work.is_finished() {
        assert!(
            begin.elapsed() < Duration::from_secs(10),
            "it does not wait"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    other.commit().await.unwrap();
    assert_eq!(work.await.unwrap().unwrap().changed, 1);
    assert_eq!(group_of(&db, 1).await.unwrap(), Some(GENERAL));
}

/// Each round has a group. Some put customers in it, and one deletes it at the same time.
#[sqlx::test(migrations = false)]
async fn nobody_is_in_a_group_that_is_gone(db: PgPool) {
    let (shop, _) = start(&db).await;
    let shop = Arc::new(shop);
    let mut deleted = 0;
    for round in 0..30 {
        let new = AddGroup {
            code: format!("g{round}"),
            name: "x".to_owned(),
        };
        let group = shop.database.execute(&TEST, &new).await.unwrap().id;
        let mut work = JoinSet::new();
        for customers in [vec![1, 2, 3], vec![3, 2, 1], vec![2]] {
            let shop = Arc::clone(&shop);
            let put = SetGroup { group, customers };
            work.spawn(async move {
                let result = shop.database.execute(&TEST, &put).await;
                result.map(|_| ()).map_err(|error| error.kind())
            });
        }
        let copy = Arc::clone(&shop);
        let delete = DeleteGroup {
            id: group,
            version: Version::new(1),
        };
        let delete = async move { copy.database.execute(&TEST, &delete).await };
        let delete = tokio::spawn(delete);
        for result in work.join_all().await {
            assert!(
                matches!(result, Ok(()) | Err("invalid_input")),
                "{result:?}"
            );
        }
        match delete.await.unwrap() {
            Ok(()) => deleted += 1,
            Err(error) => assert_eq!(error.kind(), "conflict"),
        }
        let gone = "SELECT count(*) FROM customer.account a WHERE NOT EXISTS (SELECT FROM customer.customer_group g WHERE g.id = a.group_id)";
        assert_eq!(shop.number(gone).await, 0);
    }
    println!("{deleted} of 30 groups were deleted first");
}

/// Measures SC-002. Run it with `cargo test -p customer --test groups -- --ignored --nocapture`.
#[sqlx::test(migrations = false)]
#[ignore = "a measurement"]
async fn a_page_of_a_million_customers(db: PgPool) {
    let (shop, staff) = start(&db).await;
    shop.sql(
        "INSERT INTO customer.account (email, name, password, group_id)
         SELECT n || '@example.org', 'Ben', 'x',
             CASE WHEN n > 999900 THEN 3 WHEN n % 3 = 0 THEN 2 ELSE 1 END
         FROM generate_series(1, 1000000) n",
    )
    .await;
    shop.sql("VACUUM ANALYZE customer.account").await;
    for search in [
        "",
        "?group=1",
        "?group=2",
        "?group=3",
        "?email=500000@example.org",
    ] {
        let mut times = Vec::new();
        for _ in 0..50 {
            let begin = Instant::now();
            ids(&shop, &staff, search).await;
            times.push(begin.elapsed());
        }
        times.sort();
        println!("{search:?}: {:?}, the slowest {:?}", times[25], times[49]);
        assert!(times[25] < Duration::from_millis(50), "SC-002");
    }
}
