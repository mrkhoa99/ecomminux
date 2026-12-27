//! The only place with SQL. The name of the schema is a word of SQL, so it needs quotes.

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime};

use checkout::api::Totals;
use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::money::{Amount, Currency};
use serde::Serialize;
use serde_json::Value;
use sqlx::postgres::{PgConnection, PgPool};
use sqlx::types::Json;

use crate::number;

/// Where the goods go.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Address {
    pub name: String,
    pub company: Option<String>,
    pub street: String,
    pub city: String,
    pub region: Option<String>,
    pub postcode: Option<String>,
    pub country: String,
    pub phone: Option<String>,
}

/// An order without its details.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct OrderSummary {
    pub id: i64,
    /// For people, such as `K7M-2QX-94T`.
    pub number: String,
    pub state: String,
    pub channel: i64,
    pub market: i64,
    /// Before discounts.
    pub goods: Amount,
    pub discount: Amount,
    /// `None` if nothing is shipped.
    pub shipping: Option<Amount>,
    pub tax: Amount,
    /// What the buyer pays.
    pub total: Amount,
    pub prices_include_tax: bool,
    pub email: String,
    /// `None` if it costs nothing.
    pub payment: Option<i64>,
    pub created_at: Time,
}

/// An order as it was bought. Later changes of products and prices are not in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Order {
    #[serde(flatten)]
    pub summary: OrderSummary,
    pub lines: Vec<OrderLine>,
    /// For showing them, as in the totals of the checkout. The same for `taxes`.
    pub discounts: Value,
    pub taxes: Value,
    /// `None` if nothing is shipped.
    pub shipping_method: Option<String>,
    pub shipping_name: Option<String>,
    pub address: Address,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct OrderLine {
    pub variant: i64,
    pub product: i64,
    pub sku: String,
    pub name: String,
    /// Such as `Size` and `M`.
    pub options: BTreeMap<String, String>,
    pub quantity: u32,
    /// Before discounts.
    pub total: Amount,
    pub discount: Amount,
    pub tax: Amount,
}

pub(crate) struct NewOrder<'a> {
    pub(crate) owner: &'a str,
    pub(crate) channel: i64,
    pub(crate) market: i64,
    pub(crate) email: &'a str,
    pub(crate) address: &'a Address,
    pub(crate) totals: &'a Totals,
    pub(crate) total: Amount,
}

pub(crate) struct NewLine {
    pub(crate) product: i64,
    pub(crate) variant: i64,
    pub(crate) sku: String,
    pub(crate) name: String,
    pub(crate) options: BTreeMap<String, String>,
    pub(crate) quantity: u32,
    pub(crate) total: Amount,
    pub(crate) discount: Amount,
    pub(crate) tax: Amount,
}

/// `None` if the number is taken.
pub(crate) async fn add(
    db: &mut PgConnection,
    number: &str,
    new: &NewOrder<'_>,
) -> Result<Option<i64>, CommandError> {
    let totals = new.totals;
    let (Some(tax), Some(include_tax)) = (totals.tax, totals.prices_include_tax) else {
        return Err(CommandError::internal("totals without tax"));
    };
    // The list is empty if nothing is shipped, so an old choice does not count.
    let mut methods = totals.shipping_methods.iter();
    let method = methods.find(|method| Some(&method.code) == totals.shipping_method.as_ref());
    let to = new.address;
    let sql = r#"INSERT INTO "order".purchase (number, owner, channel_id, market_id, currency, goods, discount, shipping, tax,
             total, prices_include_tax, shipping_method, shipping_name, email, name, company, street, city, region,
             postcode, country, phone, discounts, taxes)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22,
             $23, $24)
         ON CONFLICT ON CONSTRAINT purchase_number DO NOTHING RETURNING id"#;
    let row = sqlx::query_scalar(sql).bind(number).bind(new.owner);
    let row = row.bind(new.channel).bind(new.market);
    let row = row.bind(new.total.currency().code());
    let row = row.bind(totals.goods.minor()).bind(totals.discount.minor());
    let row = row.bind(totals.shipping.map(Amount::minor));
    let row = row.bind(tax.minor()).bind(new.total.minor());
    let row = row.bind(include_tax);
    let row = row.bind(method.map(|method| &method.code));
    let row = row.bind(method.map(|method| &method.name));
    let row = row.bind(new.email).bind(&to.name).bind(&to.company);
    let row = row.bind(&to.street).bind(&to.city).bind(&to.region);
    let row = row.bind(&to.postcode).bind(&to.country).bind(&to.phone);
    let row = row.bind(Json(&totals.discounts)).bind(Json(&totals.taxes));
    Ok(row.fetch_optional(db).await?)
}

pub(crate) async fn add_lines(
    db: &mut PgConnection,
    order: i64,
    lines: &[NewLine],
) -> Result<(), CommandError> {
    let numbers = |of: fn(&NewLine) -> i64| lines.iter().map(of).collect::<Vec<_>>();
    let texts = |of: fn(&NewLine) -> &str| lines.iter().map(of).collect::<Vec<_>>();
    let options: Vec<_> = lines.iter().map(|line| Json(&line.options)).collect();
    let sql = r#"INSERT INTO "order".line (purchase_id, place, product_id, variant_id, sku, name, options, quantity, total,
             discount, tax)
         SELECT $1, one.place - 1, product, variant, sku, name, options, quantity, total, discount, tax
         FROM unnest($2::bigint[], $3::bigint[], $4::text[], $5::text[], $6::jsonb[], $7::bigint[], $8::bigint[],
             $9::bigint[], $10::bigint[]) WITH ORDINALITY
             AS one (product, variant, sku, name, options, quantity, total, discount, tax, place)"#;
    let add = sqlx::query(sql).bind(order);
    let add = add.bind(numbers(|line| line.product));
    let add = add.bind(numbers(|line| line.variant));
    let add = add.bind(texts(|line| &line.sku));
    let add = add.bind(texts(|line| &line.name)).bind(options);
    let add = add.bind(numbers(|line| line.quantity.into()));
    let add = add.bind(numbers(|line| line.total.minor()));
    let add = add.bind(numbers(|line| line.discount.minor()));
    let add = add.bind(numbers(|line| line.tax.minor()));
    add.execute(db).await?;
    Ok(())
}

pub(crate) async fn set_payment(
    db: &mut PgConnection,
    order: i64,
    payment: i64,
) -> Result<(), CommandError> {
    let sql = r#"UPDATE "order".purchase SET payment_id = $2 WHERE id = $1"#;
    sqlx::query(sql)
        .bind(order)
        .bind(payment)
        .execute(db)
        .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    number: String,
    channel_id: i64,
    market_id: i64,
    state: String,
    currency: String,
    goods: i64,
    discount: i64,
    shipping: Option<i64>,
    tax: i64,
    total: i64,
    prices_include_tax: bool,
    shipping_method: Option<String>,
    shipping_name: Option<String>,
    email: String,
    name: String,
    company: Option<String>,
    street: String,
    city: String,
    region: Option<String>,
    postcode: Option<String>,
    country: String,
    phone: Option<String>,
    discounts: Json<Value>,
    taxes: Json<Value>,
    payment_id: Option<i64>,
    created: i64,
}

#[derive(sqlx::FromRow)]
struct LineRow {
    variant_id: i64,
    product_id: i64,
    sku: String,
    name: String,
    options: Json<BTreeMap<String, String>>,
    quantity: i64,
    total: i64,
    discount: i64,
    tax: i64,
}

fn currency(row: &Row) -> Result<Currency, CommandError> {
    let known = row.currency.parse();
    known.map_err(|_| CommandError::internal("an unknown currency"))
}

fn summary(row: &Row) -> Result<OrderSummary, CommandError> {
    let currency = currency(row)?;
    let amount = |minor| Amount::from_minor(minor, currency);
    let created = Duration::from_micros(row.created.unsigned_abs());
    Ok(OrderSummary {
        id: row.id,
        number: number::show(&row.number),
        state: row.state.clone(),
        channel: row.channel_id,
        market: row.market_id,
        goods: amount(row.goods),
        discount: amount(row.discount),
        shipping: row.shipping.map(amount),
        tax: amount(row.tax),
        total: amount(row.total),
        prices_include_tax: row.prices_include_tax,
        email: row.email.clone(),
        payment: row.payment_id,
        created_at: Time(SystemTime::UNIX_EPOCH + created),
    })
}

/// All columns of a row, and the time of the order in microseconds.
const SELECT: &str = r#"SELECT p.*, (extract(epoch FROM p.created_at) * 1000000)::bigint AS created FROM "order".purchase p"#;

pub(crate) async fn by_id(db: &PgPool, id: i64) -> Result<Option<Order>, CommandError> {
    let sql = sqlx::AssertSqlSafe(format!("{SELECT} WHERE p.id = $1"));
    let row = sqlx::query_as(sql).bind(id).fetch_optional(db).await?;
    with_lines(db, row).await
}

/// Only an order of this owner.
pub(crate) async fn by_number(
    db: &PgPool,
    number: &str,
    owner: &str,
) -> Result<Option<Order>, CommandError> {
    let sql = sqlx::AssertSqlSafe(format!("{SELECT} WHERE p.number = $1 AND p.owner = $2"));
    let row = sqlx::query_as(sql).bind(number).bind(owner);
    with_lines(db, row.fetch_optional(db).await?).await
}

/// The newest first, below the ID `before`.
pub(crate) async fn newest(
    db: &PgPool,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<OrderSummary>, CommandError> {
    let sql = format!("{SELECT} WHERE $1::bigint IS NULL OR p.id < $1 ORDER BY p.id DESC LIMIT $2");
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(before)
        .bind(limit);
    let rows: Vec<Row> = rows.fetch_all(db).await?;
    rows.iter().map(summary).collect()
}

async fn with_lines(db: &PgPool, row: Option<Row>) -> Result<Option<Order>, CommandError> {
    let Some(row) = row else { return Ok(None) };
    let currency = currency(&row)?;
    let summary = summary(&row)?;
    let sql = r#"SELECT variant_id, product_id, sku, name, options, quantity, total, discount, tax
         FROM "order".line WHERE purchase_id = $1 ORDER BY place"#;
    let lines = sqlx::query_as(sql).bind(row.id);
    let lines: Vec<LineRow> = lines.fetch_all(db).await?;
    let amount = |minor| Amount::from_minor(minor, currency);
    let lines = lines.into_iter().map(|line| OrderLine {
        variant: line.variant_id,
        product: line.product_id,
        sku: line.sku,
        name: line.name,
        options: line.options.0,
        quantity: u32::try_from(line.quantity).unwrap_or(u32::MAX),
        total: amount(line.total),
        discount: amount(line.discount),
        tax: amount(line.tax),
    });
    Ok(Some(Order {
        summary,
        lines: lines.collect(),
        discounts: row.discounts.0,
        taxes: row.taxes.0,
        shipping_method: row.shipping_method,
        shipping_name: row.shipping_name,
        address: Address {
            name: row.name,
            company: row.company,
            street: row.street,
            city: row.city,
            region: row.region,
            postcode: row.postcode,
            country: row.country,
            phone: row.phone,
        },
    }))
}
