//! The only place with SQL. The name of the schema is a word of SQL, so it needs quotes.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, SystemTime};

use catalog::api::{ChannelCode, ChannelPlace, channel_places};
use checkout::api::{Calculation, Totals};
use ecomminux_kernel::api::{LocalTime, Time, TimeZone};
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::money::{Amount, Currency};
use payment::api::Payment;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::postgres::{PgConnection, PgExecutor, PgPool};
use sqlx::types::Json;

use crate::data::Tracked;
use crate::find::{Group, Sum, Wanted};
use crate::number;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[non_exhaustive]
#[schemars(rename = "OrderState")]
pub enum State {
    /// The result of the payment is not known, or a transfer has not come yet. The goods are reserved.
    Pending,
    /// The shop can send the goods, which are reserved. The buyer has paid, pays at the door, or it costs nothing.
    Confirmed,
    /// It holds nothing any more.
    Cancelled,
}

impl State {
    /// As it is saved, and in the change log.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Confirmed => "confirmed",
            Self::Cancelled => "cancelled",
        }
    }
}

/// Where the goods go.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct Address {
    #[schemars(extend("x-personal" = true))]
    pub name: String,
    #[schemars(extend("x-personal" = true))]
    pub company: Option<String>,
    #[schemars(extend("x-personal" = true))]
    pub street: String,
    #[schemars(extend("x-personal" = true))]
    pub city: String,
    #[schemars(extend("x-personal" = true))]
    pub region: Option<String>,
    #[schemars(extend("x-personal" = true))]
    pub postcode: Option<String>,
    pub country: String,
    #[schemars(extend("x-personal" = true))]
    pub phone: Option<String>,
}

/// An order without its details.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct OrderSummary {
    pub id: i64,
    /// For people, such as `K7M-2QX-94T`.
    pub number: String,
    pub state: State,
    /// `payment_declined`, or a [`CancelReason`](crate::api::CancelReason). `None` unless it is cancelled.
    pub cancel_reason: Option<String>,
    pub channel: ChannelCode,
    pub market: i64,
    /// 1 if a guest has ordered, 0 if it was a customer. It never changes, also if the guest registers later.
    pub guest: u8,
    /// The customer who has ordered. `None` for a guest.
    pub customer: Option<i64>,
    /// Before discounts.
    pub goods: Amount,
    pub discount: Amount,
    /// `None` if nothing is shipped.
    pub shipping: Option<Amount>,
    pub tax: Amount,
    /// What the buyer pays.
    pub total: Amount,
    pub prices_include_tax: bool,
    #[schemars(extend("x-personal" = true))]
    pub email: String,
    /// `None` if it costs nothing.
    pub payment: Option<i64>,
    pub created_at: Time,
    /// For showing it to a person. The same for the other times.
    pub created_at_local: LocalTime,
    /// When it got its state of now. `None` while it is pending.
    pub finished_at: Option<Time>,
    pub finished_at_local: Option<LocalTime>,
    /// That of the channel when it was ordered, which never changes. An order from before this was saved has that of the channel now.
    pub time_zone: TimeZone,
}

/// An order as it was bought. Later changes of products and prices are not in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct Order {
    #[serde(flatten)]
    pub summary: OrderSummary,
    pub lines: Vec<OrderLine>,
    /// For showing them, as in the totals of the checkout. The same for `taxes`.
    #[schemars(extend("x-personal" = false))]
    pub discounts: Value,
    #[schemars(extend("x-personal" = false))]
    pub taxes: Value,
    /// `None` if nothing is shipped.
    pub shipping_method: Option<String>,
    pub shipping_name: Option<String>,
    pub address: Address,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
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
    pub(crate) time_zone: &'a TimeZone,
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
    let sql = r#"INSERT INTO sales.purchase (number, owner, channel_id, market_id, currency, goods, discount, shipping, tax,
             total, prices_include_tax, shipping_method, shipping_name, email, name, company, street, city, region,
             postcode, country, phone, discounts, taxes, time_zone)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22,
             $23, $24, $25)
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
    let row = row.bind(new.time_zone);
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
    let sql = r#"INSERT INTO sales.line (purchase_id, place, product_id, variant_id, sku, name, options, quantity, total,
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
    payment: &Payment,
) -> Result<(), CommandError> {
    let until = payment
        .until
        .map(|until| until.0.duration_since(SystemTime::UNIX_EPOCH));
    let until = until
        .transpose()
        .map_err(|_| CommandError::internal("a time before 1970"))?;
    let until = until.map(|until| i64::try_from(until.as_micros()).unwrap_or(i64::MAX));
    let sql = r#"UPDATE sales.purchase SET payment_id = $2,
             wait_until = timestamptz 'epoch' + $3 * interval '1 microsecond' WHERE id = $1"#;
    sqlx::query(sql)
        .bind(order)
        .bind(payment.id)
        .bind(until)
        .execute(db)
        .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub(crate) struct Locked {
    pub(crate) number: String,
    pub(crate) state: State,
    #[sqlx(rename = "payment_id")]
    pub(crate) payment: Option<i64>,
}

/// Nobody else can change this order until the end of the command.
pub(crate) async fn lock(db: &mut PgConnection, id: i64) -> Result<Option<Locked>, CommandError> {
    let sql = r#"SELECT number, state, payment_id FROM sales.purchase WHERE id = $1 FOR UPDATE"#;
    Ok(sqlx::query_as(sql).bind(id).fetch_optional(db).await?)
}

/// The order must be locked. Only a cancelled one has a reason.
pub(crate) async fn finish(
    db: &mut PgConnection,
    id: i64,
    state: State,
    cancel_reason: Option<&str>,
) -> Result<(), CommandError> {
    let sql = r#"UPDATE sales.purchase SET state = $2, finished_at = clock_timestamp(), cancel_reason = $3
         WHERE id = $1"#;
    sqlx::query(sql)
        .bind(id)
        .bind(state.word())
        .bind(cancel_reason)
        .execute(db)
        .await?;
    Ok(())
}

/// The ID and the payment of an order of this owner.
pub(crate) async fn payment_of(
    db: impl PgExecutor<'_>,
    number: &str,
    owner: &str,
) -> Result<Option<(i64, Option<i64>)>, CommandError> {
    let sql = r#"SELECT id, payment_id FROM sales.purchase WHERE number = $1 AND owner = $2"#;
    let row = sqlx::query_as(sql).bind(number).bind(owner);
    Ok(row.fetch_optional(db).await?)
}

pub(crate) async fn payment_of_order(db: &PgPool, id: i64) -> Result<Option<i64>, CommandError> {
    let sql = r#"SELECT payment_id FROM sales.purchase WHERE id = $1 AND payment_id IS NOT NULL"#;
    Ok(sqlx::query_scalar(sql).bind(id).fetch_optional(db).await?)
}

/// The pending orders of these payments.
pub(crate) async fn orders_of(
    db: &mut PgConnection,
    payments: &[i64],
) -> Result<Vec<i64>, CommandError> {
    let sql = r#"SELECT id FROM sales.purchase WHERE payment_id = ANY ($1) AND state = 'pending' ORDER BY id"#;
    Ok(sqlx::query_scalar(sql).bind(payments).fetch_all(db).await?)
}

/// The orders of these payments, in any state.
pub(crate) async fn all_orders_of(
    db: &mut PgConnection,
    payments: &[i64],
) -> Result<Vec<i64>, CommandError> {
    let sql = "SELECT id FROM sales.purchase WHERE payment_id = ANY ($1) ORDER BY id";
    Ok(sqlx::query_scalar(sql).bind(payments).fetch_all(db).await?)
}

/// The state and the payment of any order.
pub(crate) async fn state_of(db: &PgPool, id: i64) -> Result<(State, Option<i64>), CommandError> {
    let sql = r#"SELECT state, payment_id FROM sales.purchase WHERE id = $1"#;
    let row = sqlx::query_as(sql).bind(id).fetch_optional(db).await?;
    row.ok_or(CommandError::NotFound("order"))
}

/// Which of these orders are pending, and how long they still have time.
pub(crate) async fn open_of(
    db: &mut PgConnection,
    orders: &[i64],
) -> Result<Vec<(i64, Duration)>, CommandError> {
    let sql = r#"SELECT id, greatest(extract(epoch FROM wait_until - now()), 0)::float8 FROM sales.purchase
         WHERE id = ANY ($1) AND state = 'pending' ORDER BY id"#;
    let found: Vec<(i64, f64)> = sqlx::query_as(sql).bind(orders).fetch_all(db).await?;
    let found = found.into_iter();
    Ok(found
        .map(|(id, wait)| (id, Duration::from_secs_f64(wait)))
        .collect())
}

/// Some pending orders, above the ID `after`.
pub(crate) async fn open(db: &PgPool, after: i64) -> Result<Vec<i64>, CommandError> {
    let sql = r#"SELECT id FROM sales.purchase WHERE state = 'pending' AND id > $1
         ORDER BY id LIMIT 500"#;
    Ok(sqlx::query_scalar(sql).bind(after).fetch_all(db).await?)
}

/// Some confirmed orders, above the ID `after`.
pub(crate) async fn confirmed(
    db: &PgPool,
    after: i64,
    limit: i64,
) -> Result<Vec<i64>, CommandError> {
    let sql = r#"SELECT id FROM sales.purchase WHERE state = 'confirmed' AND id > $1
         ORDER BY id LIMIT $2"#;
    let rows = sqlx::query_scalar(sql).bind(after).bind(limit);
    Ok(rows.fetch_all(db).await?)
}

/// Some payments of pending orders, above the ID `after`.
pub(crate) async fn pending(db: &PgPool, after: i64) -> Result<Vec<i64>, CommandError> {
    let sql = r#"SELECT payment_id FROM sales.purchase WHERE state = 'pending' AND payment_id > $1
         ORDER BY payment_id LIMIT 500"#;
    Ok(sqlx::query_scalar(sql).bind(after).fetch_all(db).await?)
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    number: String,
    channel_id: i64,
    market_id: i64,
    guest: i16,
    customer_id: Option<i64>,
    state: State,
    cancel_reason: Option<String>,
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
    finished: Option<i64>,
    time_zone: Option<TimeZone>,
}

#[derive(sqlx::FromRow)]
struct LineRow {
    purchase_id: i64,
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

/// In the order of the rows.
async fn summaries(
    db: impl PgExecutor<'_>,
    rows: &[Row],
) -> Result<Vec<OrderSummary>, CommandError> {
    let channels: Vec<_> = rows.iter().map(|row| row.channel_id).collect();
    let places = match channels.is_empty() {
        true => HashMap::new(),
        false => channel_places(db, &channels).await?,
    };
    rows.iter().map(|row| summary(row, &places)).collect()
}

fn time(micros: i64) -> Time {
    Time(SystemTime::UNIX_EPOCH + Duration::from_micros(micros.unsigned_abs()))
}

fn summary(row: &Row, places: &HashMap<i64, ChannelPlace>) -> Result<OrderSummary, CommandError> {
    let place = places.get(&row.channel_id);
    let place = place.ok_or_else(|| CommandError::internal("an order has no channel"))?;
    let time_zone = row.time_zone.as_ref().unwrap_or(&place.time_zone);
    let created_at = time(row.created);
    let finished_at = row.finished.map(time);
    let currency = currency(row)?;
    let amount = |minor| Amount::from_minor(minor, currency);
    Ok(OrderSummary {
        id: row.id,
        number: number::show(&row.number),
        state: row.state,
        cancel_reason: row.cancel_reason.clone(),
        channel: place.code.clone(),
        market: row.market_id,
        guest: u8::from(row.guest != 0),
        customer: row.customer_id,
        goods: amount(row.goods),
        discount: amount(row.discount),
        shipping: row.shipping.map(amount),
        tax: amount(row.tax),
        total: amount(row.total),
        prices_include_tax: row.prices_include_tax,
        email: row.email.clone(),
        payment: row.payment_id,
        created_at,
        created_at_local: created_at.local(time_zone),
        finished_at,
        finished_at_local: finished_at.map(|time| time.local(time_zone)),
        time_zone: time_zone.clone(),
    })
}

/// All columns of a row, and the times in microseconds.
const SELECT: &str = r#"SELECT p.*, (extract(epoch FROM p.created_at) * 1000000)::bigint AS created,
    (extract(epoch FROM p.finished_at) * 1000000)::bigint AS finished FROM sales.purchase p"#;

pub(crate) async fn by_id(db: &mut PgConnection, id: i64) -> Result<Option<Order>, CommandError> {
    let sql = sqlx::AssertSqlSafe(format!("{SELECT} WHERE p.id = $1"));
    let row = sqlx::query_as(sql)
        .bind(id)
        .fetch_optional(&mut *db)
        .await?;
    with_lines(db, row).await
}

/// In the order of the IDs. Unknown ones are left out.
pub(crate) async fn by_ids(db: &PgPool, ids: &[i64]) -> Result<Vec<OrderSummary>, CommandError> {
    let sql = format!("{SELECT} WHERE p.id = ANY ($1) ORDER BY array_position($1, p.id)");
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(sql)).bind(ids);
    let rows: Vec<Row> = rows.fetch_all(db).await?;
    summaries(db, &rows).await
}

/// Only an order of this owner.
pub(crate) async fn by_number(
    db: &PgPool,
    number: &str,
    owner: &str,
) -> Result<Option<Order>, CommandError> {
    let sql = sqlx::AssertSqlSafe(format!("{SELECT} WHERE p.number = $1 AND p.owner = $2"));
    let row = sqlx::query_as(sql).bind(number).bind(owner);
    let row = row.fetch_optional(db).await?;
    with_lines(&mut *db.acquire().await?, row).await
}

/// All orders of a customer, the oldest first.
pub(crate) async fn of_customer(db: &PgPool, customer: i64) -> Result<Vec<Order>, CommandError> {
    let sql = format!("{SELECT} WHERE p.customer_id = $1 ORDER BY p.id");
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(sql)).bind(customer);
    let rows = rows.fetch_all(db).await?;
    all_with_lines(&mut *db.acquire().await?, rows).await
}

/// Writes down which orders this customer has. Changes nothing in them.
pub(crate) async fn track_deleted(
    db: &mut PgConnection,
    customer: i64,
) -> Result<(), CommandError> {
    let sql = "INSERT INTO sales.deleted_customer_order (purchase_id, customer_id, ordered_at)
         SELECT id, customer_id, created_at FROM sales.purchase WHERE customer_id = $1";
    sqlx::query(sql).bind(customer).execute(db).await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct TrackedRow {
    purchase_id: i64,
    number: String,
    customer_id: i64,
    channel_id: i64,
    time_zone: Option<TimeZone>,
    ordered: i64,
    deleted: i64,
    cleaned: Option<i64>,
}

/// The orders of customers who are gone, above the ID `after`, the oldest first.
pub(crate) async fn tracked(
    db: &PgPool,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<Tracked>, CommandError> {
    let sql = "SELECT d.purchase_id, p.number, d.customer_id, p.channel_id, p.time_zone,
             (extract(epoch FROM d.ordered_at) * 1000000)::bigint AS ordered,
             (extract(epoch FROM d.deleted_at) * 1000000)::bigint AS deleted,
             (extract(epoch FROM d.cleaned_at) * 1000000)::bigint AS cleaned
         FROM sales.deleted_customer_order d JOIN sales.purchase p ON p.id = d.purchase_id
         WHERE $1::bigint IS NULL OR d.purchase_id > $1 ORDER BY d.purchase_id LIMIT $2";
    let rows = sqlx::query_as(sql).bind(after).bind(limit);
    let rows: Vec<TrackedRow> = rows.fetch_all(db).await?;
    let channels: Vec<_> = rows.iter().map(|row| row.channel_id).collect();
    let places = channel_places(db, &channels).await?;
    let tracked = rows.into_iter().map(|row| {
        let of_channel = || Some(places.get(&row.channel_id)?.time_zone.clone());
        let time_zone = row.time_zone.or_else(of_channel);
        let time_zone =
            time_zone.ok_or_else(|| CommandError::internal("an order has no channel"))?;
        let (ordered_at, deleted_at) = (time(row.ordered), time(row.deleted));
        let cleaned_at = row.cleaned.map(time);
        Ok(Tracked {
            order: row.purchase_id,
            number: number::show(&row.number),
            customer: row.customer_id,
            ordered_at,
            ordered_at_local: ordered_at.local(&time_zone),
            deleted_at,
            deleted_at_local: deleted_at.local(&time_zone),
            cleaned_at,
            cleaned_at_local: cleaned_at.map(|time| time.local(&time_zone)),
            time_zone,
        })
    });
    tracked.collect()
}

/// Old orders of deleted customers that still have their personal data, and whether they are pending or were until yesterday. Other modules
/// hear a moment later that an order is confirmed, and then need the address.
pub(crate) async fn old_tracked(
    db: &mut PgConnection,
    years: i32,
) -> Result<Vec<(i64, bool)>, CommandError> {
    let sql = "SELECT p.id, p.state = 'pending' OR coalesce(p.finished_at > now() - interval '1 day', false)
         FROM sales.deleted_customer_order d
         JOIN sales.purchase p ON p.id = d.purchase_id
         WHERE d.cleaned_at IS NULL AND d.ordered_at < now() - make_interval(years => $1) ORDER BY p.id";
    Ok(sqlx::query_as(sql).bind(years).fetch_all(db).await?)
}

/// Until the end of the command, nobody else cleans orders. Reading goes on.
pub(crate) async fn lock_tracked(db: &mut PgConnection) -> Result<(), CommandError> {
    let sql = "LOCK TABLE sales.deleted_customer_order IN SHARE ROW EXCLUSIVE MODE";
    sqlx::query(sql).execute(db).await?;
    Ok(())
}

pub(crate) async fn lock_all(db: &mut PgConnection, orders: &[i64]) -> Result<(), CommandError> {
    let sql = "SELECT FROM sales.purchase WHERE id = ANY ($1) ORDER BY id FOR UPDATE";
    sqlx::query(sql).bind(orders).execute(db).await?;
    Ok(())
}

/// The amounts, the goods and the country stay, so all sums are as before. The orders must be locked.
pub(crate) async fn clean(db: &mut PgConnection, orders: &[i64]) -> Result<(), CommandError> {
    let sql = "UPDATE sales.purchase SET email = '', name = '', company = NULL, street = '', city = '', region = NULL,
             postcode = NULL, phone = NULL WHERE id = ANY ($1)";
    sqlx::query(sql).bind(orders).execute(&mut *db).await?;
    // It has the postcode, and without it the result would be another one.
    let sql = "DELETE FROM sales.calculation WHERE purchase_id = ANY ($1)";
    sqlx::query(sql).bind(orders).execute(&mut *db).await?;
    let sql = "UPDATE sales.deleted_customer_order SET cleaned_at = clock_timestamp() WHERE purchase_id = ANY ($1)";
    sqlx::query(sql).bind(orders).execute(db).await?;
    Ok(())
}

/// The time zones for orders from before it was saved: those that their channels have now.
struct OldZones {
    channels: Vec<i64>,
    zones: Vec<TimeZone>,
}

async fn old_zones(db: &PgPool) -> Result<OldZones, CommandError> {
    let sql = "SELECT DISTINCT channel_id FROM sales.purchase WHERE time_zone IS NULL";
    let channels: Vec<i64> = sqlx::query_scalar(sql).fetch_all(db).await?;
    if channels.is_empty() {
        let zones = Vec::new();
        return Ok(OldZones { channels, zones });
    }
    let places = channel_places(db, &channels).await?.into_iter();
    let (channels, zones) = places.map(|(id, place)| (id, place.time_zone)).unzip();
    Ok(OldZones { channels, zones })
}

/// The day that an order shows. `$1` and `$2` are the old zones.
const DAY: &str = "(p.created_at AT TIME ZONE coalesce(p.time_zone, ($2::text[])[array_position($1::bigint[], p.channel_id)], 'UTC'))::date";

/// The conditions for `$1` to `$9`. An index finds the times, a day more at each end, and then the local day decides.
fn conditions(wanted: &Wanted) -> String {
    let either = |is_wanted: bool, condition: &str, unused: &str| match is_wanted {
        true => condition.to_owned(),
        false => format!("{unused} IS NULL"),
    };
    [
        either(wanted.guest.is_some(), "p.guest = $3", "$3::smallint"),
        either(wanted.state.is_some(), "p.state = $4", "$4::text"),
        either(
            wanted.from.is_some(),
            &format!("(p.created_at >= ($5::text::date - 1)::timestamp AT TIME ZONE 'UTC' AND {DAY} >= $5::text::date)"),
            "$5::text",
        ),
        either(
            wanted.until.is_some(),
            &format!("(p.created_at < ($6::text::date + 2)::timestamp AT TIME ZONE 'UTC' AND {DAY} <= $6::text::date)"),
            "$6::text",
        ),
        either(wanted.number.is_some(), "p.number = $7", "$7::text"),
        either(wanted.email.is_some(), "lower(p.email) = lower($8)", "$8::text"),
        either(wanted.customer.is_some(), "p.customer_id = $9", "$9::bigint"),
    ]
    .join(" AND ")
}

/// Binds `$1` to `$9`.
macro_rules! bind_wanted {
    ($query:expr, $old:expr, $wanted:expr) => {
        $query
            .bind(&$old.channels)
            .bind($old.zones.iter().map(TimeZone::name).collect::<Vec<_>>())
            .bind($wanted.guest.map(i16::from))
            .bind($wanted.state.map(State::word))
            .bind($wanted.from.as_deref())
            .bind($wanted.until.as_deref())
            .bind($wanted.number.as_deref())
            .bind($wanted.email.as_deref())
            .bind($wanted.customer)
    };
}

/// The newest first, below the ID `before`.
pub(crate) async fn newest(
    db: &PgPool,
    before: Option<i64>,
    wanted: &Wanted,
    limit: i64,
) -> Result<Vec<OrderSummary>, CommandError> {
    let old = old_zones(db).await?;
    let sql = format!(
        "{SELECT} WHERE {} AND ($10::bigint IS NULL OR p.id < $10) ORDER BY p.id DESC LIMIT $11",
        conditions(wanted)
    );
    let rows = bind_wanted!(sqlx::query_as(sqlx::AssertSqlSafe(sql)), old, wanted);
    let rows: Vec<Row> = rows.bind(before).bind(limit).fetch_all(db).await?;
    summaries(db, &rows).await
}

#[derive(sqlx::FromRow)]
struct SumRow {
    currency: String,
    /// In the order of the question.
    groups: Vec<String>,
    name: Option<String>,
    orders: i64,
    quantity: Option<i64>,
    total: i64,
}

/// All texts in the SQL are from here, and none from the question.
fn expression(group: Group) -> String {
    match group {
        Group::Day => format!("to_char({DAY}, 'YYYY-MM-DD')"),
        Group::Week => format!("to_char(date_trunc('week', {DAY}::timestamp), 'YYYY-MM-DD')"),
        Group::Month => format!("to_char({DAY}, 'YYYY-MM')"),
        Group::State => "p.state".to_owned(),
        Group::Channel => "p.channel_id::text".to_owned(),
        Group::Country => "p.country".to_owned(),
        Group::Guest => "p.guest::text".to_owned(),
        Group::Product => "l.product_id::text".to_owned(),
    }
}

pub(crate) async fn sums(
    db: &PgPool,
    wanted: &Wanted,
    by: &[Group],
    limit: i64,
) -> Result<Vec<Sum>, CommandError> {
    let old = old_zones(db).await?;
    let groups: Vec<_> = by.iter().map(|&group| expression(group)).collect();
    // Arrays begin with 1.
    let times = (1..).zip(by).filter(|(_, group)| group.is_time());
    let order: String = times
        .map(|(place, _)| format!("groups[{place}], "))
        .collect();
    let groups = format!("ARRAY[{}]::text[]", groups.join(", "));
    // An order with several lines must not count several times.
    let (from, what) = match by.contains(&Group::Product) {
        true => (
            "sales.purchase p JOIN sales.line l ON l.purchase_id = p.id",
            "(array_agg(l.name ORDER BY p.id DESC))[1] AS name, count(DISTINCT p.id) AS orders,
                sum(l.quantity)::bigint AS quantity, sum(l.total - l.discount)::bigint AS total",
        ),
        false => (
            "sales.purchase p",
            "NULL::text AS name, count(*) AS orders, NULL::bigint AS quantity, sum(p.total)::bigint AS total",
        ),
    };
    let sql = format!(
        "SELECT currency, groups, name, orders, quantity, total FROM (
             SELECT p.currency, {groups} AS groups, {what} FROM {from}
             WHERE {} GROUP BY 1, 2
         ) AS found ORDER BY currency, {order}total DESC, groups LIMIT $10",
        conditions(wanted)
    );
    let rows = bind_wanted!(sqlx::query_as(sqlx::AssertSqlSafe(sql)), old, wanted);
    let rows: Vec<SumRow> = rows.bind(limit).fetch_all(db).await?;
    let channels = rows.iter().flat_map(|row| row.groups.iter().zip(by));
    let channels = channels.filter(|(_, group)| **group == Group::Channel);
    let channels: Vec<i64> = channels.filter_map(|(id, _)| id.parse().ok()).collect();
    let places = match channels.is_empty() {
        true => HashMap::new(),
        false => channel_places(db, &channels).await?,
    };
    let lines = rows.into_iter().map(|row| {
        let currency: Result<Currency, _> = row.currency.parse();
        let currency = currency.map_err(|_| CommandError::internal("an unknown currency"))?;
        let named = by.iter().zip(row.groups).map(|(&group, value)| {
            let place = value.parse().ok().and_then(|id: i64| places.get(&id));
            let value = match (group, place) {
                (Group::Channel, Some(place)) => place.code.to_string(),
                _ => value,
            };
            (group.word(), value)
        });
        Ok(Sum {
            currency,
            by: named.collect(),
            name: row.name,
            orders: u32::try_from(row.orders).unwrap_or(u32::MAX),
            quantity: row
                .quantity
                .map(|sold| u32::try_from(sold).unwrap_or(u32::MAX)),
            total: Amount::from_minor(row.total, currency),
        })
    });
    lines.collect()
}

pub(crate) async fn add_calculation(
    db: &mut PgConnection,
    id: i64,
    facts: &Calculation,
) -> Result<(), CommandError> {
    let sql = "INSERT INTO sales.calculation (purchase_id, record) VALUES ($1, $2)";
    sqlx::query(sql)
        .bind(id)
        .bind(Json(facts))
        .execute(db)
        .await?;
    Ok(())
}

/// `None` for an order from before.
pub(crate) async fn calculation(
    db: impl PgExecutor<'_>,
    id: i64,
) -> Result<Option<Calculation>, CommandError> {
    let sql = "SELECT record FROM sales.calculation WHERE purchase_id = $1";
    let found: Option<Json<Calculation>> =
        sqlx::query_scalar(sql).bind(id).fetch_optional(db).await?;
    Ok(found.map(|found| found.0))
}

/// The orders of these payments, by payment.
pub(crate) async fn by_payments(
    db: &PgPool,
    payments: &[i64],
) -> Result<HashMap<i64, OrderSummary>, CommandError> {
    let sql = format!("{SELECT} WHERE p.payment_id = ANY ($1)");
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(sql)).bind(payments);
    let rows: Vec<Row> = rows.fetch_all(db).await?;
    let orders = summaries(db, &rows).await?.into_iter();
    Ok(orders
        .filter_map(|order| Some((order.payment?, order)))
        .collect())
}

/// Pending orders that are older than this, or whose time is over for so long, the oldest first, above the ID `after`.
pub(crate) async fn stuck(
    db: &PgPool,
    age: Duration,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<OrderSummary>, CommandError> {
    let sql = format!(
        "{SELECT} WHERE p.state = 'pending' AND coalesce(p.wait_until, p.created_at) < now() - make_interval(secs => $1)
             AND ($2::bigint IS NULL OR p.id > $2) ORDER BY p.id LIMIT $3"
    );
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(age.as_secs_f64())
        .bind(after)
        .bind(limit);
    let rows: Vec<Row> = rows.fetch_all(db).await?;
    summaries(db, &rows).await
}

async fn with_lines(
    db: &mut PgConnection,
    row: Option<Row>,
) -> Result<Option<Order>, CommandError> {
    Ok(all_with_lines(db, Vec::from_iter(row)).await?.pop())
}

/// In the order of the rows.
async fn all_with_lines(db: &mut PgConnection, rows: Vec<Row>) -> Result<Vec<Order>, CommandError> {
    let summaries = summaries(&mut *db, &rows).await?;
    let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
    let sql = r#"SELECT purchase_id, variant_id, product_id, sku, name, options, quantity, total, discount, tax
         FROM sales.line WHERE purchase_id = ANY ($1) ORDER BY purchase_id, place"#;
    let found: Vec<LineRow> = sqlx::query_as(sql).bind(ids).fetch_all(db).await?;
    let mut lines: HashMap<_, Vec<_>> = HashMap::new();
    for line in found {
        lines.entry(line.purchase_id).or_default().push(line);
    }
    let orders = rows.into_iter().zip(summaries).map(|(row, summary)| {
        let currency = currency(&row)?;
        let amount = |minor| Amount::from_minor(minor, currency);
        let lines = lines.remove(&row.id).unwrap_or_default().into_iter();
        let lines = lines.map(|line| OrderLine {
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
        Ok(Order {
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
        })
    });
    orders.collect()
}
