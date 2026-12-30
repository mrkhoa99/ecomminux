//! Uses the module over HTTP, as clients do.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use access::AccessControl;
use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use ecomminux_http::Api;
use ecomminux_kernel::access::{Caller, Permission};
use ecomminux_kernel::command::Database;
use ecomminux_kernel::{Registry, Status, set_up};
use new_module::NewModule;
use new_module::api::{EDIT, VIEW};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use tower::ServiceExt;

const TEST: Caller = Caller::system("test");
const ITEMS: &str = "/v1/admin/new_module/items";

struct Shop {
    database: Database,
    router: Router,
}

/// Sets up the module in the empty database of a test.
async fn shop(db: &PgPool) -> Shop {
    // A module that yours needs belongs in this list too.
    let registry = Registry::new(vec![Box::new(AccessControl), Box::new(NewModule)]).unwrap();
    let options = db.connect_options();
    let status = Status::new(&registry);
    set_up(&registry, &options, &status).await.unwrap();
    let database = Database::new((*options).clone(), &registry);
    let router = Api::new(&registry).unwrap().router(database.clone());
    Shop { database, router }
}

impl Shop {
    /// The key of an app with only these permissions.
    async fn key(&self, permissions: &[Permission]) -> String {
        let permissions: Vec<_> = permissions
            .iter()
            .map(|own| own.name().to_owned())
            .collect();
        // Two roles cannot have the same name.
        let name = permissions.join(" ");
        let app = AddApp { name: name.clone() };
        let caller = self.database.execute(&TEST, &app).await.unwrap();
        let role = AddRole { name, permissions };
        let role = self.database.execute(&TEST, &role).await.unwrap();
        let give = GiveRole { caller, role };
        self.database.execute(&TEST, &give).await.unwrap();
        let create = CreateKey { caller, days: None };
        let key = self.database.execute(&TEST, &create).await.unwrap();
        key.reveal().to_owned()
    }

    async fn send(&self, request: Request<Body>) -> (StatusCode, Value) {
        let answer = self.router.clone().oneshot(request).await.unwrap();
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 100_000).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    async fn add(&self, key: &str, retry_key: &str, name: &str) -> (StatusCode, Value) {
        let request = Request::post(ITEMS)
            .header("Authorization", format!("Bearer {key}"))
            .header("Idempotency-Key", retry_key)
            .header("Content-Type", "application/json")
            .body(Body::from(json!({"name": name}).to_string()));
        self.send(request.unwrap()).await
    }

    async fn list(&self, key: &str) -> (StatusCode, Value) {
        let request = Request::get(ITEMS)
            .header("Authorization", format!("Bearer {key}"))
            .body(Body::empty());
        self.send(request.unwrap()).await
    }
}

#[sqlx::test]
async fn an_item_that_is_sent_twice_is_added_once(db: PgPool) {
    let shop = shop(&db).await;
    let key = shop.key(&[VIEW, EDIT]).await;
    for _ in 0..2 {
        let answer = shop.add(&key, "first", "Anna").await;
        assert_eq!(answer, (StatusCode::OK, json!("1")));
    }
    let (_, list) = shop.list(&key).await;
    assert_eq!(list["items"], json!([{"id": "1", "name": "Anna"}]));
}

#[sqlx::test]
async fn an_item_needs_a_name(db: PgPool) {
    let shop = shop(&db).await;
    let key = shop.key(&[EDIT]).await;
    let (status, problem) = shop.add(&key, "first", " ").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{problem}");
}

#[sqlx::test]
async fn each_request_needs_its_permission(db: PgPool) {
    let shop = shop(&db).await;
    let (viewer, editor) = (shop.key(&[VIEW]).await, shop.key(&[EDIT]).await);
    let refused = shop.add(&viewer, "first", "Anna").await;
    assert_eq!(refused.0, StatusCode::FORBIDDEN);
    assert_eq!(shop.list(&editor).await.0, StatusCode::FORBIDDEN);
}
