//! A shop with everything that the checkout needs. The tests use it over HTTP, as guests do.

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
use checkout::Checkout;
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
use promotion::Promotions;
use promotion::api::{AddCoupons, AddPromotion};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use shipping::Shipping;
use shipping::api::AddMethod;
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use tax::Taxes;
use tax::api::{SetTaxRates, SetTaxSettings};
use tower::ServiceExt;

pub(crate) static TEST: Caller = Caller::system("test");

/// The texts of two guests, as from `POST /v1/kernel/visitors`.
pub(crate) const ANNA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(crate) const BEN: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

pub(crate) struct Shop {
    pub(crate) db: PgPool,
    pub(crate) database: Database,
    pub(crate) router: axum::Router,
    pub(crate) registry: Registry,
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
        Box::new(Checkout),
        Box::new(Carts),
        Box::new(Promotions),
        Box::new(Shipping),
        Box::new(Taxes),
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
        registry,
    };
    if shop.number("SELECT count(*) FROM catalog.market").await > 0 {
        return shop;
    }
    let location = json!({"code": "paris", "name": "Paris"});
    shop.run::<AddLocation>(location).await.unwrap();
    for (id, code, currency, countries) in [
        ("1", "eu", "EUR", &["FR", "BE"][..]),
        ("2", "jp", "JPY", &["JP"]),
    ] {
        let market =
            json!({"code": code, "name": code, "currency": currency, "countries": countries});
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

    /// An active product with one variant in stock. `more` is added to the variant.
    pub(crate) async fn sold(&self, sku: &str, price: &str, more: Value) -> String {
        let mut variant = json!({"sku": sku});
        for (name, value) in more.as_object().into_iter().flatten() {
            variant[name] = value.clone();
        }
        let product = json!({"name": sku, "variants": [variant]});
        let id = self.run::<CreateProduct>(product).await.unwrap().id;
        let active = json!({"id": id.to_string(), "version": "1", "state": "active"});
        self.run::<SetProductState>(active).await.unwrap();
        let sql = format!("SELECT id::text FROM catalog.variant WHERE product_id = {id}");
        let variant = self.texts(&sql).await.remove(0);
        if !price.is_empty() {
            self.price(&variant, price, Value::Null).await;
        }
        if more["delivery"] == Value::Null {
            let changes = json!([{"variant": variant, "change": 1000}]);
            let changes = json!({"id": "1", "changes": changes, "reason": "other"});
            self.run::<CorrectStock>(changes).await.unwrap();
        }
        variant
    }

    pub(crate) async fn price(&self, variant: &str, price: &str, version: Value) {
        let price = json!([{"variant": variant, "price": euro(price), "version": version}]);
        let prices = json!({"market": "1", "prices": price});
        self.run::<SetBasePrices>(prices).await.unwrap();
    }

    /// France has 20%, and 5.5% for books. Standard costs EUR 5.00 and express EUR 12.00. Belgium has no tax rates.
    pub(crate) async fn ready(&self, prices_include_tax: bool) {
        let rates =
            json!([{"class": "standard", "percent": "20"}, {"class": "books", "percent": "5.5"}]);
        let rates = json!({"country": "FR", "rates": rates});
        self.run::<SetTaxRates>(rates).await.unwrap();
        let settings = json!({"market": "1", "prices_include_tax": prices_include_tax, "shipping_class": "standard"});
        self.run::<SetTaxSettings>(settings).await.unwrap();
        self.method("standard", "5", json!({})).await;
        self.method("express", "12", json!({})).await;
    }

    /// A shipping method for any weight.
    pub(crate) async fn method(&self, code: &str, price: &str, more: Value) {
        let mut method = json!({"market": "1", "code": code, "name": format!("By {code}"), "active": true,
            "rates": [{"price": euro(price)}]});
        for (name, value) in more.as_object().unwrap() {
            method[name] = value.clone();
        }
        self.run::<AddMethod>(method).await.unwrap();
    }

    /// A promotion that is running, with these codes if there are any.
    pub(crate) async fn promotion(
        &self,
        name: &str,
        percent: &str,
        codes: &[&str],
        uses: Option<u32>,
    ) -> Vec<i64> {
        let promotion = json!({"market": "1", "name": name, "percent": percent, "combines": true,
            "needs_code": !codes.is_empty(), "starts_at": "2020-01-01T00:00:00Z"});
        let id = self.run::<AddPromotion>(promotion).await.unwrap().id;
        if codes.is_empty() {
            return Vec::new();
        }
        let coupons = json!({"id": id.to_string(), "codes": codes, "uses": uses});
        let saved = self.run::<AddCoupons>(coupons).await.unwrap();
        saved.coupons.iter().map(|coupon| coupon.id).collect()
    }

    pub(crate) async fn number(&self, sql: &str) -> i64 {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::query_scalar(sql).fetch_one(&self.db).await.unwrap()
    }

    pub(crate) async fn texts(&self, sql: &str) -> Vec<String> {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::query_scalar(sql).fetch_all(&self.db).await.unwrap()
    }

    /// The change log of choices, such as `3 changed`.
    pub(crate) async fn log(&self) -> Vec<String> {
        let sql = "SELECT concat_ws(' ', record_id, action) FROM kernel.change
             WHERE kind = 'checkout.choice' ORDER BY id";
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
        let address = format!("/v1/{address}");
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

    /// Adds pieces to the cart in the channel `eu_web`.
    pub(crate) async fn put_in(&self, guest: &str, variant: &str, quantity: i64) {
        let line = json!({"variant": variant, "quantity": quantity});
        let (status, answer) = self
            .send(guest, "POST", "cart/channels/eu_web/lines", line)
            .await;
        assert_eq!(status, 200, "{answer}");
    }

    /// Changes a choice in the channel `eu_web`, such as `codes`.
    pub(crate) async fn put(&self, guest: &str, what: &str, body: Value) -> (u16, Value) {
        let address = format!("checkout/channels/eu_web/{what}");
        self.send(guest, "PUT", &address, body).await
    }

    /// The same, and it must be saved.
    pub(crate) async fn choose(&self, guest: &str, what: &str, body: Value) {
        assert_eq!(
            self.put(guest, what, body).await,
            (200, json!({"changed": true}))
        );
    }

    /// Paris and the method standard.
    pub(crate) async fn to_paris(&self, guest: &str) {
        self.choose(
            guest,
            "address",
            json!({"country": "FR", "postcode": "75001"}),
        )
        .await;
        self.choose(guest, "shipping_method", json!({"method": "standard"}))
            .await;
    }

    pub(crate) async fn read(&self, guest: &str) -> Value {
        let (status, answer) = self
            .send(guest, "GET", "checkout/channels/eu_web", Value::Null)
            .await;
        assert_eq!(status, 200, "{answer}");
        answer
    }

    /// Such as `100.00 - 10.00 + 5.00 = 95.00, tax 15.83`, with `?` for what is not known, and then what is missing.
    pub(crate) async fn sum(&self, guest: &str) -> String {
        short(&self.read(guest).await)
    }
}

pub(crate) fn short(answer: &Value) -> String {
    let text = |name: &str| answer[name]["amount"].as_str().unwrap_or("?").to_owned();
    let mut sum = format!(
        "{} - {} + {} = {}, tax {}",
        text("goods"),
        text("discount"),
        text("shipping"),
        text("total"),
        text("tax")
    );
    for missing in answer["missing"].as_array().unwrap() {
        sum = format!("{sum}, {}", missing.as_str().unwrap());
    }
    sum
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
