//! A shop with the catalog and the product index.

#![allow(dead_code, reason = "not every test file needs everything")]
#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

pub(crate) mod edits;

use access::AccessControl;
use std::time::{Duration, Instant, SystemTime};

use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use axum::body::Body;
use axum::http::Request;
use catalog::Catalog;
use catalog::api::{
    AddAttribute, AddCategory, AddChannel, AddMarket, CreateProduct, PRODUCT_IMAGE, PlaceProducts,
    SetProductState,
};
use customer::Customers;
use ecomminux_http::Api;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::api::{Input, Time};
use ecomminux_kernel::cache::Cache;
use ecomminux_kernel::command::{Command, CommandError, Database};
use ecomminux_kernel::index::{Indexer, Taken};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use pricing::Pricing;
use pricing::api::{AddPriceList, EditPriceList, SetBasePrices, SetListPrices};
use search::Search;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use tower::ServiceExt;

pub(crate) static TEST: Caller = Caller::system("test");

pub(crate) struct Shop {
    pub(crate) db: PgPool,
    pub(crate) database: Database,
    pub(crate) registry: Registry,
    pub(crate) router: axum::Router,
}

pub(crate) async fn shop(db: &PgPool) -> Shop {
    shop_with(db, Vec::new()).await
}

/// With more modules, in this order.
pub(crate) async fn shop_with(db: &PgPool, more: Vec<Box<dyn Module>>) -> Shop {
    let shop = new_shop(db, more).await;
    sqlx::raw_sql(include_str!("../../../../tests/empty_shop.sql"))
        .execute(db)
        .await
        .unwrap();
    shop
}

/// With the market, the channel and the language that every new shop has.
pub(crate) async fn new_shop(db: &PgPool, more: Vec<Box<dyn Module>>) -> Shop {
    let mut modules: Vec<Box<dyn Module>> = vec![
        Box::new(AccessControl),
        Box::new(Search),
        Box::new(Pricing),
        Box::new(Customers),
        Box::new(Catalog),
    ];
    modules.extend(more);
    let registry = Registry::new(modules).unwrap();
    let options = db.connect_options();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    let database = Database::new((*options).clone(), &registry);
    let router = Api::new(&registry).unwrap().router(database.clone());
    Shop {
        db: db.clone(),
        database,
        registry,
        router,
    }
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

    /// Takes the index without a worker.
    pub(crate) async fn indexer(&self) -> Box<Indexer> {
        match self.registry.indexes()[0].take(&self.database).await {
            Ok(Taken::Yes(indexer)) => indexer,
            other => panic!("{other:?}"),
        }
    }

    pub(crate) async fn sql(&self, sql: &str) {
        sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
            .execute(&self.db)
            .await
            .unwrap();
    }

    pub(crate) async fn number(&self, sql: &str) -> i64 {
        sqlx::query_scalar(AssertSqlSafe(sql.to_owned()))
            .fetch_one(&self.db)
            .await
            .unwrap()
    }

    /// The first texts of all rows.
    pub(crate) async fn texts(&self, sql: &str) -> Vec<String> {
        sqlx::query_scalar(AssertSqlSafe(sql.to_owned()))
            .fetch_all(&self.db)
            .await
            .unwrap()
    }

    /// Everything in one place of the index, or in the one that is read.
    pub(crate) async fn content(&self, slot: Option<i64>) -> Vec<String> {
        let slot = match slot {
            Some(slot) => slot,
            None => self.slot().await,
        };
        let mut all = Vec::new();
        for table in ["product", "variant", "product_category"] {
            let sql = format!(
                "SELECT '{table} ' || (to_jsonb(t) - 'slot')::text FROM search.{table} t
                 WHERE slot = {slot} ORDER BY 1"
            );
            all.extend(self.texts(&sql).await);
        }
        // Only from now on, because a new place does not have what is over.
        for table in ["price", "variant_price"] {
            let sql = format!(
                "SELECT '{table} ' || (to_jsonb(t) - 'slot' || jsonb_build_object(
                     'starts_at', CASE WHEN starts_at > now() THEN starts_at END))::text
                 FROM search.{table} t WHERE slot = {slot} AND ends_at > now() ORDER BY 1"
            );
            all.extend(self.texts(&sql).await);
        }
        all
    }

    pub(crate) async fn slot(&self) -> i64 {
        self.number("SELECT slot::bigint FROM kernel.index_state")
            .await
    }

    /// The key of a new app with this permission.
    pub(crate) async fn app(&self, permission: &str) -> String {
        let name = format!("App {permission}");
        let add = AddApp { name: name.clone() };
        let caller = self.database.execute(&TEST, &add).await.unwrap();
        let permissions = vec![permission.to_owned()];
        let role = AddRole { name, permissions };
        let role = self.database.execute(&TEST, &role).await.unwrap();
        let give = GiveRole { caller, role };
        self.database.execute(&TEST, &give).await.unwrap();
        let create = CreateKey { caller, days: None };
        let key = self.database.execute(&TEST, &create).await.unwrap();
        key.reveal().to_owned()
    }

    /// The same shop with a cache in front of its answers.
    pub(crate) async fn cached(&self) -> Cached {
        let cache = Cache::new(50_000_000);
        let options = (*self.db.connect_options()).clone();
        let database = Database::new(options, &self.registry).with_cache(cache.clone());
        let router = Api::new(&self.registry).unwrap().router(database.clone());
        let mut end = self.db.close_event();
        let follow = cache.clone();
        // It ends with the test, so that the database can be removed.
        tokio::spawn(async move { end.do_until(follow.follow(&database)).await });
        while !cache.status().works {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        Cached { cache, router }
    }

    async fn variant(&self, sku: &str) -> String {
        let sql = format!("SELECT id::text FROM catalog.variant WHERE sku = '{sku}'");
        self.texts(&sql).await.remove(0)
    }

    /// Sets the base price of an SKU, or removes it, whatever was there before.
    pub(crate) async fn price(&self, market: i64, sku: &str, amount: Option<&str>) {
        let variant = self.variant(sku).await;
        let sql = format!(
            "SELECT version::text FROM pricing.base_price
             WHERE market_id = {market} AND variant_id = {variant}"
        );
        let version = self.texts(&sql).await.pop();
        let price = amount.map(|amount| money(market, amount));
        let one = json!({"variant": variant, "price": price, "version": version});
        let json = json!({"market": market.to_string(), "prices": [one]});
        self.run::<SetBasePrices>(json).await.unwrap();
    }

    /// Adds a price list, which counts from and until these times. Gives its ID.
    pub(crate) async fn price_list(
        &self,
        market: i64,
        period: (Option<SystemTime>, Option<SystemTime>),
    ) -> i64 {
        let (starts_at, ends_at) = (period.0.map(Time), period.1.map(Time));
        let json = json!({"market": market.to_string(), "name": "Sale", "starts_at": starts_at,
            "ends_at": ends_at});
        self.run::<AddPriceList>(json).await.unwrap().id
    }

    pub(crate) async fn edit_price_list(
        &self,
        id: i64,
        name: &str,
        period: (Option<SystemTime>, Option<SystemTime>),
    ) {
        let sql = format!("SELECT version::text FROM pricing.price_list WHERE id = {id}");
        let version = self.texts(&sql).await.remove(0);
        let (starts_at, ends_at) = (period.0.map(Time), period.1.map(Time));
        let json = json!({"id": id.to_string(), "version": version, "name": name,
            "starts_at": starts_at, "ends_at": ends_at});
        self.run::<EditPriceList>(json).await.unwrap();
    }

    /// Sets the price of an SKU in a list of the market 1, or removes it, from this many pieces on.
    pub(crate) async fn in_list(&self, list: i64, sku: &str, pieces: u32, amount: Option<&str>) {
        let variant = self.variant(sku).await;
        let sql = format!(
            "SELECT version::text FROM pricing.list_price
             WHERE list_id = {list} AND variant_id = {variant} AND quantity = {pieces}"
        );
        let version = self.texts(&sql).await.pop();
        let price = amount.map(|amount| money(1, amount));
        let one = json!({"variant": variant, "quantity": pieces, "price": price,
            "version": version});
        let json = json!({"id": list.to_string(), "prices": [one]});
        self.run::<SetListPrices>(json).await.unwrap();
    }

    /// Asks over HTTP.
    pub(crate) async fn get(&self, key: Option<&str>, address: &str) -> (u16, Value) {
        ask(&self.router, key, address).await
    }
}

pub(crate) struct Cached {
    cache: Cache,
    router: axum::Router,
}

impl Cached {
    /// The answer, and whether it was kept.
    pub(crate) async fn get(&self, address: &str) -> ((u16, Value), bool) {
        let before = self.cache.status().found;
        let answer = ask(&self.router, None, address).await;
        (answer, self.cache.status().found > before)
    }
}

async fn ask(router: &axum::Router, key: Option<&str>, address: &str) -> (u16, Value) {
    let mut request = Request::get(format!("/v1{address}"));
    if let Some(key) = key {
        request = request.header("Authorization", format!("Bearer {key}"));
    }
    let request = request.body(Body::empty()).unwrap();
    let answer = router.clone().oneshot(request).await.unwrap();
    let status = answer.status().as_u16();
    let body = axum::body::to_bytes(answer.into_body(), 1 << 20)
        .await
        .unwrap();
    let mut body: Value = serde_json::from_slice(&body).unwrap_or(json!(null));
    // Each error has its own.
    if let Some(error) = body.as_object_mut() {
        error.remove("request_id");
    }
    (status, body)
}

/// The market 1 has the euro in all tests, and the market 2 the yen in those about prices.
pub(crate) fn money(market: i64, amount: &str) -> Value {
    json!({"amount": amount, "currency": if market == 1 { "EUR" } else { "JPY" }})
}

/// Does everything that is to do now.
pub(crate) async fn work(indexer: &mut Indexer) -> Duration {
    let begin = Instant::now();
    while indexer.step().await.unwrap() {}
    begin.elapsed()
}

/// A value for an address.
pub(crate) fn encode(value: &str) -> String {
    let is_safe = |byte: &u8| byte.is_ascii_alphanumeric();
    let encode = |byte: u8| match is_safe(&byte) {
        true => char::from(byte).to_string(),
        false => format!("%{byte:02X}"),
    };
    value.bytes().map(encode).collect()
}

/// Always the same numbers for the same seed.
pub(crate) struct Random(pub(crate) u64);

impl Random {
    /// From 0 to below `end`.
    pub(crate) fn below(&mut self, end: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % end
    }

    pub(crate) fn chance(&mut self, one_in: u64) -> bool {
        self.below(one_in) == 0
    }

    pub(crate) fn one_of<'a>(&mut self, all: &[&'a str]) -> &'a str {
        all[usize::try_from(self.below(all.len() as u64)).unwrap()]
    }

    /// An ID that may exist.
    pub(crate) fn id(&mut self, most: u64) -> String {
        (self.below(most) + 1).to_string()
    }
}

/// An open market with an open channel, and attributes of all kinds. `margin` is private.
pub(crate) async fn open_shop(db: &PgPool) -> Shop {
    open_shop_with(db, Vec::new()).await
}

/// With more modules, in this order.
pub(crate) async fn open_shop_with(db: &PgPool, more: Vec<Box<dyn Module>>) -> Shop {
    let shop = shop_with(db, more).await;
    let market = json!({"code": "eu", "name": "EU", "currency": "EUR", "countries": ["FR"],
        "open": true});
    shop.run::<AddMarket>(market).await.unwrap();
    let channel = json!({"market": "1", "code": "web", "name": "Web", "open": true});
    shop.run::<AddChannel>(channel).await.unwrap();
    let choices = json!([{"code": "leather", "name": "Leather"}, {"code": "wood", "name": "Wood"},
        {"code": "steel", "name": "Steel"}]);
    for (code, owner, kind, public) in [
        ("material", "product", "choice", true),
        ("rooms", "product", "choices", true),
        ("width", "product", "number", true),
        ("made_on", "product", "date", true),
        ("foldable", "product", "yes_no", true),
        ("care", "product", "text", true),
        ("margin", "product", "number", false),
        ("weight", "variant", "number", true),
    ] {
        let mut json = json!({"code": code, "name": code, "owner": owner, "kind": kind,
            "public": public});
        if kind.starts_with("choice") {
            json["choices"] = choices.clone();
        }
        shop.run::<AddAttribute>(json).await.unwrap();
    }
    shop
}

/// An active product with one variant.
pub(crate) async fn product(shop: &Shop, name: &str, attributes: Value) -> i64 {
    let sku = name.replace(' ', "-").to_uppercase();
    let json = json!({"name": name, "attributes": attributes, "variants": [{"sku": sku}]});
    active(shop, json).await
}

pub(crate) async fn active(shop: &Shop, json: Value) -> i64 {
    let id = shop.run::<CreateProduct>(json).await.unwrap().id;
    let json = json!({"id": id.to_string(), "version": "1", "state": "active"});
    shop.run::<SetProductState>(json).await.unwrap();
    id
}

pub(crate) async fn category(
    shop: &Shop,
    name: &str,
    parent: Option<i64>,
    products: &[i64],
) -> i64 {
    let parent = parent.map(|id| id.to_string());
    let json = json!({"name": name, "parent": parent, "visible": true});
    let id = shop.run::<AddCategory>(json).await.unwrap().id;
    let products: Vec<_> = products.iter().map(ToString::to_string).collect();
    if !products.is_empty() {
        let json = json!({"id": id.to_string(), "put": products});
        shop.run::<PlaceProducts>(json).await.unwrap();
    }
    id
}

pub(crate) async fn ready(shop: &Shop) -> Box<Indexer> {
    let mut indexer = shop.indexer().await;
    work(&mut indexer).await;
    indexer
}

/// The ID of a new file.
pub(crate) async fn photo(shop: &Shop) -> i64 {
    let (db, kind) = (&shop.database, &PRODUCT_IMAGE);
    let file = db.begin_file(&TEST, kind, "a.jpg").await.unwrap();
    let done = db.finish_file(&TEST, file.id, "image/jpeg", 9, &[7; 32], Some((800, 600)));
    done.await.unwrap().id
}
