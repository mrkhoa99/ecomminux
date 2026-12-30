//! The only place with SQL.

use std::collections::HashMap;
use std::time::{Duration, SystemTime};

use ecomminux_kernel::api::{LocalTime, Time, TimeZone};
use ecomminux_kernel::command::{CommandError, Version};
use ecomminux_kernel::money::Amount;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::AssertSqlSafe;
use sqlx::postgres::{PgConnection, PgExecutor};

use crate::cancel::ON_ITS_WAY;
use crate::later::Later;
use crate::methods::NewMethod;
use crate::moves::{Move, MoveKind, MoveState};
use crate::provider::{Ask, Reason, Token};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[schemars(rename = "PaymentState")]
pub enum State {
    /// The provider was not asked yet.
    New,
    /// The provider was asked, and the result is not known. The money may be gone.
    Sent,
    /// The provider waits, usually for the buyer. Or a transfer has not come yet.
    Waiting,
    Approved,
    Declined,
    /// The buyer pays at the door.
    ToCollect,
    /// Staff have the money.
    Received,
}

impl State {
    /// Will it never change again?
    pub const fn is_final(self) -> bool {
        matches!(self, Self::Approved | Self::Declined | Self::Received)
    }

    /// May the shop send the goods? This does not always mean that it has the money.
    pub const fn lets_ship(self) -> bool {
        matches!(self, Self::Approved | Self::ToCollect | Self::Received)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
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
    /// Only if no company takes the money.
    pub later: Option<Later>,
    /// What the buyer has seen for a payment that comes later.
    pub instructions: Option<String>,
    /// The end of the time. Only for a transfer.
    pub until: Option<Time>,
    /// For showing it to a person. The same for the other times.
    pub until_local: Option<LocalTime>,
    /// The name of the payment at the provider, or what staff have entered.
    pub reference: Option<String>,
    /// Only if it was declined.
    pub reason: Option<Reason>,
    /// Where the buyer confirms it. Only while it is waiting.
    pub url: Option<String>,
    /// Since when the shop does not want the money any more.
    pub cancelled_at: Option<Time>,
    pub cancelled_at_local: Option<LocalTime>,
    pub created_at: Time,
    pub created_at_local: LocalTime,
    pub changed_at: Time,
    pub changed_at_local: LocalTime,
    /// From whoever started it, such as that of the order. A payment from before this was saved has UTC.
    pub time_zone: TimeZone,
}

/// A payment with what only this module knows.
#[derive(Debug)]
pub(crate) struct Known {
    pub(crate) payment: Payment,
    pub(crate) key: String,
    pub(crate) token: Option<Token>,
    pub(crate) tries: i32,
    pub(crate) notices: i64,
    pub(crate) is_busy: bool,
    /// A transfer that is still open, but its time is over.
    pub(crate) is_over: bool,
    /// The money must still be taken after it is approved.
    pub(crate) holds_first: bool,
    /// No request from before it was cancelled can be on its way any more.
    pub(crate) is_long_cancelled: bool,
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
    notices: i64,
    is_busy: bool,
    is_over: bool,
    holds_first: bool,
    later: Option<Later>,
    instructions: Option<String>,
    due: Option<i64>,
    cancelled: Option<i64>,
    cancelled_for: Option<f64>,
    created: i64,
    changed: i64,
    time_zone: Option<TimeZone>,
}

const COLUMNS: &str = "id, key::text AS key, purpose, market_id, provider, test, minor, currency, token, state, reference,
    reason, url, tries, notices, coalesce(busy_until > clock_timestamp(), false) AS is_busy,
    (state = 'waiting' AND coalesce(due_at <= clock_timestamp(), false)) AS is_over, holds_first, later, instructions, time_zone,
    (extract(epoch FROM due_at) * 1000000)::bigint AS due,
    (extract(epoch FROM cancelled_at) * 1000000)::bigint AS cancelled,
    extract(epoch FROM clock_timestamp() - cancelled_at)::float8 AS cancelled_for,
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
        let time_zone = row.time_zone.unwrap_or_default();
        let local = |time: Time| time.local(&time_zone);
        let (until, cancelled_at) = (row.due.map(time), row.cancelled.map(time));
        let (created_at, changed_at) = (time(row.created), time(row.changed));
        let payment = Payment {
            id: row.id,
            purpose: row.purpose,
            market: row.market_id,
            provider: row.provider,
            test: row.test,
            amount: Amount::from_minor(row.minor, currency),
            state: row.state,
            later: row.later,
            instructions: row.instructions,
            until,
            until_local: until.map(local),
            reference: row.reference,
            reason: row.reason,
            url: row.url,
            cancelled_at,
            cancelled_at_local: cancelled_at.map(local),
            created_at,
            created_at_local: local(created_at),
            changed_at,
            changed_at_local: local(changed_at),
            time_zone,
        };
        Ok(Self {
            payment,
            key: row.key,
            token: row.token.map(Token::new),
            tries: row.tries,
            notices: row.notices,
            is_busy: row.is_busy,
            is_over: row.is_over,
            holds_first: row.holds_first,
            is_long_cancelled: row
                .cancelled_for
                .is_some_and(|seconds| seconds > ON_ITS_WAY.as_secs_f64()),
        })
    }
}

pub(crate) struct NewRow<'a> {
    pub(crate) purpose: Option<&'a str>,
    pub(crate) market: i64,
    pub(crate) provider: &'a str,
    pub(crate) test: bool,
    pub(crate) holds_first: bool,
    pub(crate) amount: Amount,
    /// `None` if the money comes later.
    pub(crate) token: Option<&'a Token>,
    pub(crate) later: Option<Later>,
    pub(crate) instructions: Option<&'a str>,
    /// Only for a transfer.
    pub(crate) days: Option<i32>,
    pub(crate) time_zone: &'a TimeZone,
}

/// `None` if there is a payment for this purpose already.
pub(crate) async fn add(
    db: &mut PgConnection,
    new: &NewRow<'_>,
) -> Result<Option<i64>, CommandError> {
    let sql =
        "INSERT INTO payment.payment (purpose, market_id, provider, test, minor, currency, token, state, later,
             instructions, due_at, holds_first, time_zone)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, clock_timestamp() + make_interval(hours => $11 * 24), $12, $13)
         ON CONFLICT (purpose) WHERE state <> 'declined' DO NOTHING RETURNING id";
    let row = sqlx::query_scalar(sql).bind(new.purpose).bind(new.market);
    let row = row.bind(new.provider).bind(new.test);
    let row = row.bind(new.amount.minor());
    let row = row.bind(new.amount.currency().to_string());
    let state = match new.later {
        None => State::New,
        Some(Later::OnDelivery) => State::ToCollect,
        Some(Later::Transfer) => State::Waiting,
    };
    let row = row.bind(new.token.map(Token::reveal)).bind(state);
    let row = row.bind(new.later).bind(new.instructions).bind(new.days);
    let row = row.bind(new.holds_first).bind(new.time_zone);
    Ok(row.fetch_optional(db).await?)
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
    Ok(known(db, id).await?.map(|known| known.payment))
}

/// Without a lock.
pub(crate) async fn known(db: impl PgExecutor<'_>, id: i64) -> Result<Option<Known>, CommandError> {
    let sql = format!("SELECT {COLUMNS} FROM payment.payment WHERE id = $1");
    let row: Option<Row> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(db)
        .await?;
    row.map(Known::try_from).transpose()
}

/// In any order. Unknown ones are left out.
pub(crate) async fn by_ids(
    db: impl PgExecutor<'_>,
    ids: &[i64],
) -> Result<Vec<Payment>, CommandError> {
    let sql = format!("SELECT {COLUMNS} FROM payment.payment WHERE id = ANY ($1)");
    let rows = sqlx::query_as(AssertSqlSafe(sql)).bind(ids);
    let rows: Vec<Row> = rows.fetch_all(db).await?;
    let known = rows.into_iter().map(Known::try_from);
    known.map(|known| Ok(known?.payment)).collect()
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

/// The oldest first, above the ID `after`.
pub(crate) async fn unpaid(
    db: impl PgExecutor<'_>,
    kind: &str,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<Payment>, CommandError> {
    let sql = format!(
        "SELECT {COLUMNS} FROM payment.payment
         WHERE later IS NOT NULL AND state IN ('to_collect', 'waiting') AND starts_with(purpose, $1 || '/')
             AND ($2::bigint IS NULL OR id > $2)
         ORDER BY id LIMIT $3"
    );
    let rows = sqlx::query_as(AssertSqlSafe(sql)).bind(kind).bind(after);
    let rows: Vec<Row> = rows.bind(limit).fetch_all(db).await?;
    let known = rows.into_iter().map(Known::try_from);
    known.map(|known| Ok(known?.payment)).collect()
}

/// The cancelled ones whose money is not back yet, the oldest first, above the ID `after`.
pub(crate) async fn owed(
    db: impl PgExecutor<'_>,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<Known>, CommandError> {
    let sql = format!(
        "SELECT {COLUMNS} FROM payment.payment WHERE owes AND ($1::bigint IS NULL OR id > $1) ORDER BY id LIMIT $2"
    );
    let rows = sqlx::query_as(AssertSqlSafe(sql)).bind(after);
    let rows: Vec<Row> = rows.bind(limit).fetch_all(db).await?;
    rows.into_iter().map(Known::try_from).collect()
}

pub(crate) async fn cancel(db: &mut PgConnection, id: i64) -> Result<(), CommandError> {
    let sql = "UPDATE payment.payment SET cancelled_at = clock_timestamp() WHERE id = $1";
    sqlx::query(sql).bind(id).execute(db).await?;
    Ok(())
}

/// Only for a cancelled payment.
pub(crate) async fn set_owes(
    db: &mut PgConnection,
    id: i64,
    owes: bool,
) -> Result<(), CommandError> {
    let sql = "UPDATE payment.payment SET owes = $2 WHERE id = $1 AND owes <> $2";
    sqlx::query(sql).bind(id).bind(owes).execute(db).await?;
    Ok(())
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

/// Counts a notice for each of these payments that is still open, and gives those that need a new
/// job. If a notice waits already, its job is enough. After two days, this job was given up.
pub(crate) async fn mark_noticed(
    db: &mut PgConnection,
    provider: &str,
    keys: &[&str],
    references: &[&str],
) -> Result<Vec<i64>, CommandError> {
    let sql = "WITH own AS (
             SELECT id, coalesce(noticed_at < clock_timestamp() - interval '2 days', true) AS is_new FROM payment.payment
             WHERE provider = $1 AND (key = ANY ($2::text[]::uuid[]) OR reference = ANY ($3))
                 AND state NOT IN ('approved', 'declined') AND later IS NULL
             ORDER BY id FOR UPDATE
         ), marked AS (
             UPDATE payment.payment p SET notices = p.notices + 1,
                 noticed_at = CASE WHEN own.is_new THEN clock_timestamp() ELSE p.noticed_at END
             FROM own WHERE p.id = own.id
         )
         SELECT id FROM own WHERE is_new ORDER BY id";
    let rows = sqlx::query_scalar(sql).bind(provider).bind(keys);
    Ok(rows.bind(references).fetch_all(db).await?)
}

/// The provider has answered. This is enough, unless there are more notices than before the question.
pub(crate) async fn end_notice(
    db: &mut PgConnection,
    id: i64,
    notices: i64,
) -> Result<(), CommandError> {
    let sql = "UPDATE payment.payment SET noticed_at = NULL
         WHERE id = $1 AND notices = $2 AND noticed_at IS NOT NULL";
    sqlx::query(sql).bind(id).bind(notices).execute(db).await?;
    Ok(())
}

/// Does a notice wait for a question?
pub(crate) async fn is_noticed(db: impl PgExecutor<'_>, id: i64) -> Result<bool, CommandError> {
    let sql =
        "SELECT EXISTS (SELECT FROM payment.payment WHERE id = $1 AND noticed_at IS NOT NULL)";
    Ok(sqlx::query_scalar(sql).bind(id).fetch_one(db).await?)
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

/// In the order for buyers.
pub(crate) type Methods = Vec<NewMethod>;

/// One place in each list for each method.
type Lists<T> = (Vec<T>, Vec<T>, Vec<Option<T>>, Vec<Option<i32>>);

fn lists(methods: &Methods) -> Lists<&str> {
    let all = methods.iter().map(|one| {
        let instructions = one.instructions.as_deref();
        (
            one.provider.as_str(),
            one.name.as_str(),
            instructions,
            one.days,
        )
    });
    all.collect()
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

#[derive(sqlx::FromRow)]
struct MarketRow {
    version: Version,
    providers: Vec<String>,
    names: Vec<String>,
    instructions: Vec<Option<String>>,
    days: Vec<Option<i32>>,
}

async fn one_market(
    db: impl PgExecutor<'_>,
    market: i64,
    lock: &'static str,
) -> Result<Option<(Version, Methods)>, CommandError> {
    let sql = format!(
        "SELECT version, providers, names, instructions, days FROM payment.market WHERE market_id = $1 {lock}"
    );
    let row = sqlx::query_as(AssertSqlSafe(sql)).bind(market);
    let row: Option<MarketRow> = row.fetch_optional(db).await?;
    Ok(row.map(|row| {
        let more = row.instructions.into_iter().zip(row.days);
        let all = row.providers.into_iter().zip(row.names).zip(more);
        let methods = all.map(|((provider, name), (instructions, days))| NewMethod {
            provider,
            name,
            instructions,
            days,
        });
        (row.version, methods.collect())
    }))
}

/// `None` if the market has methods already.
pub(crate) async fn add_market(
    db: &mut PgConnection,
    market: i64,
    methods: &Methods,
) -> Result<Option<Version>, CommandError> {
    let (providers, names, instructions, days) = lists(methods);
    let sql = "INSERT INTO payment.market (market_id, providers, names, instructions, days) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (market_id) DO NOTHING RETURNING version";
    let row = sqlx::query_scalar(sql).bind(market).bind(providers);
    let row = row.bind(names).bind(instructions).bind(days);
    Ok(row.fetch_optional(db).await?)
}

pub(crate) async fn save_market(
    db: &mut PgConnection,
    market: i64,
    version: Version,
    methods: &Methods,
) -> Result<(), CommandError> {
    let (providers, names, instructions, days) = lists(methods);
    let sql = "UPDATE payment.market SET version = $2, providers = $3, names = $4, instructions = $5, days = $6
         WHERE market_id = $1";
    let row = sqlx::query(sql).bind(market).bind(version);
    let row = row.bind(providers).bind(names);
    row.bind(instructions).bind(days).execute(db).await?;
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

/// A move with what only this module knows.
#[derive(Debug)]
pub(crate) struct KnownMove {
    pub(crate) one: Move,
    pub(crate) payment: i64,
    pub(crate) key: String,
    pub(crate) tries: i32,
    pub(crate) is_busy: bool,
}

#[derive(sqlx::FromRow)]
struct MoveRow {
    id: i64,
    key: String,
    payment_id: i64,
    kind: MoveKind,
    minor: i64,
    currency: String,
    state: MoveState,
    reference: Option<String>,
    note: Option<String>,
    tries: i32,
    is_busy: bool,
    created: i64,
    changed: i64,
    time_zone: Option<TimeZone>,
}

const MOVE_COLUMNS: &str = "m.id, m.key::text AS key, m.payment_id, m.kind, m.minor, p.currency, p.time_zone, m.state, m.reference, m.note, m.tries,
    coalesce(m.busy_until > clock_timestamp(), false) AS is_busy,
    (extract(epoch FROM m.created_at) * 1000000)::bigint AS created,
    (extract(epoch FROM m.changed_at) * 1000000)::bigint AS changed";

impl TryFrom<MoveRow> for KnownMove {
    type Error = CommandError;

    fn try_from(row: MoveRow) -> Result<Self, CommandError> {
        let currency = row.currency.parse();
        let currency = currency.map_err(|_| CommandError::internal("an unknown currency"))?;
        let time = |micros: i64| {
            Time(SystemTime::UNIX_EPOCH + Duration::from_micros(micros.unsigned_abs()))
        };
        let zone = row.time_zone.unwrap_or_default();
        let (created_at, changed_at) = (time(row.created), time(row.changed));
        let one = Move {
            id: row.id,
            kind: row.kind,
            amount: Amount::from_minor(row.minor, currency),
            state: row.state,
            reference: row.reference,
            note: row.note,
            created_at,
            created_at_local: created_at.local(&zone),
            changed_at,
            changed_at_local: changed_at.local(&zone),
        };
        Ok(Self {
            one,
            payment: row.payment_id,
            key: row.key,
            tries: row.tries,
            is_busy: row.is_busy,
        })
    }
}

pub(crate) struct NewMove<'a> {
    pub(crate) payment: i64,
    pub(crate) kind: MoveKind,
    pub(crate) amount: Amount,
    pub(crate) state: MoveState,
    pub(crate) reference: Option<&'a str>,
    pub(crate) note: Option<&'a str>,
}

pub(crate) async fn add_move(
    db: &mut PgConnection,
    new: &NewMove<'_>,
) -> Result<i64, CommandError> {
    let sql = "INSERT INTO payment.move (payment_id, kind, minor, state, reference, note)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id";
    let row = sqlx::query_scalar(sql).bind(new.payment).bind(new.kind);
    let row = row.bind(new.amount.minor()).bind(new.state);
    Ok(row.bind(new.reference).bind(new.note).fetch_one(db).await?)
}

/// All moves of a payment, the newest first.
pub(crate) async fn moves(
    db: impl PgExecutor<'_>,
    payment: i64,
) -> Result<Vec<Move>, CommandError> {
    let sql = format!(
        "SELECT {MOVE_COLUMNS} FROM payment.move m JOIN payment.payment p ON p.id = m.payment_id
         WHERE m.payment_id = $1 ORDER BY m.id DESC"
    );
    let rows: Vec<MoveRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(payment)
        .fetch_all(db)
        .await?;
    let known = rows.into_iter().map(KnownMove::try_from);
    known.map(|known| Ok(known?.one)).collect()
}

/// All moves of these payments, by payment, the newest first.
pub(crate) async fn moves_of(
    db: impl PgExecutor<'_>,
    payments: &[i64],
) -> Result<HashMap<i64, Vec<Move>>, CommandError> {
    let sql = format!(
        "SELECT {MOVE_COLUMNS} FROM payment.move m JOIN payment.payment p ON p.id = m.payment_id
         WHERE m.payment_id = ANY ($1) ORDER BY m.id DESC"
    );
    let rows = sqlx::query_as(AssertSqlSafe(sql)).bind(payments);
    let rows: Vec<MoveRow> = rows.fetch_all(db).await?;
    let mut found: HashMap<i64, Vec<Move>> = HashMap::new();
    for row in rows {
        let known = KnownMove::try_from(row)?;
        found.entry(known.payment).or_default().push(known.one);
    }
    Ok(found)
}

pub(crate) async fn payments_of_moves(
    db: &mut PgConnection,
    moves: &[i64],
) -> Result<Vec<i64>, CommandError> {
    let sql = "SELECT DISTINCT payment_id FROM payment.move WHERE id = ANY ($1)";
    Ok(sqlx::query_scalar(sql).bind(moves).fetch_all(db).await?)
}

/// Locks only the move. A result never makes the sum of the refunds larger.
pub(crate) async fn lock_move(
    db: &mut PgConnection,
    id: i64,
) -> Result<Option<KnownMove>, CommandError> {
    let sql = format!(
        "SELECT {MOVE_COLUMNS} FROM payment.move m JOIN payment.payment p ON p.id = m.payment_id
         WHERE m.id = $1 FOR UPDATE OF m"
    );
    let row: Option<MoveRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(db)
        .await?;
    row.map(KnownMove::try_from).transpose()
}

pub(crate) async fn move_state(
    db: impl PgExecutor<'_>,
    id: i64,
) -> Result<Option<MoveState>, CommandError> {
    let sql = "SELECT state FROM payment.move WHERE id = $1";
    Ok(sqlx::query_scalar(sql).bind(id).fetch_optional(db).await?)
}

/// The provider will be asked now, and nobody else asks it for this time.
pub(crate) async fn mark_move_sent(
    db: &mut PgConnection,
    id: i64,
    busy: Duration,
) -> Result<(), CommandError> {
    let sql = "UPDATE payment.move SET state = CASE state WHEN 'new' THEN 'sent' ELSE state END, tries = tries + 1,
             busy_until = clock_timestamp() + make_interval(secs => $2)
         WHERE id = $1";
    let row = sqlx::query(sql).bind(id).bind(busy.as_secs_f64());
    row.execute(db).await?;
    Ok(())
}

/// Only if nobody else has marked it meanwhile.
pub(crate) async fn end_move_busy(
    db: &mut PgConnection,
    id: i64,
    tries: i32,
) -> Result<(), CommandError> {
    let sql = "UPDATE payment.move SET busy_until = NULL WHERE id = $1 AND tries = $2";
    sqlx::query(sql).bind(id).bind(tries).execute(db).await?;
    Ok(())
}

/// Without a reference, the old one stays.
pub(crate) async fn save_move(
    db: &mut PgConnection,
    id: i64,
    state: MoveState,
    reference: Option<&str>,
) -> Result<(), CommandError> {
    let sql = "UPDATE payment.move SET state = $2, reference = coalesce($3, reference), busy_until = NULL,
             changed_at = clock_timestamp()
         WHERE id = $1";
    let row = sqlx::query(sql).bind(id).bind(state).bind(reference);
    row.execute(db).await?;
    Ok(())
}

/// Does another move of the same payment have this reference?
pub(crate) async fn has_other_move(
    db: &mut PgConnection,
    known: &KnownMove,
    reference: &str,
) -> Result<bool, CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM payment.move WHERE payment_id = $1 AND reference = $2 AND id <> $3)";
    let row = sqlx::query_scalar(sql).bind(known.payment).bind(reference);
    Ok(row.bind(known.one.id).fetch_one(db).await?)
}
