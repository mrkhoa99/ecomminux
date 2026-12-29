//! What staff see and change, over HTTP. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::Duration;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ASK, REPORT, Shop, shop, shop_with, usual};

fn set(shop: &Shop, name: &str, body: Value) -> impl Future<Output = (u16, Value)> {
    let address = format!("/schedules/{name}");
    async move { shop.send("PUT", &address, body).await }
}

/// Every record in the change log of this module, in order.
async fn changes(shop: &Shop) -> String {
    let sql = "SELECT string_agg(kind || ' ' || action, ', ' ORDER BY id) FROM kernel.change WHERE kind LIKE 'schedule.%'";
    shop.text(sql).await
}

#[sqlx::test(migrations = false)]
async fn staff_see_all_schedules(db: PgPool) {
    let shop = shop(&db).await;
    let before = shop.shown(REPORT).await;
    assert_eq!(
        (&before["next_at"], &before["enabled"]),
        (&Value::Null, &json!(true))
    );
    shop.look().await;
    let mut shown = shop.shown(REPORT).await;
    assert!(shown["next_at"].as_str().unwrap().contains("T04:30:00"));
    shown["next_at"] = Value::Null;
    let expected = json!({
        "name": REPORT, "description": "Sends the report", "every_seconds": "86400",
        "at": "04:30", "usual_at": "04:30", "enabled": true, "next_at": null, "last_run": null,
        "version": "1",
    });
    assert_eq!(shown, expected);
    let ask = shop.shown(ASK).await;
    assert_eq!((ask.get("at"), ask.get("usual_at")), (None, None));
    let (_, all) = shop.get("/schedules").await;
    let names = all["schedules"].as_array().unwrap().iter();
    let mut names: Vec<_> = names.map(|one| one["name"].as_str().unwrap()).collect();
    names.sort_unstable();
    let expected = [
        ASK,
        REPORT,
        "schedule.remove_old_audit",
        "schedule.remove_old_changes",
        "schedule.remove_old_requests",
        "schedule.remove_old_runs",
        "schedule.remove_unused_files",
    ];
    assert_eq!(names, expected);
}

#[sqlx::test(migrations = false)]
async fn staff_switch_and_move_a_schedule(db: PgPool) {
    let shop = shop(&db).await;
    let (status, answer) = set(&shop, REPORT, json!({"enabled": false, "version": "1"})).await;
    assert_eq!((status, &answer["version"]), (200, &json!("2")));
    let shown = shop.shown(REPORT).await;
    assert_eq!(
        (&shown["enabled"], &shown["next_at"]),
        (&json!(false), &Value::Null)
    );
    shop.due(REPORT).await;
    shop.look().await;
    assert_eq!(shop.runs(REPORT).await, [Value::Null; 0]);
    let looked = "SELECT count(*) FROM audit.entry WHERE command = 'schedule.add_job'";
    assert_eq!(shop.text(looked).await, "0");
    // What was missed is not done later.
    let body = json!({"enabled": true, "at": "22:05", "version": "2"});
    assert_eq!(set(&shop, REPORT, body.clone()).await.0, 200);
    shop.look().await;
    assert_eq!(shop.runs(REPORT).await, [Value::Null; 0]);
    let shown = shop.shown(REPORT).await;
    assert!(shown["next_at"].as_str().unwrap().contains("T22:05:00"));
    assert_eq!(
        (&shown["at"], &shown["usual_at"]),
        (&json!("22:05"), &json!("04:30"))
    );
    // Somebody else has read the version before.
    assert_eq!(set(&shop, REPORT, body).await.0, 409);
    let same = json!({"enabled": true, "at": "22:05", "version": "3"});
    let (_, answer) = set(&shop, REPORT, same).await;
    assert_eq!(answer["version"], "3");
    // Back to the usual time.
    let usual = json!({"enabled": true, "version": "3"});
    assert_eq!(set(&shop, REPORT, usual).await.0, 200);
    let shown = shop.shown(REPORT).await;
    assert!(shown["next_at"].as_str().unwrap().contains("T04:30:00"));
    let expected = "schedule.schedule disabled, schedule.schedule enabled, \
        schedule.schedule time_changed, schedule.schedule time_changed";
    assert_eq!(changes(&shop).await, expected);

    for at in [
        "24:00", "12:60", "9:30", "12:3", "12-30", "+1:30", "", "12:30:00",
    ] {
        let body = json!({"enabled": true, "at": at, "version": "4"});
        let (status, answer) = set(&shop, REPORT, body).await;
        assert_eq!(status, 422, "{at} {answer}");
    }
    let body = json!({"enabled": true, "at": "12:30", "version": "1"});
    let (status, answer) = set(&shop, ASK, body).await;
    assert_eq!(status, 422);
    assert!(answer.to_string().contains("not_daily"), "{answer}");
    let body = json!({"enabled": true, "version": "1"});
    assert_eq!(set(&shop, "office.unknown", body).await.0, 404);
}

#[sqlx::test(migrations = false)]
async fn staff_start_one_now(db: PgPool) {
    let shop = shop(&db).await;
    let off = json!({"enabled": false, "version": "1"});
    assert_eq!(set(&shop, REPORT, off).await.0, 200);
    let start = |name: &str| {
        let address = format!("/schedules/{name}/run");
        let shop = &shop;
        async move { shop.send("POST", &address, json!({})).await }
    };
    let (status, first) = start(REPORT).await;
    assert_eq!(status, 200, "{first}");
    // It waits for a worker, so it is the same one.
    let (status, again) = start(REPORT).await;
    assert_eq!((status, &again), (200, &first));
    let minute = Duration::from_secs(60);
    let taken = shop.database.take_jobs(&[(REPORT, 1)], minute).await;
    assert_eq!(start(REPORT).await.0, 409);
    let id = taken.unwrap()[0].id;
    assert_eq!(shop.database.end_job(id, 1).await, Ok(true));
    let (status, second) = start(REPORT).await;
    assert_eq!(status, 200);
    assert_ne!(first, second);
    assert_eq!(shop.work().await, 1);
    let runs = shop.runs(REPORT).await;
    let states: Vec<_> = runs
        .iter()
        .map(|run| (&run["state"], &run["by_hand"]))
        .collect();
    assert_eq!(states, [(&json!("done"), &json!(true)); 2]);
    assert_eq!(start("office.unknown").await.0, 404);
    let expected = "schedule.schedule disabled, schedule.schedule started, \
        schedule.schedule started, schedule.schedule started";
    assert_eq!(changes(&shop).await, expected);

    // One that has failed does not wait for its next attempt.
    assert_eq!(start(ASK).await.0, 200);
    assert_eq!(shop.work().await, 1);
    assert_eq!(shop.work().await, 0);
    assert_eq!(start(ASK).await.0, 200);
    assert_eq!(shop.work().await, 1);
    assert_eq!(shop.runs(ASK).await[0]["attempts"], 2);
}

#[sqlx::test(migrations = false)]
async fn the_shop_has_a_time_zone(db: PgPool) {
    let shop = shop(&db).await;
    shop.look().await;
    let ask = shop.shown(ASK).await["next_at"].clone();
    let expected = json!({"name": "UTC", "version": "1"});
    assert_eq!(shop.get("/time-zone").await, (200, expected));
    let zone = |name: &str, version: &str| {
        let body = json!({"name": name, "version": version});
        let shop = &shop;
        async move { shop.send("PUT", "/time-zone", body).await }
    };
    // It has no summer time, and is 5:45 before UTC.
    assert_eq!(zone("Asia/Kathmandu", "1").await.0, 200);
    let next = |shown: Value| shown["next_at"].as_str().unwrap()[11..16].to_owned();
    assert_eq!(next(shop.shown(REPORT).await), "22:45");
    let clean_up = shop.shown("schedule.remove_old_runs").await;
    assert_eq!(next(clean_up), "21:05");
    assert_eq!(shop.shown(ASK).await["next_at"], ask);
    let body = json!({"enabled": true, "at": "06:00", "version": "1"});
    assert_eq!(set(&shop, REPORT, body).await.0, 200);
    assert_eq!(next(shop.shown(REPORT).await), "00:15");
    // The time that staff have chosen moves too.
    assert_eq!(zone("Asia/Tokyo", "2").await.0, 200);
    assert_eq!(next(shop.shown(REPORT).await), "21:00");
    assert_eq!(zone("Asia/Tokyo", "2").await.0, 409);
    assert_eq!(zone("Europe/Atlantis", "3").await.0, 422);
    assert_eq!(zone("Asia/Tokyo", "3").await.1["version"], "3");
    let expected = "schedule.time_zone changed, schedule.schedule time_changed, \
        schedule.time_zone changed";
    assert_eq!(changes(&shop).await, expected);
}

#[sqlx::test(migrations = false)]
async fn both_permissions_are_needed(db: PgPool) {
    let reader = shop_with(&db, usual(), &["schedule.view"]).await;
    let editor = shop_with(&db, usual(), &["schedule.edit"]).await;
    for address in ["/schedules", "/runs", "/time-zone"] {
        assert_eq!(reader.get(address).await.0, 200, "{address}");
        assert_eq!(editor.get(address).await.0, 403, "{address}");
    }
    let run = format!("/schedules/{REPORT}/run");
    let set = format!("/schedules/{REPORT}");
    for (method, address, body) in [
        ("POST", run.as_str(), json!({})),
        ("PUT", &set, json!({"enabled": false, "version": "1"})),
        (
            "PUT",
            "/time-zone",
            json!({"name": "Asia/Tokyo", "version": "1"}),
        ),
    ] {
        assert_eq!(reader.send(method, address, body.clone()).await.0, 403);
        assert_eq!(editor.send(method, address, body).await.0, 200, "{address}");
    }
}
