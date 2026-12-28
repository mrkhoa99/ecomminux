//! The only place with SQL.

use std::time::{Duration, SystemTime};

use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::{CommandError, Version};
use ecomminux_kernel::money::Amount;
use serde::{Deserialize, Serialize};
use sqlx::AssertSqlSafe;
use sqlx::postgres::{PgConnection, PgExecutor};

use crate::provider::{Ask, Reason, Token};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum State {
    /// The provider was not asked yet.
    New,
    /// The provider was asked, and the result is not known. The money may be gone.
    Sent,
    /// The provider waits, usually for the buyer.
    Waiting,
    Approved,
    Declined,
}

impl State {
    /// Will it never change again?
    pub const fn is_final(self) -> bool {
        matches!(self, Self::Approved | Self::Declined)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Payment {
    pub id: i64,
    /// What it is for, such as `sales.order/12`. `None` for a trial.
    pub purpose: Option<String>,
    pub market: i64,
    pub provider: String,
    /// No real money was taken.
    pub test: bool,
    pub amount: Amount,
    pub state: State,
    /// The name of the payment at the provider.
    pub reference: Option<String>,
    /// Only if it was declined.
    pub reason: Option<Reason>,
    /// Where the buyer confirms it. Only while it is waiting.
    pub url: Option<String>,
    pub created_at: Time,
    pub changed_at: Time,
}

/// A payment with what only this module knows.
#[derive(Debug)]
pub(crate) struct Known {
    pub(crate) payment: Payment,
    pub(crate) key: String,
    pub(crate) token: Option<Token>,
    pub(crate) tries: i32,
    pub(crate) is_busy: bool,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    key: String,
    purpose: Option<String>,
    market_id: i64,
    provider: String,
    test: bool,
    minor: i64,
    currency: String,
    token: Option<String>,
    state: State,
    reference: Option<String>,
    reason: Option<Reason>,
    url: Option<String>,
    tries: i32,
    is_busy: bool,
    created: i64,
    changed: i64,
}

const COLUMNS: &str = "id, key::text AS key, purpose, market_id, provider, test, minor, currency, token, state, reference,
    reason, url, tries, coalesce(busy_until > clock_timestamp(), false) AS is_busy,
    (extract(epoch FROM created_at) * 1000000)::bigint AS created,
    (extract(epoch FROM changed_at) * 1000000)::bigint AS changed";

impl TryFrom<Row> for Known {
    type Error = CommandError;

    fn try_from(row: Row) -> Result<Self, CommandError> {
        let currency = row.currency.parse();
        let currency = currency.map_err(|_| CommandError::internal("an unknown currency"))?;
        let time = |micros: i64| {
            Time(SystemTime::UNIX_EPOCH + Duration::from_micros(micros.unsigned_abs()))
        };
        let payment = Payment {
            id: row.id,
            purpose: row.purpose,
            market: row.market_id,
            provider: row.provider,
            test: row.test,
            amount: Amount::from_minor(row.minor, currency),
            state: row.state,
            reference: row.reference,
            reason: row.reason,
            url: row.url,
            created_at: time(row.created),
            changed_at: time(row.changed),
        };
        Ok(Self {
            payment,
            key: row.key,
            token: row.token.map(Token::new),
            tries: row.tries,
            is_busy: row.is_busy,
        })
    }
}

pub(crate) struct NewRow<'a> {
    pub(crate) purpose: Option<&'a str>,
    pub(crate) market: i64,
    pub(crate) provider: &'a str,
    pub(crate) test: bool,
    pub(crate) amount: Amount,
    pub(crate) token: &'a Token,
}

/// `None` if there is a payment for this purpose already.
pub(crate) async fn add(
    db: &mut PgConnection,
    new: &NewRow<'_>,
) -> Result<Option<i64>, CommandError> {
    let sql =
        "INSERT INTO payment.payment (purpose, market_id, provider, test, minor, currency, token)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (purpose) WHERE state <> 'declined' DO NOTHING RETURNING id";
    let row = sqlx::query_scalar(sql).bind(new.purpose).bind(new.market);
    let row = row.bind(new.provider).bind(new.test);
    let row = row.bind(new.amount.minor());
    let row = row.bind(new.amount.currency().to_string());
    Ok(row.bind(new.token.reveal()).fetch_optional(db).await?)
}

/// Nobody else can change it until the end of the command.
pub(crate) async fn lock(db: &mut PgConnection, id: i64) -> Result<Option<Known>, CommandError> {
    let sql = format!("SELECT {COLUMNS} FROM payment.payment WHERE id = $1 FOR UPDATE");
    let row: Option<Row> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(db)
        .await?;
    row.map(Known::try_from).transpose()
}

pub(crate) async fn payment(
    db: impl PgExecutor<'_>,
    id: i64,
) -> Result<Option<Payment>, CommandError> {
    let sql = format!("SELECT {COLUMNS} FROM payment.payment WHERE id = $1");
    let row: Option<Row> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(db)
        .await?;
    let known = row.map(Known::try_from).transpose()?;
    Ok(known.map(|known| known.payment))
}

/// The newest first.
pub(crate) async fn payments(
    db: impl PgExecutor<'_>,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<Payment>, CommandError> {
    let sql = format!(
        "SELECT {COLUMNS} FROM payment.payment WHERE $1::bigint IS NULL OR id < $1 ORDER BY id DESC LIMIT $2"
    );
    let rows: Vec<Row> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(before)
        .bind(limit)
        .fetch_all(db)
        .await?;
    let known = rows.into_iter().map(Known::try_from);
    known.map(|known| Ok(known?.payment)).collect()
}

/// The provider will be asked now, and nobody else asks it for this time.
pub(crate) async fn mark_sent(
    db: &mut PgConnection,
    id: i64,
    state: State,
    busy: Duration,
) -> Result<(), CommandError> {
    let sql = "UPDATE payment.payment SET state = $2, tries = tries + 1,
             busy_until = clock_timestamp() + make_interval(secs => $3)
         WHERE id = $1";
    let row = sqlx::query(sql).bind(id).bind(state);
    row.bind(busy.as_secs_f64()).execute(db).await?;
    Ok(())
}

/// Only if nobody else has marked it meanwhile.
pub(crate) async fn end_busy(
    db: &mut PgConnection,
    id: i64,
    tries: i32,
) -> Result<(), CommandError> {
    let sql = "UPDATE payment.payment SET busy_until = NULL WHERE id = $1 AND tries = $2";
    sqlx::query(sql).bind(id).bind(tries).execute(db).await?;
    Ok(())
}

pub(crate) async fn save_state(
    db: &mut PgConnection,
    payment: &Payment,
) -> Result<(), CommandError> {
    let sql = "UPDATE payment.payment SET state = $2, reference = $3, reason = $4, url = $5, busy_until = NULL,
             token = CASE WHEN $6 THEN NULL ELSE token END, changed_at = clock_timestamp()
         WHERE id = $1";
    let row = sqlx::query(sql).bind(payment.id).bind(payment.state);
    let row = row.bind(&payment.reference).bind(payment.reason);
    let row = row.bind(&payment.url).bind(payment.state.is_final());
    row.execute(db).await?;
    Ok(())
}

pub(crate) async fn has_other(
    db: &mut PgConnection,
    payment: &Payment,
    reference: &str,
) -> Result<bool, CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM payment.payment
         WHERE provider = $1 AND reference = $2 AND id <> $3)";
    let found = sqlx::query_scalar(sql).bind(&payment.provider);
    Ok(found.bind(reference).bind(payment.id).fetch_one(db).await?)
}

/// The provider and the name of each method, in the order for buyers.
pub(crate) type Methods = Vec<(String, String)>;

fn lists(methods: &Methods) -> (Vec<&str>, Vec<&str>) {
    let both = methods.iter();
    both.map(|(provider, name)| (provider.as_str(), name.as_str()))
        .unzip()
}

pub(crate) async fn market(
    db: impl PgExecutor<'_>,
    market: i64,
) -> Result<Option<(Version, Methods)>, CommandError> {
    one_market(db, market, "").await
}

/// Nobody else can change it until the end of the command.
pub(crate) async fn lock_market(
    db: &mut PgConnection,
    market: i64,
) -> Result<Option<(Version, Methods)>, CommandError> {
    one_market(db, market, "FOR UPDATE").await
}

async fn one_market(
    db: impl PgExecutor<'_>,
    market: i64,
    lock: &'static str,
) -> Result<Option<(Version, Methods)>, CommandError> {
    let sql =
        format!("SELECT version, providers, names FROM payment.market WHERE market_id = $1 {lock}");
    let row = sqlx::query_as(AssertSqlSafe(sql)).bind(market);
    let row: Option<(Version, Vec<String>, Vec<String>)> = row.fetch_optional(db).await?;
    Ok(
        row.map(|(version, providers, names)| {
            (version, providers.into_iter().zip(names).collect())
        }),
    )
}

/// `None` if the market has methods already.
pub(crate) async fn add_market(
    db: &mut PgConnection,
    market: i64,
    methods: &Methods,
) -> Result<Option<Version>, CommandError> {
    let (providers, names) = lists(methods);
    let sql = "INSERT INTO payment.market (market_id, providers, names) VALUES ($1, $2, $3)
         ON CONFLICT (market_id) DO NOTHING RETURNING version";
    let row = sqlx::query_scalar(sql).bind(market).bind(providers);
    Ok(row.bind(names).fetch_optional(db).await?)
}

pub(crate) async fn save_market(
    db: &mut PgConnection,
    market: i64,
    version: Version,
    methods: &Methods,
) -> Result<(), CommandError> {
    let (providers, names) = lists(methods);
    let sql =
        "UPDATE payment.market SET version = $2, providers = $3, names = $4 WHERE market_id = $1";
    let row = sqlx::query(sql).bind(market).bind(version);
    row.bind(providers).bind(names).execute(db).await?;
    Ok(())
}

pub(crate) async fn remember_test(db: &mut PgConnection, ask: &Ask) -> Result<(), CommandError> {
    let sql = "INSERT INTO payment.test_payment VALUES ($1::uuid, $2, $3, $4) ON CONFLICT (key) DO NOTHING";
    let row = sqlx::query(sql).bind(&ask.key).bind(ask.token.reveal());
    let row = row.bind(ask.amount.minor());
    let row = row.bind(ask.amount.currency().to_string());
    row.execute(db).await?;
    Ok(())
}

pub(crate) async fn is_known_test(
    db: impl PgExecutor<'_>,
    key: &str,
) -> Result<bool, CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM payment.test_payment WHERE key = $1::uuid)";
    Ok(sqlx::query_scalar(sql).bind(key).fetch_one(db).await?)
}
