//! The audit record over HTTP. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use access::AccessControl;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use access::api::{AddAgent, AddApp, AddRole, AddStaff, CreateKey, GiveRole};
use audit::Audit;
use audit::api::{Search, entries};
use axum::body::{Body, to_bytes};
use axum::http::Request;
use ecomminux_http::Api;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::{Registry, Status, set_up};
use serde_json::Value;
use sqlx::postgres::PgPool;
use tower::ServiceExt;

static TEST: Caller = Caller::system("test");

struct Shop {
    database: Database,
    router: axum::Router,
}

async fn start(db: &PgPool) -> Shop {
    let registry = Registry::new(vec![Box::new(AccessControl), Box::new(Audit)]).unwrap();
    let options = db.connect_options();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    let database = Database::new((*options).clone(), &registry);
    let router = Api::new(&registry).unwrap().router(database.clone());
    Shop { database, router }
}

fn staff(name: &str) -> AddStaff {
    AddStaff {
        name: name.to_owned(),
    }
}

impl Shop {
    /// The access key of a new app with these permissions.
    async fn app(&self, permissions: &[&str]) -> String {
        let name = format!("App for {permissions:?}");
        let app = AddApp { name: name.clone() };
        let caller = self.database.execute(&TEST, &app).await.unwrap();
        let permissions = permissions.iter().map(|&one| one.to_owned()).collect();
        let role = AddRole { name, permissions };
        let role = self.database.execute(&TEST, &role).await.unwrap();
        let give = GiveRole { caller, role };
        self.database.execute(&TEST, &give).await.unwrap();
        let key = CreateKey { caller, days: None };
        let key = self.database.execute(&TEST, &key).await.unwrap();
        key.reveal().to_owned()
    }

    async fn get(&self, key: Option<&str>, address: &str) -> (u16, Value) {
        let mut request = Request::get(format!("/v1/admin/audit{address}"));
        if let Some(key) = key {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        let request = request.body(Body::empty()).unwrap();
        let answer = self.router.clone().oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let body = to_bytes(answer.into_body(), 1 << 24).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    /// Follows the pages to the end.
    async fn all(&self, key: &str, address: &str) -> Vec<Value> {
        let mut all = Vec::new();
        let mut after = String::new();
        for _ in 0..1000 {
            let (status, page) = self.get(Some(key), &format!("{address}{after}")).await;
            assert_eq!(status, 200, "{page}");
            all.extend(page["items"].as_array().unwrap().iter().cloned());
            let Some(next) = page["next"].as_str() else {
                return all;
            };
            after = format!("&after={next}");
        }
        panic!("the list has no end");
    }

    async fn ids(&self, key: &str, address: &str) -> Vec<i64> {
        let all = self.all(key, address).await;
        let id = |entry: &Value| entry["id"].as_str().unwrap().parse().unwrap();
        all.iter().map(id).collect()
    }
}

#[sqlx::test(migrations = false)]
async fn pages_have_everything_once_while_the_record_grows(db: PgPool) {
    let shop = start(&db).await;
    let key = shop.app(&["audit.view"]).await;
    for n in 0..60 {
        let add = staff(&format!("Staff {n}"));
        shop.database.execute(&TEST, &add).await.unwrap();
    }
    let sql = "SELECT id FROM audit.entry ORDER BY id DESC";
    let before: Vec<i64> = sqlx::query_scalar(sql).fetch_all(&db).await.unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let writer = {
        let (stop, database) = (Arc::clone(&stop), shop.database.clone());
        tokio::spawn(async move {
            while !stop.load(Ordering::SeqCst) {
                database.execute(&TEST, &staff("New")).await.unwrap();
            }
        })
    };
    for _ in 0..5 {
        let mut ids = shop.ids(&key, "/entries?limit=7").await;
        let is_sorted = ids.is_sorted_by(|a, b| a > b);
        assert!(is_sorted, "twice or in the wrong order");
        ids.retain(|id| *id <= before[0]);
        assert_eq!(ids, before);
    }
    stop.store(true, Ordering::SeqCst);
    writer.await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn every_filter_finds_the_same_as_in_code(db: PgPool) {
    let shop = start(&db).await;
    let key = shop.app(&["audit.view"]).await;
    let database = &shop.database;
    let bo = database.execute(&TEST, &staff("Bo")).await.unwrap();
    let agent = AddAgent {
        name: "Helper".to_owned(),
        works_for: bo,
        days: 5,
    };
    database.execute(&TEST, &agent).await.unwrap();
    database.execute(&TEST, &staff("")).await.unwrap_err();
    let not_allowed = database.execute(&Caller::staff(bo), &staff("Chi")).await;
    not_allowed.unwrap_err();

    let base = Search {
        limit: 100,
        ..Search::default()
    };
    let every = entries(database, &TEST, &base).await.unwrap();
    let middle = &every[3];
    let time = "SELECT to_char(ended_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"')
         FROM audit.entry WHERE id = $1";
    let time: String = sqlx::query_scalar(time)
        .bind(middle.id)
        .fetch_one(&db)
        .await
        .unwrap();
    let owned = |text: &str| Some(text.to_owned());
    let search = |change: &dyn Fn(&mut Search)| {
        let mut search = base.clone();
        change(&mut search);
        search
    };
    for (address, search) in [
        (String::new(), base.clone()),
        (
            "caller=system%20test".to_owned(),
            search(&|s| s.caller = owned("system test")),
        ),
        (format!("staff={bo}"), search(&|s| s.staff = Some(bo))),
        (
            "command=access.add_staff&result=saved".to_owned(),
            search(&|s| {
                s.command = owned("access.add_staff");
                s.result = owned("saved");
            }),
        ),
        (
            "result=invalid_input".to_owned(),
            search(&|s| s.result = owned("invalid_input")),
        ),
        (
            format!("record=access.caller:{bo}"),
            search(&|s| s.record = Some(("access.caller".to_owned(), bo))),
        ),
        (
            format!("from_time={time}"),
            search(&|s| s.since = Some(middle.ended_at)),
        ),
        (
            format!("until_time={time}"),
            search(&|s| s.until = Some(middle.ended_at)),
        ),
    ] {
        let expected = entries(database, &TEST, &search).await.unwrap();
        let expected: Vec<i64> = expected.iter().map(|entry| entry.id).collect();
        assert!(!expected.is_empty(), "{address}");
        let is_smaller = expected.len() < every.len();
        assert_eq!(is_smaller, !address.is_empty(), "{address}");
        let found = shop.ids(&key, &format!("/entries?limit=2&{address}")).await;
        assert_eq!(found, expected, "{address}");
    }

    // Everything of one entry.
    let refused = &shop.all(&key, "/entries?result=not_allowed").await[0];
    assert_eq!(refused["command"], "access.add_staff");
    assert_eq!(refused["caller"], format!("staff {bo}"));
    assert_eq!(refused["caller_name"], "Bo");
    assert_eq!(refused["staff"], bo.to_string());
    assert_eq!(refused["staff_name"], "Bo");
    assert_eq!(refused["missing"], "access.manage");
    assert_eq!(refused["change_count"], "0");
    let address = format!("/entries?command=access.add_staff&record=access.caller:{bo}");
    let saved = &shop.all(&key, &address).await[0];
    assert_eq!(saved["caller"], "system test");
    assert_eq!(saved["result"], "saved");
    assert_eq!(
        (&saved["caller_name"], &saved["staff"]),
        (&Value::Null, &Value::Null)
    );
    assert!(saved["ended_at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(saved["changes"][0]["kind"], "access.caller");
    assert_eq!(saved["changes"][0]["record_id"], bo.to_string());
    assert_eq!(saved["changes"][0]["action"], "created");
}

#[sqlx::test(migrations = false)]
async fn wrong_input_and_missing_rights_are_refused(db: PgPool) {
    let shop = start(&db).await;
    let key = shop.app(&["audit.view"]).await;
    let (_, page) = shop.get(Some(&key), "/entries?limit=1").await;
    let next = page["next"].as_str().unwrap();
    for (address, field) in [
        ("/entries?record=x".to_owned(), "record"),
        ("/entries?record=x:y".to_owned(), "record"),
        ("/entries?staff=x".to_owned(), "staff"),
        ("/entries?from_time=yesterday".to_owned(), "from_time"),
        ("/entries?until_time=x".to_owned(), "until_time"),
        ("/entries?limit=101".to_owned(), "limit"),
        // The place belongs to another list, or to other filters.
        (format!("/entries?staff=1&after={next}"), "after"),
        (format!("/entries/1/changes?after={next}"), "after"),
    ] {
        let (status, answer) = shop.get(Some(&key), &address).await;
        assert_eq!(status, 422, "{address} {answer}");
        assert_eq!(answer["problems"][0]["field"], field, "{address}");
    }
    let other = shop.app(&["access.manage"]).await;
    for address in ["/entries", "/entries/1/changes", "/entries?staff=x"] {
        let (status, answer) = shop.get(Some(&other), address).await;
        assert_eq!((status, &answer["code"]), (403, &"not_allowed".into()));
        assert_eq!(shop.get(None, address).await.0, 401);
    }
}

#[sqlx::test(migrations = false)]
async fn the_changes_of_one_entry_come_in_pages(db: PgPool) {
    let shop = start(&db).await;
    let key = shop.app(&["audit.view"]).await;
    sqlx::raw_sql(
        "INSERT INTO audit.entry_change (entry_id, position, kind, record_id, action)
         SELECT 1, n, 'shop.item', n, 'changed' FROM generate_series(2, 120) n",
    )
    .execute(&db)
    .await
    .unwrap();
    for limit in [50, 100, 7] {
        let changes = shop
            .all(&key, &format!("/entries/1/changes?limit={limit}"))
            .await;
        assert_eq!(changes.len(), 120);
        for (place, change) in changes.iter().enumerate().skip(1) {
            assert_eq!(change["record_id"], (place + 1).to_string());
        }
    }
}
