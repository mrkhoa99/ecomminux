use std::collections::HashMap;

use ecomminux_kernel::command::{CommandError, Version};
use sqlx::postgres::{PgConnection, PgExecutor};

#[derive(Clone, Debug, sqlx::FromRow)]
pub(crate) struct Coupon {
    pub(crate) id: i64,
    pub(crate) version: Version,
    pub(crate) code: String,
    pub(crate) uses: Option<i64>,
    pub(crate) used: i64,
    pub(crate) stopped: bool,
}

/// The market of a promotion, and whether it needs a code. Both never change.
pub(crate) async fn promotion(
    db: impl PgExecutor<'_>,
    id: i64,
) -> Result<Option<(i64, bool)>, CommandError> {
    let sql = "SELECT market_id, needs_code FROM promotion.promotion WHERE id = $1";
    Ok(sqlx::query_as(sql).bind(id).fetch_optional(db).await?)
}

/// The new coupons by their codes. A code that is taken is left out.
pub(crate) async fn add(
    db: &mut PgConnection,
    promotion: i64,
    market: i64,
    codes: &[String],
    uses: Option<i64>,
) -> Result<HashMap<String, (i64, Version)>, CommandError> {
    // Always in the same order, so that two commands never wait for each other.
    let sql = "INSERT INTO promotion.coupon (promotion_id, market_id, code, uses)
         SELECT $1, $2, code, $4 FROM unnest($3::text[]) AS n (code) ORDER BY code COLLATE \"C\"
         ON CONFLICT ON CONSTRAINT coupon_code DO NOTHING
         RETURNING code, id, version";
    let rows = sqlx::query_as(sql).bind(promotion).bind(market);
    let rows: Vec<(String, i64, Version)> = rows.bind(codes).bind(uses).fetch_all(db).await?;
    let rows = rows.into_iter();
    Ok(rows
        .map(|(code, id, version)| (code, (id, version)))
        .collect())
}

/// Nobody else can change or use the coupon until the end of the command.
pub(crate) async fn lock(db: &mut PgConnection, id: i64) -> Result<Option<Coupon>, CommandError> {
    let sql = "SELECT id, version, code, uses, used, stopped FROM promotion.coupon
         WHERE id = $1 FOR UPDATE";
    Ok(sqlx::query_as(sql).bind(id).fetch_optional(db).await?)
}

pub(crate) async fn save(
    db: &mut PgConnection,
    id: i64,
    version: Version,
    uses: Option<i64>,
    stopped: bool,
) -> Result<(), CommandError> {
    let sql = "UPDATE promotion.coupon SET version = $2, uses = $3, stopped = $4 WHERE id = $1";
    let save = sqlx::query(sql).bind(id).bind(version);
    save.bind(uses).bind(stopped).execute(db).await?;
    Ok(())
}

pub(crate) async fn of_promotion(
    db: impl PgExecutor<'_>,
    promotion: i64,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<Coupon>, CommandError> {
    let sql = "SELECT id, version, code, uses, used, stopped FROM promotion.coupon
         WHERE promotion_id = $1 AND id > coalesce($2, 0) ORDER BY id LIMIT $3";
    let rows = sqlx::query_as(sql).bind(promotion).bind(after).bind(limit);
    Ok(rows.fetch_all(db).await?)
}

#[derive(Clone, Debug, sqlx::FromRow)]
pub(crate) struct KnownCode {
    pub(crate) code: String,
    pub(crate) id: i64,
    pub(crate) promotion_id: i64,
    pub(crate) stopped: bool,
    pub(crate) used_up: bool,
}

/// Those of these codes that exist in a market.
pub(crate) async fn known(
    db: impl PgExecutor<'_>,
    market: i64,
    codes: &[String],
) -> Result<Vec<KnownCode>, CommandError> {
    let sql = "SELECT code, id, promotion_id, stopped, uses IS NOT NULL AND used >= uses AS used_up
         FROM promotion.coupon WHERE market_id = $1 AND code = ANY($2)";
    let rows = sqlx::query_as(sql).bind(market).bind(codes);
    Ok(rows.fetch_all(db).await?)
}

/// A locked coupon, as an order sees it.
#[derive(Clone, Copy, Debug, sqlx::FromRow)]
pub(crate) struct ForOrder {
    pub(crate) id: i64,
    pub(crate) stopped: bool,
    pub(crate) used_up: bool,
    /// Its promotion is running now.
    pub(crate) running: bool,
    /// By this order.
    pub(crate) already_used: bool,
}

/// Locks the coupons, and gives those that exist.
pub(crate) async fn lock_for_order(
    db: &mut PgConnection,
    order: i64,
    coupons: &[i64],
) -> Result<Vec<ForOrder>, CommandError> {
    lock_all(&mut *db, coupons).await?;
    // Another statement, so that it sees what the order before this one has saved.
    let sql = "SELECT c.id, c.stopped, c.uses IS NOT NULL AND c.used >= c.uses AS used_up,
             coalesce(p.starts_at <= clock_timestamp(), false)
                 AND (p.ends_at IS NULL OR p.ends_at > clock_timestamp()) AS running,
             EXISTS (SELECT FROM promotion.coupon_use u
                 WHERE u.order_id = $2 AND u.coupon_id = c.id) AS already_used
         FROM promotion.coupon c JOIN promotion.promotion p ON p.id = c.promotion_id
         WHERE c.id = ANY($1)";
    let rows = sqlx::query_as(sql).bind(coupons).bind(order);
    Ok(rows.fetch_all(db).await?)
}

/// Always in the same order, so that two orders never wait for each other.
async fn lock_all(db: &mut PgConnection, coupons: &[i64]) -> Result<(), CommandError> {
    let sql = "SELECT FROM promotion.coupon WHERE id = ANY($1) ORDER BY id FOR UPDATE";
    sqlx::query(sql).bind(coupons).execute(db).await?;
    Ok(())
}

/// Counts one more use of each of these locked coupons, which the order has not used yet.
pub(crate) async fn use_for(
    db: &mut PgConnection,
    order: i64,
    coupons: &[i64],
) -> Result<(), CommandError> {
    let sql = "WITH new AS (
             INSERT INTO promotion.coupon_use (order_id, coupon_id)
             SELECT $1, id FROM unnest($2::bigint[]) AS n (id))
         UPDATE promotion.coupon SET used = used + 1 WHERE id = ANY($2)";
    let save = sqlx::query(sql).bind(order).bind(coupons);
    save.execute(db).await?;
    Ok(())
}

/// Takes the uses of an order away. Gives their coupons.
pub(crate) async fn give_back(db: &mut PgConnection, order: i64) -> Result<Vec<i64>, CommandError> {
    let sql = "SELECT coupon_id FROM promotion.coupon_use WHERE order_id = $1";
    let coupons: Vec<i64> = sqlx::query_scalar(sql)
        .bind(order)
        .fetch_all(&mut *db)
        .await?;
    lock_all(&mut *db, &coupons).await?;
    // Only what is still there. Somebody else can have given them back while this one waited.
    let sql = "WITH gone AS (
             DELETE FROM promotion.coupon_use WHERE order_id = $1 AND coupon_id = ANY($2)
             RETURNING coupon_id)
         UPDATE promotion.coupon SET used = used - 1 WHERE id IN (SELECT coupon_id FROM gone)
         RETURNING id";
    let gone = sqlx::query_scalar(sql).bind(order).bind(coupons);
    Ok(gone.fetch_all(db).await?)
}
