//! A shop with the catalog and prices. The tests use it over HTTP, as clients do.

#![allow(dead_code, reason = "not every test file needs everything")]
#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use access::AccessControl;
use std::time::{Duration, SystemTime};

use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use axum::body::Body;
use axum::http::Request;
use catalog::Catalog;
use catalog::api::{AddChannel, AddMarket, CreateProduct, SetProductState};
use customer::Customers;
use ecomminux_http::Api;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::api::{Input, Time};
use ecomminux_kernel::command::{Command, CommandError, Database};
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::money::UnitPrice;
use ecomminux_kernel::{Module, Registry, Status, set_up};
use pricing::Pricing;
use pricing::api::{Calculated, PriceContext, UNIT_PRICE};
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
    /// May do everything with prices.
    pub(crate) key: String,
}

pub(crate) async fn empty_shop(db: &PgPool) -> Shop {
    empty_shop_with(db, Vec::new()).await
}

/// With more modules, in this order.
async fn empty_shop_with(db: &PgPool, rules: Vec<Rule>) -> Shop {
    let mut modules: Vec<Box<dyn Module>> = vec![
        Box::new(AccessControl),
        Box::new(Pricing),
        Box::new(Customers),
        Box::new(Catalog),
    ];
    for rule in rules {
        modules.push(Box::new(rule));
    }
    let registry = Registry::new(modules).unwrap();
    let options = db.connect_options();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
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
    shop.key = shop.app(&["pricing.view", "pricing.edit"]).await;
    shop
}

/// Europe is the market 1 with the euro, and Japan is 2 with the yen. Each has a channel. Nothing is open.
pub(crate) async fn shop(db: &PgPool) -> Shop {
    shop_with(db, Vec::new()).await
}

/// The same with rules for prices.
pub(crate) async fn shop_with(db: &PgPool, rules: Vec<Rule>) -> Shop {
    let shop = empty_shop_with(db, rules).await;
    for (code, currency, country) in [("eu", "EUR", "FR"), ("jp", "JPY", "JP")] {
        let market =
            json!({"code": code, "name": code, "currency": currency, "countries": [country]});
        let id = shop.run::<AddMarket>(market).await.unwrap().id.to_string();
        let channel = json!({"market": id, "code": format!("{code}_web"), "name": "Web"});
        shop.run::<AddChannel>(channel).await.unwrap();
    }
    shop
}

type Change = fn(&PriceContext, Calculated) -> Result<Calculated, CommandError>;

/// A module with one rule for prices.
#[derive(Clone, Copy)]
pub(crate) struct Rule(pub(crate) &'static str, pub(crate) Change);

impl Module for Rule {
    fn name(&self) -> &'static str {
        self.0
    }
    fn needs(&self) -> &'static [&'static str] {
        &["pricing"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::adjust(&UNIT_PRICE, self.1)]
    }
}

/// Rounds euros to 5 cents.
pub(crate) const FIVE_CENTS: Rule = Rule("swiss", |context, price| {
    if context.currency.code() != "EUR" {
        return Ok(price);
    }
    let micros = (price.price().micros() + 25_000) / 50_000 * 50_000;
    let rounded = UnitPrice::from_micros(micros, context.currency);
    Ok(price.change(rounded, "swiss.five_cents"))
});

/// 10% less from 10 pieces on.
pub(crate) const TEN_PERCENT: Rule = Rule("wholesale", |context, price| {
    if context.quantity < 10 {
        return Ok(price);
    }
    let less = UnitPrice::from_micros(price.price().micros() / 10 * 9, context.currency);
    Ok(price.change(less, "wholesale.ten_percent"))
});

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

    /// An active product with these SKUs. Gives the ID of the product, and those of the variants.
    pub(crate) async fn product(&self, skus: &[&str]) -> (String, Vec<String>) {
        let variants = skus
            .iter()
            .map(|sku| json!({"sku": sku, "values": {"No": sku}}));
        let product = json!({"name": skus[0], "options": [{"name": "No", "values": skus}],
            "variants": variants.collect::<Vec<_>>()});
        let id = self
            .run::<CreateProduct>(product)
            .await
            .unwrap()
            .id
            .to_string();
        let active = json!({"id": id, "version": "1", "state": "active"});
        self.run::<SetProductState>(active).await.unwrap();
        let sql =
            format!("SELECT id::text FROM catalog.variant WHERE product_id = {id} ORDER BY id");
        (id, self.texts(&sql).await)
    }

    pub(crate) async fn number(&self, sql: &str) -> i64 {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::query_scalar(sql).fetch_one(&self.db).await.unwrap()
    }

    /// The first texts of all rows.
    pub(crate) async fn texts(&self, sql: &str) -> Vec<String> {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::query_scalar(sql).fetch_all(&self.db).await.unwrap()
    }

    /// The variants in the change log of prices, in its order.
    pub(crate) async fn changes(&self) -> Vec<String> {
        let sql = "SELECT record_id::text || ' ' || action FROM kernel.change
             WHERE kind = 'pricing.variant' ORDER BY id";
        self.texts(sql).await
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
        key: Option<&str>,
        method: &str,
        address: &str,
        kind: &str,
        body: String,
    ) -> (u16, String) {
        // The rest is for staff.
        let is_public = address.starts_with("/channels/");
        let group = if is_public { "" } else { "/admin" };
        let mut request = Request::builder()
            .method(method)
            .uri(format!("/v1{group}/pricing{address}"));
        if let Some(key) = key {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        if method != "GET" {
            request = request.header("Content-Type", kind);
        }
        // A load does not allow it.
        if method != "GET" && kind == "application/json" {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            request = request.header("Idempotency-Key", format!("test-{next}"));
        }
        let request = request.body(Body::from(body)).unwrap();
        let answer = self.router.clone().oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let body = axum::body::to_bytes(answer.into_body(), 1 << 28).await;
        (status, String::from_utf8(body.unwrap().to_vec()).unwrap())
    }

    pub(crate) async fn get(&self, address: &str) -> (u16, Value) {
        let kind = "application/json";
        let answer = self.send(Some(&self.key), "GET", address, kind, String::new());
        let (status, body) = answer.await;
        (status, serde_json::from_str(&body).unwrap())
    }

    /// Sets prices in a market.
    pub(crate) async fn set(&self, market: &str, prices: Value) -> (u16, Value) {
        let (address, kind) = (format!("/markets/{market}/base-prices"), "application/json");
        let body = json!({"prices": prices}).to_string();
        let answer = self.send(Some(&self.key), "PUT", &address, kind, body);
        let (status, body) = answer.await;
        (status, serde_json::from_str(&body).unwrap())
    }

    /// Loads a file. Gives a short text for each line, and the totals.
    pub(crate) async fn load(&self, lines: &[Value]) -> (Vec<Value>, Value) {
        let lines: Vec<_> = lines.iter().map(Value::to_string).collect();
        let kind = "application/jsonl";
        let answer = self.send(
            Some(&self.key),
            "POST",
            "/base-prices",
            kind,
            lines.join("\n"),
        );
        let (status, body) = answer.await;
        assert_eq!(status, 200, "{body}");
        let read = |line| serde_json::from_str(line).unwrap();
        let mut answers: Vec<Value> = body.lines().map(read).collect();
        let end = answers.pop().unwrap();
        (answers, end["end"].clone())
    }

    /// The prices of a product as short texts, such as `A eu 19.90 EUR`.
    pub(crate) async fn prices(&self, product: &str) -> Vec<String> {
        let (status, answer) = self.get(&format!("/products/{product}/base-prices")).await;
        assert_eq!(status, 200, "{answer}");
        let mut all = Vec::new();
        for variant in answer["variants"].as_array().unwrap() {
            for price in variant["prices"].as_array().unwrap() {
                let text = |value: &Value| value.as_str().unwrap().to_owned();
                let amount = text(&price["price"]["amount"]);
                let currency = text(&price["price"]["currency"]);
                let (sku, market) = (text(&variant["sku"]), text(&price["market"]));
                all.push(format!("{sku} {market} {amount} {currency}"));
            }
        }
        all
    }

    /// The SKUs without a price.
    pub(crate) async fn missing(&self, market: &str) -> Vec<String> {
        let (status, answer) = self.get(&format!("/markets/{market}/missing-prices")).await;
        assert_eq!(status, 200, "{answer}");
        let items = answer["items"].as_array().unwrap().iter();
        items
            .map(|item| item["sku"].as_str().unwrap().to_owned())
            .collect()
    }

    /// Sends JSON.
    pub(crate) async fn change(&self, method: &str, address: &str, body: Value) -> (u16, Value) {
        let kind = "application/json";
        let answer = self.send(Some(&self.key), method, address, kind, body.to_string());
        let (status, body) = answer.await;
        (status, serde_json::from_str(&body).unwrap())
    }

    /// A new list in Europe. Gives its ID.
    pub(crate) async fn list(&self, starts_at: Option<&str>, ends_at: Option<&str>) -> String {
        self.list_for(Value::Null, starts_at, ends_at).await
    }

    /// The same for a group of customers.
    pub(crate) async fn list_for(
        &self,
        group: Value,
        starts_at: Option<&str>,
        ends_at: Option<&str>,
    ) -> String {
        let mut list = json!({"market": "1", "name": "List", "group": group});
        for (field, time) in [("starts_at", starts_at), ("ends_at", ends_at)] {
            if let Some(time) = time {
                list[field] = json!(time);
            }
        }
        let (status, answer) = self.change("POST", "/price-lists", list).await;
        assert_eq!(status, 200, "{answer}");
        answer["id"].as_str().unwrap().to_owned()
    }

    /// Changes the period of a list.
    pub(crate) async fn plan(
        &self,
        list: &str,
        starts_at: Option<&str>,
        ends_at: Option<&str>,
    ) -> (u16, Value) {
        let version = format!("SELECT version FROM pricing.price_list WHERE id = {list}");
        let version = self.number(&version).await.to_string();
        let mut edit = json!({"version": version, "name": "List"});
        for (field, time) in [("starts_at", starts_at), ("ends_at", ends_at)] {
            if let Some(time) = time {
                edit[field] = json!(time);
            }
        }
        self.change("PUT", &format!("/price-lists/{list}"), edit)
            .await
    }

    /// Sets one price of a list, or removes it, whatever was there before.
    pub(crate) async fn in_list(&self, list: &str, variant: &str, quantity: u32, price: Value) {
        let version = format!(
            "SELECT coalesce(max(version), 0) FROM pricing.list_price
             WHERE list_id = {list} AND variant_id = {variant} AND quantity = {quantity}"
        );
        let mut one = json!({"variant": variant, "quantity": quantity, "price": price});
        let version = self.number(&version).await;
        if version > 0 {
            one["version"] = json!(version.to_string());
        }
        let address = format!("/price-lists/{list}/prices");
        let (status, answer) = self.change("PUT", &address, json!({"prices": [one]})).await;
        assert_eq!(status, 200, "{answer}");
    }

    /// Sets a base price in Europe, or removes it, whatever was there before.
    pub(crate) async fn base(&self, variant: &str, price: Value) {
        let version = format!(
            "SELECT coalesce(max(version), 0) FROM pricing.base_price
             WHERE market_id = 1 AND variant_id = {variant}"
        );
        let mut one = json!({"variant": variant, "price": price});
        let version = self.number(&version).await;
        if version > 0 {
            one["version"] = json!(version.to_string());
        }
        let (status, answer) = self.set("1", json!([one])).await;
        assert_eq!(status, 200, "{answer}");
    }

    /// The price in Europe as a short text, such as `7.00 list 3 former 9.00`. `more` is the rest of the address.
    pub(crate) async fn price(&self, variant: &str, more: &str) -> String {
        let address = format!("/markets/1/variants/{variant}/price?{more}");
        let (status, answer) = self.get(&address).await;
        assert_eq!(status, 200, "{answer}");
        let Some(amount) = answer["price"]["amount"].as_str() else {
            return "none".to_owned();
        };
        let mut text = amount.to_owned();
        if let Some(list) = answer["list"].as_str() {
            text += &format!(" list {list}");
        }
        if let Some(former) = answer["former"]["amount"].as_str() {
            text += &format!(" former {former}");
        }
        text
    }

    /// The start of a list, as it must be sent to keep it.
    pub(crate) async fn start_of(&self, list: &str) -> String {
        let sql = format!(
            "SELECT to_char(starts_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"')
             FROM pricing.price_list WHERE id = {list}"
        );
        self.texts(&sql).await.remove(0)
    }

    /// Moves everything into the past, as if this time had gone by.
    pub(crate) async fn wait(&self, time: &str) {
        let sql = format!(
            "UPDATE pricing.base_price SET since = since - interval '{time}';
             UPDATE pricing.price_list SET since = since - interval '{time}',
                 starts_at = starts_at - interval '{time}', ends_at = ends_at - interval '{time}';
             UPDATE pricing.list_price SET since = since - interval '{time}';
             UPDATE pricing.past_price SET counted_from = counted_from - interval '{time}',
                 counted_until = counted_until - interval '{time}'"
        );
        let sql = sqlx::raw_sql(AssertSqlSafe(sql));
        sql.execute(&self.db).await.unwrap();
    }
}

/// This many hours from now, as text.
pub(crate) fn in_hours(hours: i64) -> String {
    text(in_minutes(hours * 60))
}

pub(crate) fn in_minutes(minutes: i64) -> SystemTime {
    let time = Duration::from_secs(minutes.unsigned_abs() * 60);
    let now = SystemTime::now();
    if minutes < 0 { now - time } else { now + time }
}

pub(crate) fn text(time: SystemTime) -> String {
    let text = serde_json::to_value(Time(time)).unwrap();
    text.as_str().unwrap().to_owned()
}

pub(crate) fn euro(amount: &str) -> Value {
    json!({"amount": amount, "currency": "EUR"})
}

pub(crate) fn yen(amount: &str) -> Value {
    json!({"amount": amount, "currency": "JPY"})
}

/// The field and code of each mistake.
pub(crate) fn mistakes(answer: &Value) -> Vec<(String, String)> {
    let Some(problems) = answer["problems"].as_array() else {
        panic!("{answer}")
    };
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    problems
        .iter()
        .map(|problem| (text(&problem["field"]), text(&problem["code"])))
        .collect()
}

pub(crate) fn mistake(field: &str, code: &str) -> (String, String) {
    (field.to_owned(), code.to_owned())
}
