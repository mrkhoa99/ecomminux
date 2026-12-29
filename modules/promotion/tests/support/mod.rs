//! A shop with prices and promotions. The tests use it over HTTP, as clients do.

#![allow(dead_code, reason = "not every test file needs everything")]
#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use access::AccessControl;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use axum::body::Body;
use axum::http::Request;
use catalog::Catalog;
use catalog::api::{AddCategory, AddMarket, CreateProduct, PlaceProducts, SetProductState};
use customer::Customers;
use ecomminux_http::Api;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::api::{Input, Time};
use ecomminux_kernel::command::{Command, CommandError, Database};
use ecomminux_kernel::{Registry, Status, set_up};
use pricing::Pricing;
use pricing::api::SetBasePrices;
use promotion::Promotions;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use tower::ServiceExt;

pub(crate) static TEST: Caller = Caller::system("test");

pub(crate) struct Shop {
    pub(crate) db: PgPool,
    pub(crate) database: Database,
    pub(crate) router: axum::Router,
    /// May do everything with promotions.
    pub(crate) key: String,
}

/// Europe is the market 1 with the euro, and Japan is 2 with the yen.
pub(crate) async fn shop(db: &PgPool) -> Shop {
    let registry = Registry::new(vec![
        Box::new(AccessControl),
        Box::new(Promotions),
        Box::new(Pricing),
        Box::new(Customers),
        Box::new(Catalog),
    ]);
    let registry = registry.unwrap();
    let options = db.connect_options();
    let status = Status::new(&registry);
    set_up(&registry, &options, &status).await.unwrap();
    sqlx::raw_sql(include_str!("../../../../tests/empty_shop.sql"))
        .execute(db)
        .await
        .unwrap();
    let database = Database::new((*options).clone(), &registry);
    let router = Api::new(&registry).unwrap().router(database.clone());
    let mut shop = Shop {
        db: db.clone(),
        database,
        router,
        key: String::new(),
    };
    shop.key = shop.app(&["promotion.view", "promotion.edit"]).await;
    for (code, currency, country) in [("eu", "EUR", "FR"), ("jp", "JPY", "JP")] {
        let market =
            json!({"code": code, "name": code, "currency": currency, "countries": [country]});
        shop.run::<AddMarket>(market).await.unwrap();
    }
    shop
}

impl Shop {
    /// Runs a command with the same JSON as over HTTP.
    pub(crate) async fn run<C: Command + DeserializeOwned>(
        &self,
        json: Value,
    ) -> Result<C::Output, CommandError> {
        let Value::Object(body) = json else {
            panic!("{json}")
        };
        let input = Input {
            body,
            ..Input::default()
        };
        let command: C = input.read().map_err(CommandError::Invalid)?;
        self.database.execute(&TEST, &command).await
    }

    /// An active product with one variant. Gives the IDs of both.
    pub(crate) async fn product(&self, sku: &str) -> (String, String) {
        let product = json!({"name": sku, "variants": [{"sku": sku}]});
        let id = self.run::<CreateProduct>(product).await.unwrap().id;
        let active = json!({"id": id.to_string(), "version": "1", "state": "active"});
        self.run::<SetProductState>(active).await.unwrap();
        let sql = format!("SELECT id FROM catalog.variant WHERE product_id = {id}");
        (id.to_string(), self.number(&sql).await.to_string())
    }

    /// The same with a price in Europe.
    pub(crate) async fn priced(&self, sku: &str, price: &str) -> (String, String) {
        let (product, variant) = self.product(sku).await;
        self.price("1", &variant, euro(price)).await;
        (product, variant)
    }

    pub(crate) async fn price(&self, market: &str, variant: &str, price: Value) {
        let set = json!({"market": market, "prices": [{"variant": variant, "price": price}]});
        self.run::<SetBasePrices>(set).await.unwrap();
    }

    pub(crate) async fn category(&self, name: &str, parent: Option<&str>) -> String {
        let mut category = json!({"name": name});
        if let Some(parent) = parent {
            category["parent"] = json!(parent);
        }
        let saved = self.run::<AddCategory>(category).await.unwrap();
        saved.id.to_string()
    }

    pub(crate) async fn place(&self, category: &str, products: &[&str]) {
        let place = json!({"id": category, "put": products});
        self.run::<PlaceProducts>(place).await.unwrap();
    }

    pub(crate) async fn number(&self, sql: &str) -> i64 {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::query_scalar(sql).fetch_one(&self.db).await.unwrap()
    }

    /// What the change log has about promotions.
    pub(crate) async fn changes(&self) -> Vec<String> {
        let sql = "SELECT record_id::text || ' ' || action FROM kernel.change
             WHERE kind = 'promotion.promotion' ORDER BY id";
        sqlx::query_scalar(sql).fetch_all(&self.db).await.unwrap()
    }

    /// The key of a new app with these permissions.
    pub(crate) async fn app(&self, permissions: &[&str]) -> String {
        let name = format!("App {}", permissions.join(" "));
        let add = AddApp { name: name.clone() };
        let caller = self.database.execute(&TEST, &add).await.unwrap();
        let permissions = permissions.iter().map(|one| (*one).to_owned()).collect();
        let role = AddRole { name, permissions };
        let role = self.database.execute(&TEST, &role).await.unwrap();
        let give = GiveRole { caller, role };
        self.database.execute(&TEST, &give).await.unwrap();
        let create = CreateKey { caller, days: None };
        let key = self.database.execute(&TEST, &create).await.unwrap();
        key.reveal().to_owned()
    }

    pub(crate) async fn send(
        &self,
        key: &str,
        method: &str,
        address: &str,
        body: Option<&Value>,
    ) -> (u16, Value) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut request = Request::builder()
            .method(method)
            .uri(format!("/v1/admin/promotion{address}"))
            .header("Authorization", format!("Bearer {key}"));
        if method != "GET" {
            let next = NEXT.fetch_add(1, Ordering::Relaxed);
            request = request
                .header("Content-Type", "application/json")
                .header("Idempotency-Key", format!("test-{next}"));
        }
        let body = body.map(Value::to_string).unwrap_or_default();
        let request = request.body(Body::from(body)).unwrap();
        let answer = self.router.clone().oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let body = axum::body::to_bytes(answer.into_body(), 1 << 28).await;
        (
            status,
            serde_json::from_slice(&body.unwrap()).unwrap_or_default(),
        )
    }

    pub(crate) async fn get(&self, address: &str) -> (u16, Value) {
        self.send(&self.key, "GET", address, None).await
    }

    pub(crate) async fn post(&self, promotion: &Value) -> (u16, Value) {
        let answer = self.send(&self.key, "POST", "/promotions", Some(promotion));
        answer.await
    }

    pub(crate) async fn put(&self, id: &str, promotion: &Value) -> (u16, Value) {
        let address = format!("/promotions/{id}");
        self.send(&self.key, "PUT", &address, Some(promotion)).await
    }

    /// Adds codes to a promotion.
    pub(crate) async fn coupons(&self, promotion: &str, codes: Value) -> (u16, Value) {
        let address = format!("/promotions/{promotion}/coupons");
        self.send(&self.key, "POST", &address, Some(&codes)).await
    }

    pub(crate) async fn edit_coupon(&self, id: &str, coupon: &Value) -> (u16, Value) {
        let address = format!("/coupons/{id}");
        self.send(&self.key, "PUT", &address, Some(coupon)).await
    }

    /// A promotion in Europe that runs since an hour, if `more` says nothing else. Gives its ID.
    pub(crate) async fn add(&self, name: &str, more: Value) -> String {
        let mut promotion = json!({"market": "1", "name": name, "starts_at": in_hours(-1)});
        for (field, value) in more.as_object().unwrap() {
            promotion[field] = value.clone();
        }
        let (status, answer) = self.post(&promotion).await;
        assert_eq!(status, 200, "{answer}");
        answer["id"].as_str().unwrap().to_owned()
    }

    /// The answer for a cart in Europe. `more` is the rest of the address.
    pub(crate) async fn try_cart(&self, lines: &[(&str, u32)], more: &str) -> Value {
        let lines: Vec<_> = lines.iter().map(|(id, n)| format!("{id}:{n}")).collect();
        let lines = lines.join(",");
        let address = format!("/markets/1/discounts?lines={lines}{more}");
        let (status, answer) = self.get(&address).await;
        assert_eq!(status, 200, "{answer}");
        answer
    }

    /// The same as short texts. `Shirts 5.00 = 3.00 + 0 + 2.00` has the parts of the lines in their order, and
    /// `Mugs: no_products` does not count.
    pub(crate) async fn cart(&self, lines: &[(&str, u32)]) -> Vec<String> {
        short(&self.try_cart(lines, "").await)
    }
}

pub(crate) fn short(answer: &Value) -> Vec<String> {
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let lines = answer["lines"].as_array().unwrap();
    let discounts = answer["discounts"].as_array().unwrap().iter();
    let discounts = discounts.map(|discount| {
        let parts = discount["lines"].as_array().unwrap();
        let part = |line: &Value| {
            let own = parts.iter().find(|part| part["variant"] == line["variant"]);
            own.map_or("0".to_owned(), |part| text(&part["amount"]["amount"]))
        };
        let parts: Vec<_> = lines.iter().map(part).collect();
        let amount = text(&discount["amount"]["amount"]);
        format!(
            "{} {amount} = {}",
            text(&discount["name"]),
            parts.join(" + ")
        )
    });
    let others = answer["others"].as_array().unwrap().iter();
    let others = others.map(|one| format!("{}: {}", text(&one["name"]), text(&one["reason"])));
    discounts.chain(others).collect()
}

/// This many hours from now, as text.
pub(crate) fn in_hours(hours: i64) -> String {
    let time = Duration::from_secs(hours.unsigned_abs() * 3600);
    let now = SystemTime::now();
    let time = if hours < 0 { now - time } else { now + time };
    let text = serde_json::to_value(Time(time)).unwrap();
    text.as_str().unwrap().to_owned()
}

pub(crate) fn euro(amount: &str) -> Value {
    json!({"amount": amount, "currency": "EUR"})
}

/// The field and code of each mistake.
pub(crate) fn mistakes(answer: &Value) -> Vec<String> {
    let Some(problems) = answer["problems"].as_array() else {
        panic!("{answer}")
    };
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let problems = problems.iter();
    let problems = problems.map(|one| format!("{} {}", text(&one["field"]), text(&one["code"])));
    problems.collect()
}
