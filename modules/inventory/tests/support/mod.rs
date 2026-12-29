//! A shop with the catalog and stock. The tests use it over HTTP, as clients do.

#![allow(dead_code, reason = "not every test file needs everything")]
#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use access::AccessControl;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use axum::body::Body;
use axum::http::Request;
use catalog::Catalog;
use catalog::api::{
    AddMarket, CreateProduct, DeliveryKind, SetProductState, Shipped, add_delivery_kind,
};
use ecomminux_http::Api;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::api::Input;
use ecomminux_kernel::command::{Command, CommandError, Database};
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::{Module, Registry, Status, set_up};
use inventory::Inventory;
use inventory::api::{ReleaseStock, ReserveStock, ShipStock, StockLine};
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
    /// May do everything with stock.
    pub(crate) key: String,
}

/// Paris is the location 1, and Lyon is 2.
pub(crate) async fn shop(db: &PgPool) -> Shop {
    let shop = empty_shop(db).await;
    for (code, name) in [("paris", "Paris"), ("lyon", "Lyon")] {
        let location = json!({"code": code, "name": name});
        let (status, answer) = shop.send("POST", "/locations", &location).await;
        assert_eq!(status, 200, "{answer}");
    }
    shop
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

/// Also has Tokyo as the location 3, and two markets. Europe is 1 and sells from Paris and then Lyon. Japan is 2 and sells from Tokyo.
pub(crate) async fn selling_shop(db: &PgPool) -> Shop {
    let shop = shop(db).await;
    let tokyo = json!({"code": "tokyo", "name": "Tokyo"});
    shop.send("POST", "/locations", &tokyo).await;
    for (code, currency, country) in [("eu", "EUR", "FR"), ("jp", "JPY", "JP")] {
        let market =
            json!({"code": code, "name": code, "currency": currency, "countries": [country]});
        shop.run::<AddMarket>(market).await.unwrap();
    }
    for (market, locations) in [("1", json!(["1", "2"])), ("2", json!(["3"]))] {
        let (address, body) = (
            format!("/markets/{market}/locations"),
            json!({"locations": locations}),
        );
        let (status, answer) = shop.send("PUT", &address, &body).await;
        assert_eq!(status, 200, "{answer}");
    }
    shop
}

pub(crate) fn lines(lines: &[(&str, i32)]) -> Vec<StockLine> {
    let lines = lines.iter().map(|(variant, quantity)| StockLine {
        variant: variant.parse().unwrap(),
        quantity: *quantity,
    });
    lines.collect()
}

/// The field and code of each problem of a command.
pub(crate) fn problems<T: std::fmt::Debug>(result: Result<T, CommandError>) -> Vec<String> {
    let Err(CommandError::Invalid(problems)) = result else {
        panic!("{result:?}")
    };
    let problems = problems.iter();
    problems
        .map(|one| format!("{} {}", one.field, one.code))
        .collect()
}

pub(crate) async fn empty_shop(db: &PgPool) -> Shop {
    let modules: Vec<Box<dyn Module>> = vec![
        Box::new(AccessControl),
        Box::new(Inventory),
        Box::new(Catalog),
        Box::new(GiftCards),
    ];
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
    let mut shop = Shop {
        db: db.clone(),
        database,
        router,
        key: String::new(),
    };
    let all = [
        "inventory.view",
        "inventory.edit",
        "inventory.manage_locations",
    ];
    shop.key = shop.app(&all).await;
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

    /// An active product with these SKUs. Gives the ID of the product, and those of the variants.
    pub(crate) async fn product(&self, skus: &[&str]) -> (String, Vec<String>) {
        let variants = skus
            .iter()
            .map(|sku| json!({"sku": sku, "values": {"No": sku}}));
        let product = json!({"name": skus[0], "options": [{"name": "No", "values": skus}],
            "variants": variants.collect::<Vec<_>>()});
        let id = self.run::<CreateProduct>(product).await.unwrap().id;
        let active = json!({"id": id.to_string(), "version": "1", "state": "active"});
        self.run::<SetProductState>(active).await.unwrap();
        let sql =
            format!("SELECT id::text FROM catalog.variant WHERE product_id = {id} ORDER BY id");
        (id.to_string(), self.texts(&sql).await)
    }

    pub(crate) async fn number(&self, sql: &str) -> i64 {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::query_scalar(sql).fetch_one(&self.db).await.unwrap()
    }

    pub(crate) async fn texts(&self, sql: &str) -> Vec<String> {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::query_scalar(sql).fetch_all(&self.db).await.unwrap()
    }

    /// The change log of stock, such as `inventory.variant 3 stock_changed`.
    pub(crate) async fn log(&self) -> Vec<String> {
        let sql = "SELECT concat_ws(' ', kind, record_id, action) FROM kernel.change
             WHERE kind LIKE 'inventory.%' ORDER BY id";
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

    /// The status and the text of an answer. `retry_key` is a new one if there is none.
    pub(crate) async fn request(
        &self,
        key: &str,
        method: &str,
        address: &str,
        kind: &str,
        retry_key: Option<&str>,
        body: String,
    ) -> (u16, String) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut request = Request::builder()
            .method(method)
            .uri(format!("/v1/admin/inventory{address}"))
            .header("Authorization", format!("Bearer {key}"));
        if method != "GET" {
            request = request.header("Content-Type", kind);
        }
        // A load does not allow it.
        if method != "GET" && kind == "application/json" {
            let next = format!("test-{}", NEXT.fetch_add(1, Ordering::Relaxed));
            request = request.header("Idempotency-Key", retry_key.unwrap_or(&next));
        }
        let request = request.body(Body::from(body)).unwrap();
        let answer = self.router.clone().oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let body = axum::body::to_bytes(answer.into_body(), 1 << 28).await;
        (status, String::from_utf8(body.unwrap().to_vec()).unwrap())
    }

    pub(crate) async fn send(&self, method: &str, address: &str, body: &Value) -> (u16, Value) {
        let (key, kind) = (&self.key, "application/json");
        let answer = self.request(key, method, address, kind, None, body.to_string());
        let (status, body) = answer.await;
        (status, serde_json::from_str(&body).unwrap_or_default())
    }

    pub(crate) async fn get(&self, address: &str) -> (u16, Value) {
        self.send("GET", address, &json!({})).await
    }

    /// Enters counts. Each is the variant, the quantity and the version, which is 0 for a first one.
    pub(crate) async fn count(&self, location: &str, levels: &[(&str, i64, i64)]) -> (u16, Value) {
        let levels = levels.iter().map(|(variant, quantity, version)| {
            let mut level = json!({"variant": variant, "quantity": quantity});
            if *version > 0 {
                level["version"] = json!(version.to_string());
            }
            level
        });
        let body = json!({"levels": levels.collect::<Vec<_>>()});
        self.send("PUT", &format!("/locations/{location}/levels"), &body)
            .await
    }

    pub(crate) async fn correct(
        &self,
        location: &str,
        reason: &str,
        changes: &[(&str, i64)],
    ) -> (u16, Value) {
        let changes = changes.iter();
        let changes =
            changes.map(|(variant, change)| json!({"variant": variant, "change": change}));
        let body = json!({"changes": changes.collect::<Vec<_>>(), "reason": reason});
        self.send("POST", &format!("/locations/{location}/changes"), &body)
            .await
    }

    /// Loads a file. Gives the answer for each line, and the totals.
    pub(crate) async fn load(&self, lines: &[Value]) -> (Vec<Value>, Value) {
        let lines: Vec<_> = lines.iter().map(Value::to_string).collect();
        let kind = "application/jsonl";
        let answer = self.request(&self.key, "POST", "/levels", kind, None, lines.join("\n"));
        let (status, body) = answer.await;
        assert_eq!(status, 200, "{body}");
        let read = |line| serde_json::from_str(line).unwrap();
        let mut answers: Vec<Value> = body.lines().map(read).collect();
        let end = answers.pop().unwrap();
        (answers, end["end"].clone())
    }

    /// The levels of a product, such as `TS-S 1 12` for the SKU, the location and the quantity.
    pub(crate) async fn levels(&self, product: &str) -> Vec<String> {
        let (status, answer) = self.get(&format!("/products/{product}/levels")).await;
        assert_eq!(status, 200, "{answer}");
        let mut all = Vec::new();
        for variant in answer["variants"].as_array().unwrap() {
            for level in variant["levels"].as_array().unwrap() {
                let sku = variant["sku"].as_str().unwrap();
                let location = level["location"].as_str().unwrap();
                all.push(format!("{sku} {location} {}", level["quantity"]));
            }
        }
        all
    }

    /// The history of a variant, such as `1 -2 = 10 damaged` with the location. The newest is first.
    pub(crate) async fn history(&self, variant: &str) -> Vec<String> {
        let (status, answer) = self.get(&format!("/variants/{variant}/changes")).await;
        assert_eq!(status, 200, "{answer}");
        let items = answer["items"].as_array().unwrap().iter();
        let items = items.map(|one| {
            let text = |field: &str| one[field].as_str().unwrap().to_owned();
            let (change, quantity) = (&one["change"], &one["quantity"]);
            format!(
                "{} {change} = {quantity} {}",
                text("location"),
                text("reason")
            )
        });
        items.collect()
    }

    pub(crate) async fn reserve(
        &self,
        order: i64,
        market: i64,
        wanted: &[(&str, i32)],
    ) -> Result<(), CommandError> {
        let lines = lines(wanted);
        let command = ReserveStock {
            order,
            market,
            lines,
        };
        self.database.execute(&TEST, &command).await
    }

    pub(crate) async fn release(&self, order: i64) -> Result<(), CommandError> {
        self.database.execute(&TEST, &ReleaseStock { order }).await
    }

    pub(crate) async fn ship(
        &self,
        order: i64,
        location: i64,
        parcel: &[(&str, i32)],
    ) -> Result<(), CommandError> {
        let lines = lines(parcel);
        let command = ShipStock {
            order,
            location,
            lines,
        };
        self.database.execute(&TEST, &command).await
    }

    /// The reservations of all orders, such as `7: 12 1 3` for the order, the variant, the location and the quantity.
    pub(crate) async fn reservations(&self) -> Vec<String> {
        let sql = "SELECT format('%s: %s %s %s', order_id, variant_id, location_id, quantity)
             FROM inventory.reservation ORDER BY order_id, variant_id, location_id";
        self.texts(sql).await
    }

    /// SC-001: the reserved pieces of each level are those of the orders.
    pub(crate) async fn check_reservations(&self) {
        let sql = "SELECT count(*) FROM (SELECT * FROM inventory.level WHERE reserved <> 0) l
             FULL JOIN (
                 SELECT variant_id, location_id, sum(quantity) AS sum
                 FROM inventory.reservation GROUP BY variant_id, location_id
             ) r USING (variant_id, location_id)
             WHERE l.reserved IS DISTINCT FROM r.sum";
        assert_eq!(self.number(sql).await, 0);
    }

    /// FR-007 of the stock levels: every level is the sum of its history, and its last entry has it.
    pub(crate) async fn check_history(&self) {
        let sql = "SELECT count(*) FROM inventory.level l FULL JOIN (
                 SELECT variant_id, location_id, sum(change) AS sum, count(*) AS changes,
                     (array_agg(quantity ORDER BY id DESC))[1] AS last
                 FROM inventory.stock_change GROUP BY variant_id, location_id
             ) h USING (variant_id, location_id)
             WHERE (l.quantity, l.quantity, l.version) IS DISTINCT FROM (h.sum, h.last, h.changes)";
        assert_eq!(self.number(sql).await, 0);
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

/// The callers never waited for each other in a circle. Their answers do not show it, because such a command runs again.
pub(crate) async fn no_deadlocks(shop: &Shop) {
    // Always the same connection, because it ends all others.
    let mut own = shop.db.acquire().await.unwrap();
    // A connection may count its deadlocks much later, but always before it ends.
    let end = "SELECT count(pg_terminate_backend(pid)) FROM pg_stat_activity
         WHERE datname = current_database() AND pid <> pg_backend_pid()
             AND backend_type = 'client backend'";
    let all_ended = async {
        while sqlx::query_scalar::<_, i64>(end)
            .fetch_one(&mut *own)
            .await
            .unwrap()
            > 0
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let limit = Duration::from_secs(20);
    tokio::time::timeout(limit, all_ended).await.unwrap();
    let sql = "SELECT deadlocks FROM pg_stat_database WHERE datname = current_database()";
    let deadlocks: i64 = sqlx::query_scalar(sql).fetch_one(&mut *own).await.unwrap();
    assert_eq!(deadlocks, 0);
}

pub(crate) struct Dice(pub(crate) u64);

impl Dice {
    /// From 0 to `sides` - 1.
    pub(crate) fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(sides).unwrap()).unwrap()
    }
}
