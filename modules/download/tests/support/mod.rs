//! The shop of the sales tests, with files in a folder. Buyers use it over HTTP.

#![allow(dead_code, reason = "not every test file needs everything")]
#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

#[path = "../../../sales/tests/support/mod.rs"]
mod orders;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use axum::body::Body;
use axum::http::Request;
use download::Downloads;
use ecomminux_files::{Files, Storage};
use ecomminux_http::Api;
use ecomminux_kernel::Module;
use payment::api::SetMethods;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use tower::ServiceExt;

#[allow(unused_imports, reason = "not every test file needs everything")]
pub(crate) use orders::{
    ANNA, BEN, Shop, body, euro, key, mistakes, pay, place, shop_with, state, visitor, with, work,
};

/// Is removed at the end.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) struct Ready {
    pub(crate) shop: Arc<Shop>,
    /// May do everything that staff do here.
    pub(crate) staff: String,
    _folder: Folder,
}

pub(crate) struct Bought {
    pub(crate) id: String,
    pub(crate) number: String,
}

pub(crate) async fn ready(db: &PgPool, mut more: Vec<Box<dyn Module>>) -> Ready {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let name = format!("ecomminux-download-{}-{number}", std::process::id());
    let folder = Folder(std::env::temp_dir().join(name));
    std::fs::create_dir_all(&folder.0).unwrap();
    let has_bank = !more.is_empty();
    more.push(Box::new(Downloads));
    let mut shop = shop_with(db, more, true).await;
    let storage = Storage::new(folder.0.to_str().unwrap(), None).unwrap();
    let api = Api::new(&shop.registry).unwrap();
    let api = api.with_files(Files::new(&shop.registry, storage));
    shop.router = api.router(shop.database.clone());
    let mut methods = vec![
        json!({"provider": "test", "name": "Card"}),
        json!({"provider": "test_hold", "name": "Held"}),
        json!({"provider": "cash_on_delivery", "name": "Door"}),
    ];
    if has_bank {
        methods.push(json!({"provider": "bank", "name": "Bank"}));
    }
    let methods = json!({"market": "1", "version": "1", "methods": methods});
    shop.run::<SetMethods>(methods).await.unwrap();
    let permissions = [
        "download.view",
        "download.edit",
        "download.renew",
        "sales.cancel",
        "payment.receive",
        "payment.refund",
    ];
    let staff = key(&shop, &permissions).await;
    // So that a test can make one more.
    let rename = "UPDATE access.role SET name = 'staff' WHERE name = 'viewer'";
    sqlx::raw_sql(rename).execute(db).await.unwrap();
    Ready {
        shop: Arc::new(shop),
        staff,
        _folder: folder,
    }
}

impl Ready {
    /// Sends a file, and gives its ID.
    pub(crate) async fn upload(&self, name: &str, bytes: &str) -> String {
        let request = Request::post("/v1/admin/download/files/product_file")
            .header("Authorization", &self.staff)
            .header("File-Name", name)
            .body(Body::from(bytes.to_owned()));
        let router = self.shop.router.clone();
        let answer = router.oneshot(request.unwrap()).await.unwrap();
        assert_eq!(answer.status(), 200);
        let body = axum::body::to_bytes(answer.into_body(), 10_000).await;
        let file: Value = serde_json::from_slice(&body.unwrap()).unwrap();
        file["id"].as_str().unwrap().to_owned()
    }

    pub(crate) async fn staff(&self, method: &str, address: &str, body: Value) -> (u16, Value) {
        let who = Some(("Authorization", &*self.staff));
        let address = format!("admin/download/{address}");
        self.shop.request(who, method, &address, None, &body).await
    }

    pub(crate) async fn set(&self, variant: &str, body: Value) -> (u16, Value) {
        self.staff("PUT", &format!("variants/{variant}"), body)
            .await
    }

    /// A variant for EUR 10.00 with one file for each text, and the IDs of the files.
    pub(crate) async fn book(
        &self,
        sku: &str,
        texts: &[&str],
        limits: Value,
    ) -> (String, Vec<String>) {
        let more = json!({"delivery": "download"});
        let variant = self.shop.sold(sku, "10", more).await;
        let mut files = Vec::new();
        for (place, text) in texts.iter().enumerate() {
            files.push(self.upload(&format!("{sku}-{place}.pdf"), text).await);
        }
        let (status, answer) = self
            .set(&variant, with(limits, json!({"files": files})))
            .await;
        assert_eq!((status, &answer["version"]), (200, &json!("1")), "{answer}");
        (variant, files)
    }

    /// An order that is not finished yet.
    pub(crate) async fn order(&self, guest: &str, goods: &[(&str, i64)], provider: &str) -> Bought {
        for (variant, quantity) in goods {
            self.shop.put_in(guest, variant, *quantity).await;
        }
        // Otherwise, the cart is ready.
        if !goods.is_empty() {
            let paris = json!({"country": "FR", "postcode": "75001"});
            self.shop.choose(guest, "address", paris).await;
        }
        let total = self.shop.read(guest).await["total"]["amount"].clone();
        let mut body = body(total.as_str().unwrap());
        body["payment"] = json!({"provider": provider, "token": "approve"});
        if total == "0.00" {
            body["payment"] = Value::Null;
        }
        let (status, answer) = place(&self.shop, guest, body).await;
        assert_eq!(status, 200, "{answer}");
        let text = |field: &str| answer[field].as_str().unwrap().to_owned();
        Bought {
            id: text("id"),
            number: text("number"),
        }
    }

    /// An order that is confirmed.
    pub(crate) async fn buy(&self, guest: &str, goods: &[(&str, i64)], provider: &str) -> Bought {
        let bought = self.order(guest, goods, provider).await;
        let (status, answer) = pay(&self.shop, guest, &bought.number).await;
        assert_eq!(
            (status, &answer["state"]),
            (200, &json!("confirmed")),
            "{answer}"
        );
        bought
    }

    pub(crate) async fn list(&self, guest: &str, order: &Bought) -> (u16, Value) {
        let address = format!("download/my-orders/{}/files", order.number);
        self.shop.send(guest, "GET", &address, Value::Null).await
    }

    pub(crate) async fn start(&self, guest: &str, order: &Bought, file: &str) -> (u16, Value) {
        let address = format!("download/my-orders/{}/files/{file}/download", order.number);
        self.shop.send(guest, "POST", &address, json!({})).await
    }

    /// Reads the bytes at an address, or a part of them such as `bytes=2-`.
    pub(crate) async fn read(
        &self,
        who: (&str, &str),
        address: &str,
        part: Option<&str>,
    ) -> (u16, String) {
        let mut request = Request::get(address).header(who.0, who.1);
        if let Some(part) = part {
            request = request.header("Range", part);
        }
        let request = request.body(Body::empty()).unwrap();
        let answer = self.shop.router.clone().oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let body = axum::body::to_bytes(answer.into_body(), 10_000).await;
        (status, String::from_utf8(body.unwrap().to_vec()).unwrap())
    }

    /// Its address, which nobody should know before.
    pub(crate) async fn address(&self, file: &str) -> String {
        let sql = format!("SELECT '/files/' || key FROM kernel.file WHERE id = {file}");
        self.shop.texts(&sql).await.remove(0)
    }

    pub(crate) async fn sql(&self, sql: &str) {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::raw_sql(sql).execute(&self.shop.db).await.unwrap();
    }

    /// A day later, for downloads that are open.
    pub(crate) async fn next_day(&self) {
        self.sql("UPDATE download.start SET open_until = open_until - interval '24 hours'")
            .await;
    }

    pub(crate) async fn started(&self) -> i64 {
        self.shop
            .number("SELECT count(*) FROM download.start")
            .await
    }
}
