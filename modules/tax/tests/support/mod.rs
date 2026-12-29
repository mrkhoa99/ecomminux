//! A shop with prices and tax. The tests use it over HTTP, as clients do.

#![allow(dead_code, reason = "not every test file needs everything")]
#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use access::AccessControl;
use std::sync::atomic::{AtomicU64, Ordering};

use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use axum::body::Body;
use axum::http::Request;
use catalog::Catalog;
use catalog::api::{AddMarket, CreateProduct, SetProductState};
use customer::Customers;
use ecomminux_http::Api;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::api::Input;
use ecomminux_kernel::command::{Command, CommandError, Database};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use pricing::Pricing;
use pricing::api::SetBasePrices;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use tax::Taxes;
use tower::ServiceExt;

pub(crate) static TEST: Caller = Caller::system("test");

pub(crate) struct Shop {
    pub(crate) db: PgPool,
    pub(crate) database: Database,
    pub(crate) router: axum::Router,
    /// May do everything with tax.
    pub(crate) key: String,
}

/// The IDs of a product with one variant.
pub(crate) struct Sold {
    pub(crate) product: String,
    pub(crate) variant: String,
}

/// Europe is the market 1 with the euro, France and Belgium, and Japan is 2 with the yen.
pub(crate) async fn shop(db: &PgPool) -> Shop {
    shop_with(db, Vec::new()).await
}

pub(crate) async fn shop_with(db: &PgPool, more: Vec<Box<dyn Module>>) -> Shop {
    let mut modules: Vec<Box<dyn Module>> = vec![
        Box::new(AccessControl),
        Box::new(Taxes),
        Box::new(Pricing),
        Box::new(Customers),
        Box::new(Catalog),
    ];
    modules.extend(more);
    let registry = Registry::new(modules);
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
    shop.key = shop.app(&["tax.view", "tax.edit"]).await;
    for (code, currency, countries) in [("eu", "EUR", &["FR", "BE"][..]), ("jp", "JPY", &["JP"])] {
        let market =
            json!({"code": code, "name": code, "currency": currency, "countries": countries});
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

    /// An active product with one variant, and with a price in Europe if there is one.
    pub(crate) async fn sold(&self, sku: &str, price: &str) -> Sold {
        let product = json!({"name": sku, "variants": [{"sku": sku}]});
        let id = self.run::<CreateProduct>(product).await.unwrap().id;
        let active = json!({"id": id.to_string(), "version": "1", "state": "active"});
        self.run::<SetProductState>(active).await.unwrap();
        let sql = format!("SELECT id FROM catalog.variant WHERE product_id = {id}");
        let variant = self.number(&sql).await.to_string();
        if !price.is_empty() {
            let prices = json!([{"variant": variant, "price": euro(price)}]);
            let set = json!({"market": "1", "prices": prices});
            self.run::<SetBasePrices>(set).await.unwrap();
        }
        let product = id.to_string();
        Sold { product, variant }
    }

    pub(crate) async fn number(&self, sql: &str) -> i64 {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::query_scalar(sql).fetch_one(&self.db).await.unwrap()
    }

    /// What the change log has about tax, such as `country 1 created`.
    pub(crate) async fn changes(&self) -> Vec<String> {
        let sql = "SELECT substr(kind, 5) || ' ' || record_id || ' ' || action FROM kernel.change
             WHERE kind LIKE 'tax.%' ORDER BY id";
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
            .uri(format!("/v1/admin/tax{address}"))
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

    pub(crate) async fn put(&self, address: &str, body: &Value) -> (u16, Value) {
        self.send(&self.key, "PUT", address, Some(body)).await
    }

    /// The first rates of a country, such as `("standard", "20")`.
    pub(crate) async fn country(&self, country: &str, rates: &[(&str, &str)]) {
        let rate = |(class, percent): &(&str, &str)| json!({"class": class, "percent": percent});
        let rates: Vec<_> = rates.iter().map(rate).collect();
        let address = format!("/countries/{country}");
        let (status, answer) = self.put(&address, &json!({"rates": rates})).await;
        assert_eq!(status, 200, "{answer}");
    }

    /// The first settings of Europe. Without a class, shipping goes with the goods.
    pub(crate) async fn market(&self, prices_include_tax: bool, shipping_class: Option<&str>) {
        let settings =
            json!({"prices_include_tax": prices_include_tax, "shipping_class": shipping_class});
        let (status, answer) = self.put("/markets/1", &settings).await;
        assert_eq!(status, 200, "{answer}");
    }

    pub(crate) async fn class(&self, class: &str, products: &[&str]) -> (u16, Value) {
        let class = json!({"class": class, "products": products});
        self.put("/products", &class).await
    }

    /// The tax in Europe. `more` begins with the country, such as `FR&shipping=5`.
    pub(crate) async fn try_it(&self, lines: &[(&Sold, u32)], more: &str) -> Value {
        let lines: Vec<_> = lines
            .iter()
            .map(|(one, n)| format!("{}:{n}", one.variant))
            .collect();
        let address = format!("/markets/1/tax?lines={}&country={more}", lines.join(","));
        let (status, answer) = self.get(&address).await;
        assert_eq!(status, 200, "{answer}");
        answer
    }

    /// The same as short texts: `net + tax = gross` for each line with its rate, for shipping, for each rate and for all.
    pub(crate) async fn taxes(&self, lines: &[(&Sold, u32)], more: &str) -> Vec<String> {
        short(&self.try_it(lines, more).await)
    }
}

pub(crate) fn short(answer: &Value) -> Vec<String> {
    let sum = |own: &Value| {
        let part = |name: &str| own[name]["amount"].as_str().unwrap().to_owned();
        format!("{} + {} = {}", part("net"), part("tax"), part("gross"))
    };
    let with_rate = |name: &'static str| {
        let all = answer[name].as_array().unwrap().iter();
        all.map(move |one| format!("{name} {}%: {}", one["percent"].as_str().unwrap(), sum(one)))
    };
    let mut all: Vec<_> = with_rate("lines").collect();
    if answer["shipping"] != Value::Null {
        all.push(format!("shipping: {}", sum(&answer["shipping"])));
    }
    all.extend(with_rate("rates"));
    all.push(sum(answer));
    all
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
