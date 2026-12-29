//! A shop with everything that a cart needs. The tests use it over HTTP, as guests do.

#![allow(dead_code, reason = "not every test file needs everything")]
#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use access::AccessControl;
use std::sync::atomic::{AtomicU64, Ordering};

use access::api::{AddApp, CreateKey};
use axum::body::Body;
use axum::http::Request;
use cart::Carts;
use catalog::Catalog;
use catalog::api::{
    AddChannel, AddMarket, CreateProduct, DeliveryKind, EditChannel, EditMarket, SetProductState,
    Shipped, add_delivery_kind,
};
use customer::Customers;
use ecomminux_http::Api;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::api::Input;
use ecomminux_kernel::command::{Command, CommandError, Database};
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::{Module, Registry, Status, set_up};
use inventory::Inventory;
use inventory::api::{AddLocation, CorrectStock, SetMarketLocations};
use pricing::Pricing;
use pricing::api::SetBasePrices;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use tower::ServiceExt;

pub(crate) static TEST: Caller = Caller::system("test");

/// The texts of two guests, as from `POST /v1/kernel/visitors`.
pub(crate) const ANNA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(crate) const BEN: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

pub(crate) struct Shop {
    pub(crate) db: PgPool,
    pub(crate) database: Database,
    pub(crate) router: axum::Router,
}

struct GiftCards;

impl Module for GiftCards {
    fn name(&self) -> &'static str {
        "gift_cards"
    }
    fn hooks(&self) -> Vec<Hook> {
        let kind = DeliveryKind::new("gift_card", "A code, sent by email", Shipped::No);
        vec![add_delivery_kind(kind)]
    }
}

/// Europe is the market and the channel 1 with the euro, and Japan is 2 with the yen. Both are open, and are sent to from the
/// location 1.
pub(crate) async fn shop(db: &PgPool) -> Shop {
    shop_with(db, Vec::new()).await
}

pub(crate) async fn shop_with(db: &PgPool, more: Vec<Box<dyn Module>>) -> Shop {
    let mut modules: Vec<Box<dyn Module>> = vec![
        Box::new(AccessControl),
        Box::new(Carts),
        Box::new(Inventory),
        Box::new(Pricing),
        Box::new(Customers),
        Box::new(Catalog),
        Box::new(GiftCards),
    ];
    modules.extend(more);
    let registry = Registry::new(modules).unwrap();
    let options = db.connect_options();
    let status = Status::new(&registry);
    set_up(&registry, &options, &status).await.unwrap();
    sqlx::raw_sql(include_str!("../../../../tests/empty_shop.sql"))
        .execute(db)
        .await
        .unwrap();
    let database = Database::new((*options).clone(), &registry);
    let router = Api::new(&registry).unwrap().router(database.clone());
    let shop = Shop {
        db: db.clone(),
        database,
        router,
    };
    if shop.number("SELECT count(*) FROM catalog.market").await > 0 {
        return shop;
    }
    let location = json!({"code": "paris", "name": "Paris"});
    shop.run::<AddLocation>(location).await.unwrap();
    for (id, code, currency, country) in [("1", "eu", "EUR", "FR"), ("2", "jp", "JPY", "JP")] {
        let market =
            json!({"code": code, "name": code, "currency": currency, "countries": [country]});
        shop.run::<AddMarket>(market).await.unwrap();
        let channel = json!({"market": id, "code": format!("{code}_web"), "name": "Web"});
        shop.run::<AddChannel>(channel).await.unwrap();
        let open = json!({"id": id, "version": "1", "open": true});
        shop.run::<EditMarket>(open).await.unwrap();
        let open = json!({"channel": format!("{code}_web"), "version": "1", "open": true});
        shop.run::<EditChannel>(open).await.unwrap();
        let locations = json!({"market": id, "locations": ["1"]});
        shop.run::<SetMarketLocations>(locations).await.unwrap();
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

    /// An active product. Gives the ID of the product, and those of the variants.
    pub(crate) async fn product(&self, skus: &[&str]) -> (String, Vec<String>) {
        let variants = skus
            .iter()
            .map(|sku| json!({"sku": sku, "values": {"No": sku}}));
        let product = json!({"name": skus[0], "options": [{"name": "No", "values": skus}],
            "variants": variants.collect::<Vec<_>>()});
        self.add(product).await
    }

    pub(crate) async fn add(&self, product: Value) -> (String, Vec<String>) {
        let id = self.run::<CreateProduct>(product).await.unwrap().id;
        let active = json!({"id": id.to_string(), "version": "1", "state": "active"});
        self.run::<SetProductState>(active).await.unwrap();
        let sql =
            format!("SELECT id::text FROM catalog.variant WHERE product_id = {id} ORDER BY id");
        (id.to_string(), self.texts(&sql).await)
    }

    /// Sets the price in euros, for a variant that has none.
    pub(crate) async fn price(&self, variant: &str, amount: &str) {
        let price = json!({"amount": amount, "currency": "EUR"});
        let prices = json!({"market": "1", "prices": [{"variant": variant, "price": price}]});
        self.run::<SetBasePrices>(prices).await.unwrap();
    }

    /// Adds pieces to the shelf in Paris, or takes them away.
    pub(crate) async fn stock(&self, variant: &str, change: i32) {
        let changes = json!([{"variant": variant, "change": change}]);
        let changes = json!({"id": "1", "changes": changes, "reason": "other"});
        self.run::<CorrectStock>(changes).await.unwrap();
    }

    pub(crate) async fn number(&self, sql: &str) -> i64 {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::query_scalar(sql).fetch_one(&self.db).await.unwrap()
    }

    pub(crate) async fn texts(&self, sql: &str) -> Vec<String> {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::query_scalar(sql).fetch_all(&self.db).await.unwrap()
    }

    /// The change log of carts, such as `3 changed`.
    pub(crate) async fn log(&self) -> Vec<String> {
        let sql = "SELECT concat_ws(' ', record_id, action) FROM kernel.change
             WHERE kind = 'cart.cart' ORDER BY id";
        self.texts(sql).await
    }

    /// The key of a new app without any permission.
    pub(crate) async fn app(&self, name: &str) -> String {
        let name = name.to_owned();
        let caller = self
            .database
            .execute(&TEST, &AddApp { name })
            .await
            .unwrap();
        let create = CreateKey { caller, days: None };
        let key = self.database.execute(&TEST, &create).await.unwrap();
        key.reveal().to_owned()
    }

    /// `who` is a header with its value. `retry_key` is a new one if there is none.
    pub(crate) async fn request(
        &self,
        who: Option<(&str, &str)>,
        method: &str,
        address: &str,
        retry_key: Option<&str>,
        body: &Value,
    ) -> (u16, Value) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let address = format!("/v1/cart/channels/{address}");
        let mut request = Request::builder().method(method).uri(address);
        if let Some((name, value)) = who {
            request = request.header(name, value);
        }
        if method != "GET" {
            let next = format!("test-{}", NEXT.fetch_add(1, Ordering::Relaxed));
            request = request.header("Idempotency-Key", retry_key.unwrap_or(&next));
            request = request.header("Content-Type", "application/json");
        }
        let body = match body {
            Value::Null if method == "GET" => Body::empty(),
            // Every change needs a JSON object.
            Value::Null => Body::from("{}"),
            body => Body::from(body.to_string()),
        };
        let request = request.body(body).unwrap();
        let answer = self.router.clone().oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let body = axum::body::to_bytes(answer.into_body(), 1 << 24).await;
        (
            status,
            serde_json::from_slice(&body.unwrap()).unwrap_or_default(),
        )
    }

    /// A request of a guest.
    pub(crate) async fn send(
        &self,
        guest: &str,
        method: &str,
        address: &str,
        body: Value,
    ) -> (u16, Value) {
        let who = Some(("Visitor", guest));
        self.request(who, method, address, None, &body).await
    }

    /// Adds pieces in the channel `eu_web`.
    pub(crate) async fn put_in(&self, guest: &str, variant: &str, quantity: i64) -> (u16, Value) {
        let line = json!({"variant": variant, "quantity": quantity});
        self.send(guest, "POST", "eu_web/lines", line).await
    }

    /// The lines in the channel `eu_web`.
    pub(crate) async fn lines(&self, guest: &str) -> Vec<Value> {
        let (status, cart) = self.send(guest, "GET", "eu_web", Value::Null).await;
        assert_eq!(status, 200, "{cart}");
        cart["lines"].as_array().unwrap().clone()
    }

    /// The lines in the channel `eu_web`, such as `11 x 2`, and with the problem if there is one.
    pub(crate) async fn short(&self, guest: &str) -> Vec<String> {
        let lines = self.lines(guest).await.into_iter();
        let lines = lines.map(|line| {
            let mut text = format!(
                "{} x {}",
                line["variant"].as_str().unwrap(),
                line["quantity"]
            );
            if let Some(problem) = line["problem"].as_str() {
                text = format!("{text} {problem}");
            }
            if line["available"] != Value::Null {
                text = format!("{text} {}", line["available"]);
            }
            text
        });
        lines.collect()
    }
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
