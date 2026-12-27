//! The only place with SQL. Moments are microseconds since 1970, and amounts are in the smallest unit of the currency.

pub(crate) mod coupons;

use ecomminux_kernel::command::{CommandError, Version};
use ecomminux_kernel::money::{Amount, Currency, Rate};
use sqlx::AssertSqlSafe;
use sqlx::postgres::{PgConnection, PgExecutor};

use crate::calculate::{Kind, Running};
use crate::check::Terms;

#[derive(Clone, Debug)]
pub(crate) struct Promotion {
    pub(crate) id: i64,
    pub(crate) version: Version,
    pub(crate) market: i64,
    pub(crate) currency: Currency,
    /// It counts only in a cart with one of its codes. It never changes.
    pub(crate) needs_code: bool,
    pub(crate) terms: Terms,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    version: Version,
    market_id: i64,
    currency: Currency,
    name: String,
    starts_at: Option<i64>,
    ends_at: Option<i64>,
    percent: Option<i64>,
    amount: Option<i64>,
    buy: Option<i64>,
    free: Option<i64>,
    minimum: Option<i64>,
    most: Option<i64>,
    combines: bool,
    needs_code: bool,
    products: Vec<i64>,
    categories: Vec<i64>,
    for_all: bool,
}

/// All columns except the IDs of products and categories.
const COLUMNS: &str = "id, version, market_id, currency, name,
     (extract(epoch FROM starts_at) * 1000000)::bigint AS starts_at,
     (extract(epoch FROM ends_at) * 1000000)::bigint AS ends_at,
     percent, amount, buy::bigint, free::bigint, minimum, most, combines, needs_code,
     products = '{}' AND categories = '{}' AS for_all";

impl Row {
    fn kind(&self) -> Result<Kind, CommandError> {
        let pieces = |number: i64| u32::try_from(number).ok();
        let kind = match (self.percent, self.amount, self.buy, self.free) {
            (Some(percent), ..) => Some(Kind::Percent(Rate::from_millionths(percent))),
            (_, Some(amount), ..) => {
                let amount = Amount::from_minor(amount, self.currency);
                Some(Kind::Amount(amount))
            }
            (_, _, Some(buy), Some(free)) => {
                let pieces = pieces(buy).zip(pieces(free));
                pieces.map(|(buy, free)| Kind::Pieces { buy, free })
            }
            _ => None,
        };
        kind.ok_or_else(|| CommandError::internal("a promotion has no kind"))
    }

    fn into_promotion(self) -> Result<Promotion, CommandError> {
        let kind = self.kind()?;
        let money = |minor| Amount::from_minor(minor, self.currency);
        Ok(Promotion {
            id: self.id,
            version: self.version,
            market: self.market_id,
            currency: self.currency,
            needs_code: self.needs_code,
            terms: Terms {
                kind,
                minimum: self.minimum.map(money),
                most: self.most.map(money),
                name: self.name,
                starts_at: self.starts_at,
                ends_at: self.ends_at,
                products: self.products,
                categories: self.categories,
                combines: self.combines,
            },
        })
    }
}

/// A row, or one that is about to be. `$1` to `$12` in this order.
macro_rules! bind_terms {
    ($query:expr, $terms:expr) => {{
        let minor = |amount: Option<Amount>| amount.map(Amount::minor);
        let (percent, amount, pieces) = match $terms.kind {
            Kind::Percent(rate) => (Some(rate.millionths()), None, None),
            Kind::Amount(amount) => (None, Some(amount.minor()), None),
            Kind::Pieces { buy, free } => (None, None, Some((i64::from(buy), i64::from(free)))),
        };
        $query
            .bind(&$terms.name)
            .bind($terms.starts_at)
            .bind($terms.ends_at)
            .bind(percent)
            .bind(amount)
            .bind(pieces.map(|(buy, _)| buy))
            .bind(pieces.map(|(_, free)| free))
            .bind(&$terms.products)
            .bind(&$terms.categories)
            .bind(minor($terms.minimum))
            .bind(minor($terms.most))
            .bind($terms.combines)
    }};
}

const TERMS: &str = "$1, timestamptz 'epoch' + interval '1 microsecond' * $2,
     timestamptz 'epoch' + interval '1 microsecond' * $3,
     $4, $5, $6::bigint, $7::bigint, $8, $9, $10, $11, $12";

const TERM_COLUMNS: &str =
    "name, starts_at, ends_at, percent, amount, buy, free, products, categories,
     minimum, most, combines";

pub(crate) async fn add(
    db: &mut PgConnection,
    market: i64,
    currency: Currency,
    needs_code: bool,
    terms: &Terms,
) -> Result<(i64, Version), CommandError> {
    let sql = format!(
        "INSERT INTO promotion.promotion ({TERM_COLUMNS}, market_id, currency, needs_code)
         VALUES ({TERMS}, $13, $14, $15) RETURNING id, version"
    );
    let row = bind_terms!(sqlx::query_as(AssertSqlSafe(sql)), terms);
    Ok(row
        .bind(market)
        .bind(currency)
        .bind(needs_code)
        .fetch_one(db)
        .await?)
}

/// Nobody else can change the promotion until the end of the command.
pub(crate) async fn lock(
    db: &mut PgConnection,
    id: i64,
) -> Result<Option<Promotion>, CommandError> {
    let sql = format!(
        "SELECT {COLUMNS}, products, categories FROM promotion.promotion WHERE id = $1 FOR UPDATE"
    );
    let row = sqlx::query_as::<_, Row>(AssertSqlSafe(sql)).bind(id);
    let row = row.fetch_optional(db).await?;
    row.map(Row::into_promotion).transpose()
}

pub(crate) async fn save(
    db: &mut PgConnection,
    id: i64,
    version: Version,
    terms: &Terms,
) -> Result<(), CommandError> {
    let sql = format!(
        "UPDATE promotion.promotion SET ({TERM_COLUMNS}, version) = ROW ({TERMS}, $14)
         WHERE id = $13"
    );
    let save = bind_terms!(sqlx::query(AssertSqlSafe(sql)), terms);
    save.bind(id).bind(version).execute(db).await?;
    Ok(())
}

pub(crate) async fn find(
    db: impl PgExecutor<'_>,
    id: i64,
) -> Result<Option<Promotion>, CommandError> {
    let sql =
        format!("SELECT {COLUMNS}, products, categories FROM promotion.promotion WHERE id = $1");
    let row = sqlx::query_as::<_, Row>(AssertSqlSafe(sql)).bind(id);
    let row = row.fetch_optional(db).await?;
    row.map(Row::into_promotion).transpose()
}

/// Without the IDs of products and categories.
pub(crate) async fn all(
    db: impl PgExecutor<'_>,
    market: Option<i64>,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<Promotion>, CommandError> {
    let sql = format!(
        "SELECT {COLUMNS}, '{{}}'::bigint[] AS products, '{{}}'::bigint[] AS categories
         FROM promotion.promotion
         WHERE ($1::bigint IS NULL OR market_id = $1) AND id > coalesce($2, 0)
         ORDER BY id LIMIT $3"
    );
    let rows = sqlx::query_as::<_, Row>(AssertSqlSafe(sql)).bind(market);
    let rows = rows.bind(after).bind(limit).fetch_all(db).await?;
    rows.into_iter().map(Row::into_promotion).collect()
}

/// Those that count at a moment, or now, for everybody or with a code. `with_code` has the promotions of the codes in the cart. They have only those of their products and categories that are asked for.
pub(crate) async fn running(
    db: impl PgExecutor<'_>,
    market: i64,
    at: Option<i64>,
    products: &[i64],
    categories: &[i64],
    with_code: &[i64],
) -> Result<Vec<Running>, CommandError> {
    let sql = format!(
        "SELECT {COLUMNS},
             ARRAY(SELECT unnest(products) INTERSECT SELECT unnest($3::bigint[])) AS products,
             ARRAY(SELECT unnest(categories) INTERSECT SELECT unnest($4::bigint[])) AS categories
         FROM promotion.promotion,
             coalesce(timestamptz 'epoch' + interval '1 microsecond' * $2, now()) AS t (at)
         WHERE market_id = $1 AND starts_at <= t.at AND (ends_at IS NULL OR ends_at > t.at)
             AND (NOT needs_code OR id = ANY($5))"
    );
    let rows = sqlx::query_as::<_, Row>(AssertSqlSafe(sql));
    let rows = rows
        .bind(market)
        .bind(at)
        .bind(products)
        .bind(categories)
        .bind(with_code);
    let rows = rows.fetch_all(db).await?;
    let running = rows.into_iter().map(|row| {
        let for_all = row.for_all;
        let Promotion { id, terms, .. } = row.into_promotion()?;
        Ok(Running {
            id,
            name: terms.name,
            kind: terms.kind,
            for_all,
            products: terms.products,
            categories: terms.categories,
            minimum: terms.minimum,
            most: terms.most,
            combines: terms.combines,
        })
    });
    running.collect()
}
