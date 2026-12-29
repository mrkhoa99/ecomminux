//! A shop with the catalog, and short ways to change it. Commands get the same JSON as over HTTP.

#![allow(dead_code, reason = "not every test file needs everything")]
#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use access::AccessControl;
use audit::Audit;
use catalog::Catalog;
use catalog::api::{
    AddAttribute, CreateProduct, EditAttribute, EditProduct, PRODUCT_IMAGE, SavedAttribute,
    SavedImages, SavedProduct, SetImages, SetProductState,
};
use ecomminux_http::Api;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::api::Input;
use ecomminux_kernel::command::{Command, CommandError, Database};
use ecomminux_kernel::{Module, Registry, Status, set_up};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;

pub(crate) static TEST: Caller = Caller::system("test");

pub(crate) struct Shop {
    pub(crate) database: Database,
    pub(crate) router: axum::Router,
}

pub(crate) async fn shop(db: &PgPool) -> Shop {
    shop_with(db, vec![]).await
}

pub(crate) async fn shop_with(db: &PgPool, others: Vec<Box<dyn Module>>) -> Shop {
    let shop = new_shop(db, others).await;
    sqlx::raw_sql(include_str!("../../../../tests/empty_shop.sql"))
        .execute(db)
        .await
        .unwrap();
    shop
}

/// With the market, the channel and the language that every new shop has.
pub(crate) async fn new_shop(db: &PgPool, others: Vec<Box<dyn Module>>) -> Shop {
    let mut modules: Vec<Box<dyn Module>> =
        vec![Box::new(AccessControl), Box::new(Audit), Box::new(Catalog)];
    modules.extend(others);
    let registry = Registry::new(modules).unwrap();
    let options = db.connect_options();
    set_up(&registry, &options, &Status::new(&registry))
        .await
        .unwrap();
    let database = Database::new((*options).clone(), &registry);
    let router = Api::new(&registry).unwrap().router(database.clone());
    Shop { database, router }
}

pub(crate) type Saved = Result<SavedProduct, CommandError>;

impl Shop {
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

    pub(crate) async fn create(&self, json: Value) -> Saved {
        self.run::<CreateProduct>(json).await
    }

    /// Edits the newest version.
    pub(crate) async fn edit(&self, id: i64, mut json: Value) -> Saved {
        json["id"] = json!(id.to_string());
        json["version"] = json!(self.version(id).await.to_string());
        self.run::<EditProduct>(json).await
    }

    pub(crate) async fn set_state(&self, id: i64, state: &str) -> Saved {
        let version = self.version(id).await.to_string();
        let json = json!({"id": id.to_string(), "version": version, "state": state});
        self.run::<SetProductState>(json).await
    }

    pub(crate) async fn add_attribute(&self, json: Value) -> Result<SavedAttribute, CommandError> {
        self.run::<AddAttribute>(json).await
    }

    /// Edits the newest version.
    pub(crate) async fn edit_attribute(
        &self,
        id: i64,
        mut json: Value,
    ) -> Result<SavedAttribute, CommandError> {
        json["id"] = json!(id.to_string());
        json["version"] = self.get(&format!("/attributes/{id}")).await["version"].clone();
        self.run::<EditAttribute>(json).await
    }

    pub(crate) async fn version(&self, id: i64) -> i64 {
        sqlx::query_scalar("SELECT version FROM catalog.product WHERE id = $1")
            .bind(id)
            .fetch_optional(self.database.read())
            .await
            .unwrap()
            .unwrap_or(1)
    }

    /// The product as clients see it.
    pub(crate) async fn read(&self, id: i64) -> Value {
        self.get(&format!("/products/{id}")).await
    }

    /// Over HTTP, by somebody who has not signed in.
    pub(crate) async fn visit(&self, address: &str) -> (u16, Value) {
        use tower::ServiceExt;
        let request = axum::http::Request::get(format!("/v1/catalog{address}"));
        let request = request.body(axum::body::Body::empty()).unwrap();
        let answer = self.router.clone().oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let body = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
        (status, serde_json::from_slice(&body.unwrap()).unwrap())
    }

    pub(crate) async fn get(&self, address: &str) -> Value {
        use ecomminux_kernel::api::Request;
        let (path, query) = address.split_once('?').unwrap_or((address, ""));
        let endpoints = Catalog.endpoints();
        let (endpoint, id) = endpoints
            .iter()
            .filter(|e| e.method() == ecomminux_kernel::api::Method::Get)
            .find_map(|e| match e.address().split_once('{') {
                Some((start, end)) => {
                    let (name, end) = end.split_once('}')?;
                    let value = path.strip_prefix(start)?.strip_suffix(end)?;
                    let is_id = value.parse::<i64>().is_ok();
                    // The code of a channel can be a number too.
                    let fits = name == "channel" || is_id == (name == "id");
                    (fits && !value.contains('/')).then_some((e, Some((name, value))))
                }
                None => (e.address() == path).then_some((e, None)),
            })
            .unwrap();
        let mut input = Input::default();
        input
            .address
            .extend(id.map(|(name, value)| (name.to_owned(), value.to_owned())));
        for part in query.split('&').filter(|part| !part.is_empty()) {
            let (name, value) = part.split_once('=').unwrap();
            input.address.insert(name.to_owned(), value.to_owned());
        }
        let request = Request {
            address: endpoint.address().into(),
            database: self.database.clone(),
            caller: TEST.clone(),
            input,
            retry_key: None,
            message: None,
            dry_run: false,
        };
        let reply = endpoint.answer(request).await.unwrap();
        let value: Value = serde_json::from_slice(&reply.body).unwrap();
        // A field that is there twice would be lost in `value`.
        assert_eq!(value.to_string().len(), reply.body.len());
        value
    }

    /// Loads a file, and gives its results and the totals. The totals are added, changed, unchanged and
    /// refused.
    pub(crate) async fn load(&self, source: &str, file: &[Value]) -> (Vec<Value>, [i64; 4]) {
        use ecomminux_kernel::api::{Line, Lines, LoadRequest};
        let endpoints = Catalog.endpoints();
        let address = "/sources/{source}/products";
        let endpoint = endpoints.iter().find(|e| e.address() == address).unwrap();
        let (send, lines) = tokio::sync::mpsc::channel(1);
        let (results, mut answer) = tokio::sync::mpsc::channel(1);
        let request = LoadRequest {
            database: self.database.clone(),
            caller: TEST.clone(),
            address: [("source".to_owned(), source.to_owned())].into(),
            lines,
            results,
        };
        let work = endpoint.load(request).await.unwrap();
        let texts: Vec<_> = file
            .iter()
            .map(|line| line.to_string().into_bytes())
            .collect();
        let lines = texts.into_iter().zip(1..);
        let send = async move {
            let mut lines = lines.map(|(text, number)| Line {
                number,
                text: Some(text),
            });
            loop {
                let next: Vec<_> = lines.by_ref().take(100).collect();
                if next.is_empty() {
                    break;
                }
                send.send(Lines::Next(next)).await.unwrap();
            }
            send.send(Lines::End).await.unwrap();
        };
        let read = async {
            let mut all = Vec::new();
            while let Some(text) = answer.recv().await {
                let text = String::from_utf8(text).unwrap();
                all.extend(text.lines().map(|line| serde_json::from_str(line).unwrap()));
            }
            all
        };
        let ((), (), mut all): (_, _, Vec<Value>) = tokio::join!(work, send, read);
        let end = all.pop().unwrap();
        assert_eq!(all.len(), file.len(), "{end}");
        let total = |name: &str| end["end"][name].as_i64().expect("the end");
        let totals = ["added", "changed", "unchanged", "refused"].map(total);
        (all, totals)
    }

    /// Loads one product, which must be accepted. Gives the result and the ID.
    pub(crate) async fn load_one(&self, source: &str, product: Value) -> (String, i64) {
        let (results, _) = self.load(source, &[product]).await;
        let id = results[0]["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{results:?}"));
        (text(&results[0]["result"]), id.parse().unwrap())
    }

    /// A photo that the test has sent. Its bytes are not kept, because the catalog never reads them.
    pub(crate) async fn photo(&self) -> i64 {
        self.sent(&TEST, Some((800, 600))).await
    }

    pub(crate) async fn sent(&self, caller: &Caller, size: Option<(i32, i32)>) -> i64 {
        let db = &self.database;
        let file = db
            .begin_file(caller, &PRODUCT_IMAGE, "a.jpg")
            .await
            .unwrap();
        let done = db.finish_file(caller, file.id, "image/jpeg", 9, &[7; 32], size);
        done.await.unwrap().id
    }

    /// Saves the images of the newest version.
    pub(crate) async fn set_images(
        &self,
        id: i64,
        images: Value,
    ) -> Result<SavedImages, CommandError> {
        let version = self.get(&format!("/products/{id}/images")).await["version"].clone();
        let json = json!({"id": id.to_string(), "version": version, "images": images});
        self.run::<SetImages>(json).await
    }

    /// The names of the listed products.
    pub(crate) async fn list(&self, query: &str) -> Vec<String> {
        let page = self.get(&format!("/products?{query}")).await;
        let items = page["items"].as_array().unwrap().iter();
        items.map(|item| text(&item["name"])).collect()
    }

    /// The actions in the change log.
    pub(crate) async fn changes(&self, id: i64) -> Vec<String> {
        self.changes_of("catalog.product", id).await
    }

    pub(crate) async fn changes_of(&self, kind: &str, id: i64) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT action FROM kernel.change WHERE kind = $1 AND record_id = $2 ORDER BY id",
        )
        .bind(kind)
        .bind(id)
        .fetch_all(self.database.read())
        .await
        .unwrap()
    }
}

/// A wrong field with its code, to compare with [`problems`].
pub(crate) fn field(name: &str, code: &'static str) -> (String, &'static str) {
    (name.to_owned(), code)
}

pub(crate) fn text(value: &Value) -> String {
    value.as_str().unwrap().to_owned()
}

pub(crate) fn number(value: &Value) -> i64 {
    value.as_str().unwrap().parse().unwrap()
}

/// The wrong fields of a refused line with their codes.
pub(crate) fn line_problems(line: &Value) -> Vec<(String, String)> {
    let problems = line["problems"]
        .as_array()
        .unwrap_or_else(|| panic!("{line}"));
    let problems = problems.iter();
    problems
        .map(|p| (text(&p["field"]), text(&p["code"])))
        .collect()
}

/// The wrong fields with their codes, in the order in which they were found.
pub(crate) fn problems<T: std::fmt::Debug>(
    saved: Result<T, CommandError>,
) -> Vec<(String, &'static str)> {
    match saved {
        Err(CommandError::Invalid(problems)) => {
            problems.iter().map(|p| (p.field.clone(), p.code)).collect()
        }
        other => panic!("{other:?}"),
    }
}

/// A T-shirt in S and M, in blue and red. The SKUs are `<sku>-s-blue` and so on.
pub(crate) fn t_shirt(sku: &str) -> Value {
    let variant = |size: &str, colour: &str| {
        json!({
            "sku": format!("{sku}-{size}-{colour}").to_lowercase(),
            "values": {"Size": size, "Colour": colour},
        })
    };
    json!({
        "name": "T-shirt",
        "description": "Soft cotton",
        "options": [
            {"name": "Size", "values": ["S", "M"]},
            {"name": "Colour", "values": ["Blue", "Red"]},
        ],
        "variants": [
            variant("S", "Blue"), variant("S", "Red"), variant("M", "Blue"), variant("M", "Red"),
        ],
    })
}

/// One attribute of each kind for products. The code is the kind.
pub(crate) fn each_kind() -> Vec<Value> {
    let choices = json!([
        {"code": "cotton", "name": "Cotton"}, {"code": "wool", "name": "Wool"},
        {"code": "linen", "name": "Linen"},
    ]);
    let mut list = vec![
        json!({"kind": "text", "max_length": 5}),
        json!({"kind": "number", "unit": "kg", "min": "-1.5", "max": "20", "decimals": 2}),
        json!({"kind": "yes_no"}),
        json!({"kind": "date"}),
        json!({"kind": "choice", "choices": choices}),
        json!({"kind": "choices", "choices": choices}),
    ];
    for attribute in &mut list {
        attribute["code"] = attribute["kind"].clone();
        attribute["name"] = attribute["kind"].clone();
        attribute["owner"] = json!("product");
    }
    list
}

pub(crate) fn book(sku: &str) -> Value {
    json!({"name": "Book", "variants": [{"sku": sku}]})
}
