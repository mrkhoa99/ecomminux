//! The only place with SQL.

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime};

use ecomminux_kernel::api::{Time, TimeZone};
use ecomminux_kernel::command::{CommandError, Version};
use ecomminux_kernel::money::Amount;
use sales::api::FindingOrders;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::AssertSqlSafe;
use sqlx::postgres::{PgConnection, PgExecutor, PgPool};
use sqlx::types::Json;

use crate::credit::RateSums;
use crate::seller::Details;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Kind {
    Invoice,
    /// It takes back an invoice, or a part of it.
    CreditNote,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Seller {
    pub(crate) details: Details,
    pub(crate) invoice_prefix: String,
    pub(crate) credit_prefix: String,
}

/// Everything that a document shows. It is kept for ever, so a new field must be optional.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct Content {
    pub(crate) order_number: String,
    pub(crate) seller: Details,
    pub(crate) buyer: Buyer,
    /// Whether the amounts of the lines, the discount and the shipping include tax.
    pub(crate) prices_include_tax: bool,
    /// Empty for a credit note, like the amounts of the goods, the discount and the shipping.
    pub(crate) lines: Vec<Line>,
    pub(crate) goods: Option<Amount>,
    pub(crate) discount: Option<Amount>,
    pub(crate) shipping: Option<Amount>,
    pub(crate) shipping_name: Option<String>,
    pub(crate) taxes: Vec<RateSums>,
    pub(crate) net: Amount,
    pub(crate) tax: Amount,
    pub(crate) total: Amount,
    /// Of the market when it was written. `None` for a document from before this was saved, which has the day in UTC.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) time_zone: Option<TimeZone>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct Buyer {
    #[schemars(extend("x-personal" = true))]
    pub(crate) name: String,
    #[schemars(extend("x-personal" = true))]
    pub(crate) company: Option<String>,
    #[schemars(extend("x-personal" = true))]
    pub(crate) street: String,
    #[schemars(extend("x-personal" = true))]
    pub(crate) city: String,
    #[schemars(extend("x-personal" = true))]
    pub(crate) region: Option<String>,
    #[schemars(extend("x-personal" = true))]
    pub(crate) postcode: Option<String>,
    pub(crate) country: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct Line {
    pub(crate) sku: String,
    pub(crate) name: String,
    pub(crate) options: BTreeMap<String, String>,
    pub(crate) quantity: u32,
    /// Before the discount.
    pub(crate) total: Amount,
    pub(crate) discount: Amount,
    pub(crate) tax: Amount,
    /// The tax rate. `None` for an order from before orders kept it.
    pub(crate) percent: Option<String>,
}

pub(crate) struct NewDocument<'a> {
    pub(crate) kind: Kind,
    pub(crate) prefix: &'a str,
    pub(crate) order: i64,
    pub(crate) invoice: Option<i64>,
    pub(crate) refund: Option<i64>,
    pub(crate) market: i64,
    pub(crate) content: &'a Content,
}

pub(crate) struct Document {
    pub(crate) id: i64,
    pub(crate) kind: Kind,
    pub(crate) number: String,
    pub(crate) order: i64,
    /// The number of the invoice that it takes back.
    pub(crate) invoice: Option<String>,
    pub(crate) refund: Option<i64>,
    pub(crate) market: i64,
    pub(crate) issued_at: Time,
    pub(crate) content: Content,
}

/// Until the end of the command, nobody else writes a document or sets a seller. Reading goes on.
pub(crate) async fn lock(db: &mut PgConnection) -> Result<(), CommandError> {
    let sql = "LOCK TABLE invoicing.series IN EXCLUSIVE MODE";
    sqlx::query(sql).execute(db).await?;
    Ok(())
}

pub(crate) async fn seller(
    db: impl PgExecutor<'_>,
    market: i64,
) -> Result<Option<(Version, Seller)>, CommandError> {
    let sql = "SELECT version, details, invoice_prefix, credit_prefix FROM invoicing.seller WHERE market_id = $1";
    let row: Option<(Version, Json<Details>, String, String)> =
        sqlx::query_as(sql).bind(market).fetch_optional(db).await?;
    Ok(
        row.map(|(version, details, invoice_prefix, credit_prefix)| {
            let seller = Seller {
                details: details.0,
                invoice_prefix,
                credit_prefix,
            };
            (version, seller)
        }),
    )
}

pub(crate) async fn save_seller(
    db: &mut PgConnection,
    market: i64,
    version: Version,
    new: &Seller,
) -> Result<(), CommandError> {
    let sql = "INSERT INTO invoicing.seller (market_id, version, details, invoice_prefix, credit_prefix) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (market_id) DO UPDATE SET version = excluded.version, details = excluded.details,
             invoice_prefix = excluded.invoice_prefix, credit_prefix = excluded.credit_prefix";
    let row = sqlx::query(sql).bind(market).bind(version);
    let row = row.bind(Json(&new.details)).bind(&new.invoice_prefix);
    row.bind(&new.credit_prefix).execute(db).await?;
    Ok(())
}

/// Adds a prefix if it is new. `false` if it belongs to another tax number. The seller must be saved already.
pub(crate) async fn use_prefix(
    db: &mut PgConnection,
    prefix: &str,
    tax_number: &str,
) -> Result<bool, CommandError> {
    // A typing mistake can be corrected until there is a number, or another market has the prefix.
    let sql = "INSERT INTO invoicing.series AS old (prefix, tax_number) VALUES ($1, $2)
         ON CONFLICT (prefix) DO UPDATE SET tax_number = excluded.tax_number
         WHERE old.tax_number = excluded.tax_number OR old.last = 0 AND NOT EXISTS (
             SELECT FROM invoicing.seller WHERE $1 IN (invoice_prefix, credit_prefix) AND details ->> 'tax_number' <> $2
         )";
    let row = sqlx::query(sql).bind(prefix).bind(tax_number);
    Ok(row.execute(db).await?.rows_affected() == 1)
}

/// Saves a document with the next number of its prefix, and gives its ID. If the command fails, the number is free again.
pub(crate) async fn add(db: &mut PgConnection, new: &NewDocument<'_>) -> Result<i64, CommandError> {
    let sql = "WITH next AS (
             UPDATE invoicing.series SET last = last + 1 WHERE prefix = $2 RETURNING last
         )
         INSERT INTO invoicing.document (kind, prefix, place, order_id, invoice_id, refund_id, market_id, content)
         SELECT $1, $2, last, $3, $4, $5, $6, $7 FROM next RETURNING id";
    let row = sqlx::query_scalar(sql).bind(new.kind).bind(new.prefix);
    let row = row.bind(new.order).bind(new.invoice).bind(new.refund);
    let row = row.bind(new.market).bind(Json(new.content));
    Ok(row.fetch_one(db).await?)
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    kind: Kind,
    number: String,
    order_id: i64,
    invoice: Option<String>,
    refund_id: Option<i64>,
    market_id: i64,
    issued: i64,
    content: Json<Content>,
}

const SELECT: &str = "SELECT d.id, d.kind, d.prefix || d.place AS number, d.order_id, i.prefix || i.place AS invoice, d.refund_id,
    d.market_id, (extract(epoch FROM d.issued_at) * 1000000)::bigint AS issued, d.content
    FROM invoicing.document d LEFT JOIN invoicing.document i ON i.id = d.invoice_id";

impl From<Row> for Document {
    fn from(row: Row) -> Self {
        let issued = Duration::from_micros(row.issued.unsigned_abs());
        Self {
            id: row.id,
            kind: row.kind,
            number: row.number,
            order: row.order_id,
            invoice: row.invoice,
            refund: row.refund_id,
            market: row.market_id,
            issued_at: Time(SystemTime::UNIX_EPOCH + issued),
            content: row.content.0,
        }
    }
}

/// The invoice first.
pub(crate) async fn of_order(
    db: impl PgExecutor<'_>,
    order: i64,
) -> Result<Vec<Document>, CommandError> {
    of_orders(db, &[order]).await
}

/// The oldest first.
pub(crate) async fn of_orders(
    db: impl PgExecutor<'_>,
    orders: &[i64],
) -> Result<Vec<Document>, CommandError> {
    let sql = format!("{SELECT} WHERE d.order_id = ANY ($1) ORDER BY d.id");
    let rows = sqlx::query_as(AssertSqlSafe(sql)).bind(orders);
    let rows: Vec<Row> = rows.fetch_all(db).await?;
    Ok(rows.into_iter().map(Document::from).collect())
}

/// The newest first, below the ID `before`.
pub(crate) async fn newest(
    db: &PgPool,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<Document>, CommandError> {
    let sql = format!("{SELECT} WHERE $1::bigint IS NULL OR d.id < $1 ORDER BY d.id DESC LIMIT $2");
    let rows = sqlx::query_as(AssertSqlSafe(sql)).bind(before).bind(limit);
    let rows: Vec<Row> = rows.fetch_all(db).await?;
    Ok(rows.into_iter().map(Document::from).collect())
}

/// The orders of some invoices, above the ID `after` of the invoice.
pub(crate) async fn invoiced(
    db: &PgPool,
    after: i64,
    limit: i64,
) -> Result<Vec<(i64, i64)>, CommandError> {
    let sql = "SELECT id, order_id FROM invoicing.document WHERE kind = 'invoice' AND id > $1 ORDER BY id LIMIT $2";
    let rows = sqlx::query_as(sql).bind(after).bind(limit);
    Ok(rows.fetch_all(db).await?)
}

pub(crate) async fn set_waiting(
    db: &mut PgConnection,
    order: i64,
    market: i64,
    is_waiting: bool,
) -> Result<(), CommandError> {
    let sql = if is_waiting {
        "INSERT INTO invoicing.waiting (order_id, market_id) VALUES ($1, $2) ON CONFLICT DO NOTHING"
    } else {
        "DELETE FROM invoicing.waiting WHERE order_id = $1 AND market_id = $2"
    };
    let row = sqlx::query(sql).bind(order).bind(market);
    row.execute(db).await?;
    Ok(())
}

/// The name and the address are still needed for an invoice.
pub(crate) fn still_waiting<'a>(db: &'a mut PgConnection, orders: &'a [i64]) -> FindingOrders<'a> {
    let sql = "SELECT order_id FROM invoicing.waiting WHERE order_id = ANY ($1)";
    Box::pin(async move { Ok(sqlx::query_scalar(sql).bind(orders).fetch_all(db).await?) })
}

/// The oldest first, above the ID `after`, of one market or of all.
pub(crate) async fn waiting(
    db: &PgPool,
    market: Option<i64>,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<i64>, CommandError> {
    let sql = "SELECT order_id FROM invoicing.waiting
         WHERE ($1::bigint IS NULL OR market_id = $1) AND ($2::bigint IS NULL OR order_id > $2) ORDER BY order_id LIMIT $3";
    let rows = sqlx::query_scalar(sql).bind(market).bind(after);
    Ok(rows.bind(limit).fetch_all(db).await?)
}
