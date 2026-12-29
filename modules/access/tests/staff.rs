//! Managing staff and roles over HTTP. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use access::api::{AddAgent, AddStaff, CreateKey, GiveRole};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, OWNER, PASSWORD, Shop, TEST, problem, session, shop};

/// SC-001: with requests alone.
#[sqlx::test(migrations = false)]
async fn an_owner_adds_somebody_for_coupon_codes(db: PgPool) {
    let shop = shop(&db).await;
    let owner = shop.owner().await;
    let market = json!({"code": "eu", "name": "Europe", "currency": "EUR", "countries": ["FR"]});
    let market = shop.send(Some(&owner), "POST", "admin/catalog/markets", market);
    let (status, market) = market.await;
    assert_eq!(status, 200, "{market}");

    let (_, all) = shop.ask(&owner, "GET", "permissions", Value::Null).await;
    let all = all["items"].as_array().unwrap();
    let mut names: Vec<_> = all
        .iter()
        .map(|one| one["name"].as_str().unwrap())
        .collect();
    names.retain(|name| name.starts_with("promotion."));
    assert_eq!(names, ["promotion.edit", "promotion.view"]);
    assert!(all.iter().all(|one| one["description"] != ""));
    let role = json!({"name": "Marketing", "permissions": names});
    let (_, role) = shop.ask(&owner, "POST", "roles", role).await;
    let anna = json!({"name": "Anna", "email": ANNA, "roles": [role]});
    let (status, anna) = shop.ask(&owner, "POST", "staff", anna).await;
    assert_eq!(status, 200, "{anna}");
    shop.worker.run_waiting_jobs().await;
    let mail = shop.mails().last().unwrap().clone();
    assert_eq!(mail.email, ANNA);
    let signed_in = session(shop.choose(&mail.code, PASSWORD).await);

    let send = async |method, address, body| {
        let sent = shop.send(Some(&signed_in), method, address, body);
        sent.await
    };
    let sale = json!({"market": "1", "needs_code": true, "name": "Sale", "percent": "10"});
    let (status, sale) = send("POST", "admin/promotion/promotions", sale).await;
    assert_eq!(status, 200, "{sale}");
    let coupons = "admin/promotion/promotions/1/coupons";
    let codes = json!({"codes": ["SALE10"]});
    assert_eq!(send("POST", coupons, codes).await.0, 200);
    let market = json!({"code": "us", "name": "US", "currency": "USD", "countries": ["US"]});
    for (method, address, body, needs) in [
        ("POST", "admin/catalog/markets", market, "catalog."),
        ("GET", "admin/access/staff", Value::Null, "access.manage"),
    ] {
        let (status, answer) = send(method, address, body).await;
        assert_eq!(status, 403);
        assert!(answer.to_string().contains(needs), "{answer}");
    }

    // The website of the staff can hide the rest.
    let (_, me) = send("GET", "admin/access/me", Value::Null).await;
    assert_eq!(
        me,
        json!({"staff": anna, "name": "Anna", "email": ANNA, "owner": false,
            "roles": [{"id": role, "name": "Marketing"}], "permissions": names})
    );
    let (_, me) = shop.ask(&owner, "GET", "me", Value::Null).await;
    assert_eq!(me["owner"], json!(true));
    assert_eq!(me["permissions"].as_array().unwrap().len(), all.len());
}

#[sqlx::test(migrations = false)]
async fn roles_change_from_the_next_request(db: PgPool) {
    let shop = shop(&db).await;
    let owner = shop.owner().await;
    let (anna, signed_in) = shop.colleague(ANNA, &[]).await;
    let roles = async || shop.ask(&signed_in, "GET", "roles", Value::Null).await.0;
    assert_eq!(roles().await, 403);
    let new = json!({"name": "Boss", "permissions": ["access.manage"]});
    let (_, role) = shop.ask(&owner, "POST", "roles", new).await;
    let role = role.as_str().unwrap();
    let place = format!("staff/{anna}/roles/{role}");
    assert_eq!(shop.ask(&owner, "PUT", &place, json!({})).await.0, 200);
    assert_eq!(roles().await, 200);
    let edit = json!({"version": "1", "name": "Nothing", "permissions": []});
    let address = format!("roles/{role}");
    assert_eq!(shop.ask(&owner, "PUT", &address, edit.clone()).await.0, 200);
    assert_eq!(roles().await, 403);
    assert_eq!(shop.ask(&owner, "PUT", &address, edit).await.0, 409);
    let (_, list) = shop.ask(&owner, "GET", "roles", Value::Null).await;
    assert_eq!(list["items"][0]["owner"], json!(true));
    let expected =
        json!({"id": role, "version": "2", "name": "Nothing", "owner": false, "permissions": []});
    assert_eq!(list["items"][1], expected);
    let (_, list) = shop.ask(&owner, "GET", "staff", Value::Null).await;
    let expected = json!({"id": anna.to_string(), "name": "Colleague", "email": ANNA, "active": true,
        "has_password": true, "roles": [{"id": role, "name": "Nothing"}]});
    assert_eq!(list["items"][1], expected);
    assert_eq!(shop.ask(&owner, "DELETE", &place, json!({})).await.0, 200);
    assert_eq!(shop.ask(&owner, "DELETE", &address, json!({})).await.0, 200);
    let (_, list) = shop.ask(&owner, "GET", "roles?limit=1", Value::Null).await;
    assert_eq!(
        (&list["items"][0]["id"], &list["next"]),
        (&json!("1"), &Value::Null)
    );
}

/// Tries everything that would let `who` act as `target` or change them.
async fn tries(shop: &Shop, who: &str, target: i64) -> Vec<u16> {
    let mut found = Vec::new();
    for (method, end, body) in [
        ("PATCH", "", json!({"email": "mine@example.com"})),
        ("POST", "/invitation", json!({})),
        ("POST", "/switch-on", json!({})),
    ] {
        let address = format!("staff/{target}{end}");
        found.push(shop.ask(who, method, &address, body).await.0);
    }
    found
}

#[sqlx::test(migrations = false)]
async fn a_manager_cannot_take_over_somebody_who_may_do_more(db: PgPool) {
    let shop = shop(&db).await;
    let manager = shop
        .role("Manager", &["access.manage", "promotion.view"])
        .await;
    let more = shop.role("More", &["promotion.edit"]).await;
    let less = shop.role("Less", &["promotion.view"]).await;
    let (_, who) = shop.colleague("max@example.com", &[manager]).await;
    let (above, _) = shop.colleague("above@example.com", &[more]).await;
    let (below, _) = shop.colleague("below@example.com", &[less]).await;
    let mails = shop.mails().len();
    for target in [1, above] {
        assert_eq!(tries(&shop, &who, target).await, [403, 403, 403]);
    }
    // Only an owner changes an owner, in any way.
    for (method, end, body) in [
        ("PATCH", "", json!({"name": "Mine"})),
        ("POST", "/switch-off", json!({})),
        ("PUT", "/roles/2", json!({})),
        ("DELETE", "/roles/1", json!({})),
    ] {
        let answer = shop.ask(&who, method, &format!("staff/1{end}"), body).await;
        assert_eq!(answer.0, 403, "{method} {end}");
        assert!(answer.1.to_string().contains("owner"), "{}", answer.1);
    }
    shop.worker.run_waiting_jobs().await;
    assert_eq!(shop.mails().len(), mails);
    let sql = "SELECT count(*) FROM access.login WHERE email = 'mine@example.com'";
    assert_eq!(shop.number(sql).await, 0);

    // Nor can they get there with a new staff member or a role.
    let new =
        |role: i64| json!({"name": "Eve", "email": "eve@example.com", "roles": [role.to_string()]});
    for role in [1, more] {
        assert_eq!(shop.ask(&who, "POST", "staff", new(role)).await.0, 403);
    }
    let role = json!({"name": "Mine", "permissions": ["promotion.edit"]});
    assert_eq!(shop.ask(&who, "POST", "roles", role).await.0, 403);
    let sql = "SELECT count(*) FROM access.caller WHERE name = 'Eve'";
    assert_eq!(shop.number(sql).await, 0);

    // The one below has a password already, so an invitation makes no sense.
    assert_eq!(tries(&shop, &who, below).await, [200, 409, 200]);
    assert_eq!(shop.ask(&who, "POST", "staff", new(less)).await.0, 200);
}

/// An open code went to the old address.
#[sqlx::test(migrations = false)]
async fn a_new_address_ends_the_open_codes(db: PgPool) {
    let shop = shop(&db).await;
    let (anna, _) = shop.colleague(ANNA, &[]).await;
    let owner = shop.owner().await;
    let code = shop.reset(ANNA).await;
    let edit = json!({"email": "Anna.New@example.com"});
    let address = format!("staff/{anna}");
    assert_eq!(shop.ask(&owner, "PATCH", &address, edit).await.0, 200);
    assert_eq!(shop.choose(&code, PASSWORD).await.0, 422);
    assert_eq!(shop.sign_in(ANNA, PASSWORD).await.0, 422);
    session(shop.sign_in("anna.new@example.com", PASSWORD).await);
}

#[sqlx::test(migrations = false)]
async fn staff_from_before_get_an_address(db: PgPool) {
    let shop = shop(&db).await;
    let owner = shop.owner().await;
    let name = "Bo".to_owned();
    let bo = shop.database.execute(&TEST, &AddStaff { name }).await;
    let bo = bo.unwrap();
    let invite = format!("staff/{bo}/invitation");
    let without = shop.ask(&owner, "POST", &invite, json!({})).await;
    assert_eq!(
        problem(&without),
        ("email".to_owned(), "required".to_owned())
    );
    let edit = json!({"email": "bo@example.com"});
    let address = format!("staff/{bo}");
    assert_eq!(shop.ask(&owner, "PATCH", &address, edit).await.0, 200);
    let mut codes = Vec::new();
    for _ in 0..2 {
        assert_eq!(shop.ask(&owner, "POST", &invite, json!({})).await.0, 200);
        shop.worker.run_waiting_jobs().await;
        codes.push(shop.last_code());
    }
    // Only the newest invitation works.
    assert_eq!(shop.choose(&codes[0], PASSWORD).await.0, 422);
    session(shop.choose(&codes[1], PASSWORD).await);
}

#[sqlx::test(migrations = false)]
async fn an_address_belongs_to_one_staff_member(db: PgPool) {
    let shop = shop(&db).await;
    let owner = shop.owner().await;
    let new = json!({"name": "Anna", "email": ANNA});
    let (one, two) = tokio::join!(
        shop.ask(&owner, "POST", "staff", new.clone()),
        shop.ask(&owner, "POST", "staff", new),
    );
    let (good, bad) = if one.0 == 200 { (one, two) } else { (two, one) };
    assert_eq!(good.0, 200);
    assert_eq!(problem(&bad), ("email".to_owned(), "taken".to_owned()));
    let sql = "SELECT count(*) FROM access.caller WHERE name = 'Anna'";
    assert_eq!(shop.number(sql).await, 1);
    let edit = json!({"email": "OLGA@example.com"});
    let edit = shop.ask(&owner, "PATCH", "staff/2", edit).await;
    assert_eq!(problem(&edit).1, "taken");
    for wrong in [
        "",
        "anna",
        "a@b",
        "a b@example.com",
        "a@example.com\nBcc: b@example.com",
        "a@@example.com",
    ] {
        let new = json!({"name": "Anna", "email": wrong});
        let answer = shop.ask(&owner, "POST", "staff", new).await;
        assert_eq!(problem(&answer).0, "email", "{wrong}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_last_owner_stays(db: PgPool) {
    let shop = shop(&db).await;
    let owner = shop.owner().await;
    for (method, address) in [
        ("POST", "staff/1/switch-off"),
        ("DELETE", "staff/1/roles/1"),
    ] {
        assert_eq!(shop.ask(&owner, method, address, json!({})).await.0, 409);
    }
    assert_eq!(shop.ask(&owner, "GET", "me", Value::Null).await.0, 200);
}

/// An agent works for the owner and has the permission, but manages no access. An app has no sign-in.
#[sqlx::test(migrations = false)]
async fn agents_and_apps_are_no_staff(db: PgPool) {
    let shop = shop(&db).await;
    let role = shop.role("Boss", &["access.manage"]).await;
    let add = AddAgent {
        name: "Helper".to_owned(),
        works_for: 1,
        days: 9,
    };
    let caller = shop.database.execute(&TEST, &add).await.unwrap();
    let give = GiveRole { caller, role };
    shop.database.execute(&TEST, &give).await.unwrap();
    let create = CreateKey { caller, days: None };
    let agent = shop.database.execute(&TEST, &create).await.unwrap();
    let new = json!({"name": "Eve", "email": "eve@example.com"});
    let agent = agent.reveal();
    assert_eq!(shop.ask(agent, "GET", "staff", Value::Null).await.0, 200);
    assert_eq!(shop.ask(agent, "POST", "staff", new.clone()).await.0, 403);
    let edit = json!({"email": "eve@example.com"});
    assert_eq!(
        shop.ask(agent, "PATCH", "staff/1", edit.clone()).await.0,
        403
    );
    let app = shop.key(role).await;
    assert_eq!(shop.ask(&app, "GET", "me", Value::Null).await.0, 401);
    assert_eq!(shop.ask(&app, "POST", "staff", new).await.0, 200);
    // An address for an agent or app would let it sign in.
    let owner = shop.owner().await;
    let address = format!("staff/{caller}");
    assert_eq!(shop.ask(&owner, "PATCH", &address, edit).await.0, 404);
    assert_eq!(shop.sign_in(OWNER, PASSWORD).await.0, 200);
}
