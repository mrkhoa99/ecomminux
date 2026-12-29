//! Settings, as staff see them over HTTP and as modules read them. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::encryption::new_key;
use ecomminux_kernel::{Module, Registry};
use serde_json::{Value, json};
use setting::Settings;
use setting::api::{EncryptAgain, SetSecret, Setting};
use sqlx::postgres::PgPool;
use support::{
    BOTH, CHANNEL, GIFT, GIFT_KEY, GIVEN, LOGO, LOOK, MARKET, MOST, OPEN, SENDER, Shop, TEST,
    THE_GIVEN, UNLISTED, start, start_with_keys,
};
use tokio::task::JoinSet;

#[sqlx::test]
async fn staff_change_and_reset_every_kind(db: PgPool) {
    let shop = start(&db, BOTH).await;
    let values = async || {
        (
            OPEN.get(&shop.database, &[]).await.unwrap(),
            MOST.get(&shop.database, &[]).await.unwrap(),
            SENDER.get(&shop.database, &[]).await.unwrap(),
            LOOK.get(&shop.database, &[]).await.unwrap(),
        )
    };
    let default = (true, 5, String::new(), "light".to_owned());
    assert_eq!(values().await, default);
    let new = [
        ("open", "false"),
        ("most", "10"),
        ("sender", "a@b.com"),
        ("look", "dark"),
    ];
    let mut versions = Vec::new();
    for (name, value) in new {
        let name = format!("shop.{name}");
        versions.push((name.clone(), shop.set(&name, json!({"value": value})).await));
    }
    let changed = (false, 10, "a@b.com".to_owned(), "dark".to_owned());
    assert_eq!(values().await, changed);
    let most = shop.shown("shop.most").await;
    assert_eq!(
        (&most["form"], &most["default"]),
        (&json!("number"), &json!("5"))
    );
    assert_eq!(most["values"][0]["value"], "10");
    assert_eq!(
        shop.shown("shop.look").await["words"],
        json!(["light", "dark"])
    );
    for (name, version) in versions {
        let address = format!("/{name}");
        let reset = shop.send("DELETE", &address, json!({"version": version}));
        assert_eq!(reset.await.0, 200);
    }
    assert_eq!(values().await, default);
    let log: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM kernel.change WHERE kind = 'setting.value' ORDER BY id",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(log, [["created"; 4], ["reset"; 4]].concat());
}

#[sqlx::test]
async fn a_wrong_value_is_refused(db: PgPool) {
    let shop = start(&db, BOTH).await;
    let version = shop.set("shop.most", json!({"value": "3"})).await;
    let long = format!("@{}", "x".repeat(10_000));
    let wrong = [
        ("shop.open", "yes"),
        ("shop.most", "0"),
        ("shop.most", "11"),
        ("shop.most", "3.5"),
        ("shop.sender", "anna"),
        ("shop.sender", ""),
        ("shop.sender", &long),
        ("shop.look", "Dark"),
        ("shop.password", "x"),
    ];
    for (name, value) in wrong {
        let body = json!({"value": value, "version": version});
        let (status, answer) = shop.send("PUT", &format!("/{name}"), body).await;
        let problem = &answer["problems"][0];
        assert_eq!(
            (status, &problem["field"]),
            (422, &json!("value")),
            "{name} {value}"
        );
    }
    assert_eq!(shop.most().await, 3);
    let unknown = shop
        .send("PUT", "/shop.unknown", json!({"value": "x"}))
        .await;
    assert_eq!(unknown.0, 404);
}

#[sqlx::test]
async fn an_old_version_is_refused(db: PgPool) {
    let shop = Arc::new(start(&db, BOTH).await);
    let mut work = JoinSet::new();
    for number in 1..=8 {
        let shop = Arc::clone(&shop);
        let body = json!({"value": number.to_string()});
        work.spawn(async move { shop.send("PUT", "/shop.most", body).await.0 });
    }
    let mut answers = work.join_all().await;
    answers.sort_unstable();
    assert_eq!(answers, [&[200][..], &[409; 7]].concat());
    let first = shop.shown("shop.most").await["values"][0]["version"].clone();
    let second = shop
        .set("shop.most", json!({"value": "9", "version": first}))
        .await;
    let again = json!({"value": "8", "version": first});
    assert_eq!(shop.send("PUT", "/shop.most", again.clone()).await.0, 409);
    let reset = shop
        .send("DELETE", "/shop.most", json!({"version": first}))
        .await;
    assert_eq!(reset.0, 409);
    let reset = shop
        .send("DELETE", "/shop.most", json!({"version": second}))
        .await;
    assert_eq!(reset.0, 200);
    // A value that was reset and set again does not have an old version.
    let new = shop.set("shop.most", json!({"value": "2"})).await;
    assert!(json!(new) != first && new != second);
    assert_eq!(shop.send("PUT", "/shop.most", again).await.0, 409);
}

#[sqlx::test]
async fn the_nearest_place_counts(db: PgPool) {
    let shop = start(&db, BOTH).await;
    let own = async |place: Option<&str>, value: &str| {
        shop.set("shop.sender", json!({"place": place, "value": value}))
            .await
    };
    own(None, "shop@x").await;
    own(Some("shop.market:1"), "market@x").await;
    own(Some("shop.channel:1"), "channel@x").await;
    assert_eq!(shop.sender(&[(CHANNEL, 1), (MARKET, 1)]).await, "channel@x");
    assert_eq!(shop.sender(&[(CHANNEL, 2), (MARKET, 1)]).await, "market@x");
    assert_eq!(shop.sender(&[(CHANNEL, 3), (MARKET, 2)]).await, "shop@x");
    assert_eq!(shop.sender(&[]).await, "shop@x");
    let shown = shop.shown("shop.sender").await;
    let places: Vec<_> = shown["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| &v["place"])
        .collect();
    assert_eq!(
        json!(places),
        json!([null, "shop.channel:1", "shop.market:1"])
    );
    let wrong = [
        ("shop.sender", "shop.store:1"),
        ("shop.sender", "shop.channel:0"),
        ("shop.sender", "shop.channel"),
        ("shop.most", "shop.channel:1"),
    ];
    for (name, place) in wrong {
        let body = json!({"place": place, "value": "5@"});
        let (status, answer) = shop.send("PUT", &format!("/{name}"), body).await;
        assert_eq!(
            (status, &answer["problems"][0]["field"]),
            (422, &json!("place"))
        );
    }
}

#[sqlx::test]
async fn a_change_counts_at_once_on_another_copy(db: PgPool) {
    let one = start(&db, BOTH).await;
    let other = start(&db, BOTH).await;
    let mut version = Value::Null;
    for round in 0..1000 {
        let value = round % 10 + 1;
        let body = json!({"value": value.to_string(), "version": version});
        version = json!(one.set("shop.most", body).await);
        assert_eq!(other.most().await, value);
    }
}

#[sqlx::test]
async fn both_permissions_are_needed(db: PgPool) {
    let nobody = start(&db, &[]).await;
    assert_eq!(nobody.send("GET", "", Value::Null).await.0, 403);
    let reader = start(&db, &["setting.view"]).await;
    assert_eq!(reader.send("GET", "", Value::Null).await.0, 200);
    let change = reader
        .send("PUT", "/shop.most", json!({"value": "2"}))
        .await;
    assert_eq!(change.0, 403);
    let reset = reader
        .send("DELETE", "/shop.most", json!({"version": "1"}))
        .await;
    assert_eq!(reset.0, 403);
}

#[sqlx::test]
async fn a_value_that_does_not_fit_any_more_gives_the_next_one(db: PgPool) {
    let shop = start(&db, BOTH).await;
    let old = "INSERT INTO setting.value (name, place_kind, place_id, value) VALUES
         ('shop.most', NULL, NULL, 'many'), ('shop.sender', NULL, NULL, 'shop@x'),
         ('shop.sender', 'shop.channel', 1, 'wrong'), ('gone.setting', NULL, NULL, 'x'),
         ('shop.most', 'shop.channel', 1, '7')";
    sqlx::raw_sql(old).execute(&db).await.unwrap();
    assert_eq!(shop.most().await, 5);
    assert_eq!(shop.sender(&[(CHANNEL, 1)]).await, "shop@x");
    // A number was allowed for each channel once, and is not any more.
    let most = MOST.get(&shop.database, &[(CHANNEL, 1)]).await;
    assert_eq!(most.unwrap(), 5);
    // Staff see it, and can repair it.
    assert_eq!(shop.shown("shop.most").await["values"][0]["value"], "many");
    let unlisted = UNLISTED.get(&shop.database, &[]).await;
    assert_eq!(unlisted.unwrap_err().kind(), "internal");
}

#[sqlx::test]
async fn a_wrong_list_is_an_error_that_names_the_setting(db: PgPool) {
    const NO_AT: Setting<String> = Setting::text(
        "shop.reply",
        "Gets the answers",
        "anna",
        |text| text.contains('@'),
        "Enter an address",
    );
    let shop = start(&db, BOTH).await;
    for (list, name) in [
        (vec![OPEN.declared(), OPEN.declared()], "shop.open"),
        (vec![OPEN.declared(), NO_AT.declared()], "shop.reply"),
    ] {
        let modules: Vec<Box<dyn Module>> = vec![Box::new(Settings), Box::new(Shop(list))];
        let registry = Registry::new(modules).unwrap();
        let database = Database::new((*db.connect_options()).clone(), &registry);
        let error = OPEN.get(&database, &[]).await.unwrap_err();
        assert!(format!("{error:?}").contains(name), "{error:?}");
    }
    assert_eq!(OPEN.get(&shop.database, &[]).await, Ok(true));
}

#[sqlx::test]
async fn staff_save_a_secret_that_nobody_can_read(db: PgPool) {
    let shop = start_with_keys(&db, &new_key().unwrap()).await;
    assert_eq!(shop.password().await, Ok(None));
    assert_eq!(shop.shown("shop.password").await["source"], Value::Null);
    for empty in ["", "  "] {
        assert_eq!(shop.save_secret(json!({"value": empty})).await.0, 422);
    }
    let (status, first) = shop.save_secret(json!({"value": "one"})).await;
    assert_eq!(status, 200, "{first}");
    assert_eq!(shop.password().await, Ok(Some("one".to_owned())));
    let shown = shop.shown("shop.password").await;
    assert_eq!(shown["source"], "database");
    let value = &shown["values"][0];
    assert_eq!(
        (&value["value"], &value["version"]),
        (&Value::Null, &first["version"])
    );
    // Somebody who has not seen the first one cannot replace it.
    assert_eq!(shop.save_secret(json!({"value": "two"})).await.0, 409);
    let second = json!({"value": "two", "version": first["version"]});
    let (status, second) = shop.save_secret(second).await;
    assert_eq!(status, 200, "{second}");
    assert_eq!(shop.password().await, Ok(Some("two".to_owned())));
    let reset = json!({"version": second["version"]});
    assert_eq!(shop.send("DELETE", "/shop.password", reset).await.0, 200);
    assert_eq!(shop.password().await, Ok(None));
}

#[sqlx::test]
async fn each_channel_can_have_its_own_secret(db: PgPool) {
    let (old, new) = (new_key().unwrap(), new_key().unwrap());
    let shop = start_with_keys(&db, &old).await;
    let save = async |place: Option<&str>, value: &str| {
        let (status, answer) = shop
            .save_secret(json!({"place": place, "value": value}))
            .await;
        assert_eq!(status, 200, "{answer}");
        answer["version"].clone()
    };
    let one = [(CHANNEL, 1), (MARKET, 1)];
    save(Some("shop.market:1"), "market").await;
    assert_eq!(
        shop.password_for(&[(CHANNEL, 9), (MARKET, 9)]).await,
        Ok(None)
    );
    save(None, "shop").await;
    let version = save(Some("shop.channel:01"), "channel").await;
    let check = async |shop: &support::Client| {
        for (places, expected) in [
            (one, "channel"),
            ([(CHANNEL, 2), (MARKET, 1)], "market"),
            ([(CHANNEL, 3), (MARKET, 2)], "shop"),
        ] {
            assert_eq!(
                shop.password_for(&places).await,
                Ok(Some(expected.to_owned()))
            );
        }
    };
    check(&shop).await;
    let wrong = shop
        .save_secret(json!({"place": "shop.store:1", "value": "x"}))
        .await;
    assert_eq!(
        (wrong.0, &wrong.1["problems"][0]["field"]),
        (422, &json!("place"))
    );
    let shown = shop.shown("shop.password").await;
    let values = shown["values"].as_array().unwrap();
    let places: Vec<_> = values.iter().map(|value| &value["place"]).collect();
    assert_eq!(
        json!(places),
        json!([null, "shop.channel:1", "shop.market:1"])
    );
    assert!(values.iter().all(|value| value["value"].is_null()));

    // All of them get the new key.
    let both = start_with_keys(&db, &format!("{new},{old}")).await;
    let again = both.database.execute(&TEST, &EncryptAgain {}).await;
    assert_eq!(again.unwrap().count, 3);
    let after = start_with_keys(&db, &new).await;
    check(&after).await;
    // The one with the old key cannot read that of the channel, and does not take the one of the shop instead.
    assert!(shop.password_for(&one).await.is_err());
    // Nobody can give a channel the password of another one.
    let moved = "UPDATE setting.value SET place_id = 2 WHERE place_kind = 'shop.channel'";
    sqlx::raw_sql(moved).execute(&db).await.unwrap();
    assert!(after.password_for(&[(CHANNEL, 2)]).await.is_err());
    sqlx::raw_sql("UPDATE setting.value SET place_id = 1 WHERE place_kind = 'shop.channel'")
        .execute(&db)
        .await
        .unwrap();
    let reset = json!({"place": "shop.channel:1", "version": version});
    assert_eq!(after.send("DELETE", "/shop.password", reset).await.0, 200);
    assert_eq!(
        after.password_for(&one).await,
        Ok(Some("market".to_owned()))
    );
}

#[sqlx::test]
async fn a_setting_can_be_only_for_channels(db: PgPool) {
    let shop = start(&db, BOTH).await;
    let logo = async |places| LOGO.get(&shop.database, places).await.unwrap();
    let refused = async |place: Value| {
        let body = json!({"place": place, "value": "x"});
        let (status, answer) = shop.send("PUT", "/shop.logo", body).await;
        assert_eq!(
            (status, &answer["problems"][0]["field"]),
            (422, &json!("place"))
        );
        answer.to_string()
    };
    // There is none for the whole shop.
    assert!(
        refused(Value::Null)
            .await
            .contains("only for: shop.channel")
    );
    refused(json!("shop.market:1")).await;
    shop.set(
        "shop.logo",
        json!({"place": "shop.channel:1", "value": "blue"}),
    )
    .await;
    assert_eq!(logo(&[(CHANNEL, 1), (MARKET, 1)]).await, "blue");
    assert_eq!(logo(&[(CHANNEL, 2), (MARKET, 1)]).await, "none");
    assert_eq!(logo(&[]).await, "none");
    // The shop had one before the developer has changed the setting. It does not count, and staff can remove it.
    let old = "INSERT INTO setting.value (name, value) VALUES ('shop.logo', 'old')";
    sqlx::raw_sql(old).execute(&db).await.unwrap();
    assert_eq!(logo(&[(CHANNEL, 1)]).await, "blue");
    assert_eq!(logo(&[(CHANNEL, 2)]).await, "none");
    let shown = shop.shown("shop.logo").await;
    assert_eq!(
        (&shown["shop"], &shown["places"]),
        (&json!(false), &json!([CHANNEL]))
    );
    let reset = json!({"version": shown["values"][0]["version"]});
    assert_eq!(shop.send("DELETE", "/shop.logo", reset).await.0, 200);
    let values = shop.shown("shop.logo").await["values"].clone();
    assert_eq!(values.as_array().unwrap().len(), 1);
}

#[sqlx::test]
async fn a_setting_can_be_only_for_one_channel(db: PgPool) {
    let shop = start(&db, BOTH).await;
    for place in [json!(null), json!("shop.channel:1"), json!("shop.market:3")] {
        let body = json!({"place": place, "value": "true"});
        let (status, answer) = shop.send("PUT", "/shop.gift", body).await;
        assert_eq!(status, 422);
        assert!(
            answer.to_string().contains("only for: shop.channel:3"),
            "{answer}"
        );
    }
    shop.set(
        "shop.gift",
        json!({"place": "shop.channel:3", "value": "true"}),
    )
    .await;
    // As before the developer has changed the setting.
    let old = "INSERT INTO setting.value (name, place_kind, place_id, value)
         VALUES ('shop.gift', 'shop.channel', 1, 'true')";
    sqlx::raw_sql(old).execute(&db).await.unwrap();
    let mut found = Vec::new();
    for place in [(CHANNEL, 3), (CHANNEL, 1), (MARKET, 3)] {
        let gift = GIFT.get(&shop.database, &[place]).await.unwrap();
        let key = GIFT_KEY.get(&shop.database, &[place]).await.unwrap();
        found.push((gift, key.is_some()));
    }
    assert_eq!(found, [(true, true), (false, false), (false, false)]);
    assert!(GIFT_KEY.get(&shop.database, &[]).await.unwrap().is_none());
    let shown = shop.shown("shop.gift").await;
    assert_eq!(
        (&shown["shop"], &shown["only_in"]),
        (&json!(false), &json!(["shop.channel:3"]))
    );
}

#[sqlx::test]
async fn a_secret_of_the_environment_wins(db: PgPool) {
    let shop = start_with_keys(&db, &new_key().unwrap()).await;
    // Saved before the operator has set the variable.
    let old = "INSERT INTO setting.value (name, sealed) VALUES ('shop.given', 'x')";
    sqlx::raw_sql(old).execute(&db).await.unwrap();
    let given = GIVEN.get(&shop.database, &[]).await.unwrap().unwrap();
    assert_eq!(given.reveal(), THE_GIVEN);
    let shown = shop.shown("shop.given").await;
    assert_eq!(shown["source"], "environment");
    let change = SetSecret {
        name: "shop.given".to_owned(),
        place: None,
        value: "other".to_owned(),
        version: serde_json::from_value(shown["values"][0]["version"].clone()).ok(),
    };
    let refused = shop.database.execute(&TEST, &change).await.unwrap_err();
    assert!(refused.to_string().contains("environment"), "{refused}");
}

#[sqlx::test]
async fn without_its_key_a_secret_is_an_error(db: PgPool) {
    let without = start_with_keys(&db, "").await;
    let (status, answer) = without.save_secret(json!({"value": "one"})).await;
    assert_eq!(status, 409);
    assert!(answer.to_string().contains("ECOMMINUX_ENCRYPTION_KEYS"));
    let shop = start_with_keys(&db, &new_key().unwrap()).await;
    assert_eq!(shop.save_secret(json!({"value": "one"})).await.0, 200);
    // And not "no password".
    assert!(without.password().await.is_err());
    let other = start_with_keys(&db, &new_key().unwrap()).await;
    assert!(other.password().await.is_err());
    // An encrypted value under another name.
    let moved = "INSERT INTO setting.value (name, sealed)
         SELECT 'shop.sender', sealed FROM setting.value;
         UPDATE setting.value SET name = 'x' WHERE name = 'shop.password';
         UPDATE setting.value SET name = 'shop.password' WHERE name = 'shop.sender'";
    sqlx::raw_sql(moved).execute(&db).await.unwrap();
    assert_eq!(shop.password().await, Ok(Some("one".to_owned())));
    let foreign = "UPDATE setting.value SET name = 'shop.sender' WHERE name = 'shop.password'";
    sqlx::raw_sql(foreign).execute(&db).await.unwrap();
    // A setting that was a secret before gives its default.
    assert_eq!(shop.sender(&[]).await, "");
}

#[sqlx::test]
async fn an_operator_replaces_a_key(db: PgPool) {
    let (old, new) = (new_key().unwrap(), new_key().unwrap());
    let before = start_with_keys(&db, &old).await;
    assert_eq!(before.save_secret(json!({"value": "one"})).await.0, 200);
    let after = start_with_keys(&db, &new).await;
    let again = after.database.execute(&TEST, &EncryptAgain {}).await;
    assert_eq!(again.unwrap_err().kind(), "conflict");
    let both = start_with_keys(&db, &format!("{new},{old}")).await;
    assert_eq!(both.password().await, Ok(Some("one".to_owned())));
    // Staff do it over HTTP.
    let again = async || {
        let address = "/v1/admin/setting/secrets/encrypt-again";
        let (status, answer) = both.send_to("POST", address, json!({})).await;
        assert_eq!(status, 200, "{answer}");
        answer["count"].clone()
    };
    assert_eq!((again().await, again().await), (json!(1), json!(0)));
    assert_eq!(after.password().await, Ok(Some("one".to_owned())));
    assert!(before.password().await.is_err());
}

#[sqlx::test]
async fn only_secrets_are_saved_as_secrets(db: PgPool) {
    let shop = start_with_keys(&db, &new_key().unwrap()).await;
    let save = async |name: &str, caller: &Caller| {
        let command = SetSecret {
            name: name.to_owned(),
            place: None,
            value: "5".to_owned(),
            version: None,
        };
        let result = shop.database.execute(caller, &command).await;
        result.map(|_| ()).map_err(|error| error.kind())
    };
    assert_eq!(save("shop.most", &TEST).await, Err("not_found"));
    assert_eq!(save("shop.unknown", &TEST).await, Err("not_found"));
    let reader = start(&db, &["setting.view"]).await;
    assert_eq!(reader.save_secret(json!({"value": "x"})).await.0, 403);
}

/// Measures SC-003. Run it with `cargo test -p setting --test settings -- --ignored --nocapture`.
#[sqlx::test]
#[ignore = "a measurement"]
async fn reading_a_setting(db: PgPool) {
    const ROUNDS: usize = 2000;
    let shop = start(&db, BOTH).await;
    let fill = "INSERT INTO setting.value (name, place_kind, place_id, value)
         SELECT 'shop.s' || n % 500, 'shop.channel', n, 'x' FROM generate_series(1, 50000) n;
         INSERT INTO setting.value (name, place_kind, place_id, value)
         SELECT 'shop.sender', 'shop.channel', n, n || '@x' FROM generate_series(1, 100) n";
    sqlx::raw_sql(fill).execute(&db).await.unwrap();
    sqlx::raw_sql("VACUUM ANALYZE setting.value")
        .execute(&db)
        .await
        .unwrap();
    let mut times = Vec::new();
    for _ in 0..ROUNDS {
        let begin = Instant::now();
        let sender = shop.sender(&[(CHANNEL, 50), (MARKET, 1)]).await;
        times.push(begin.elapsed());
        assert_eq!(sender, "50@x");
    }
    times.sort();
    let (middle, slow) = (times[ROUNDS / 2], times[ROUNDS * 99 / 100]);
    println!("a setting: {middle:?}, 99 of 100 within {slow:?}");
    assert!(middle < Duration::from_millis(1), "SC-003");
}
