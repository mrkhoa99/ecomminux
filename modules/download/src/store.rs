//! The only place with SQL.

use std::time::{Duration, SystemTime};

use ecomminux_kernel::api::Time;
use ecomminux_kernel::command::{CommandError, Version};
use sales::api::Order;
use sqlx::postgres::{PgConnection, PgPool};

/// How long a started download can be continued.
const OPEN_HOURS: i32 = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::FromRow)]
pub(crate) struct Limits {
    pub(crate) downloads: Option<i32>,
    pub(crate) days: Option<i32>,
}

/// A file that belongs to an order, with its limits.
pub(crate) struct OrderFile {
    pub(crate) file: i64,
    pub(crate) variant: i64,
    /// For all pieces together. `None` means no limit.
    pub(crate) allowed: Option<i64>,
    /// Since the limits have begun.
    pub(crate) used: i64,
    /// Of a download that can be continued now.
    pub(crate) open_until: Option<Time>,
    pub(crate) ends_at: Option<Time>,
    pub(crate) is_over: bool,
}

impl OrderFile {
    pub(crate) fn left(&self) -> Option<u32> {
        let left = self.allowed? - self.used;
        Some(u32::try_from(left.max(0)).unwrap_or(u32::MAX))
    }
}

pub(crate) struct Start {
    pub(crate) file: i64,
    pub(crate) started_at: Time,
}

fn time(micros: i64) -> Time {
    Time(SystemTime::UNIX_EPOCH + Duration::from_micros(micros.unsigned_abs()))
}

fn micros(time: Time) -> Result<i64, CommandError> {
    let since = time.0.duration_since(SystemTime::UNIX_EPOCH).ok();
    let micros = since.and_then(|since| i64::try_from(since.as_micros()).ok());
    micros.ok_or_else(|| CommandError::internal("the time of an order is wrong"))
}

/// Nobody else can change the files of this variant until the end of the command. `None` if it has none yet.
pub(crate) async fn lock_variant(
    db: &mut PgConnection,
    variant: i64,
) -> Result<Option<Version>, CommandError> {
    // Whoever comes second waits here too.
    let sql = "INSERT INTO download.variant VALUES ($1, 0) ON CONFLICT DO NOTHING";
    sqlx::query(sql).bind(variant).execute(&mut *db).await?;
    let sql = "SELECT version FROM download.variant WHERE variant_id = $1 FOR UPDATE";
    let version: i64 = sqlx::query_scalar(sql).bind(variant).fetch_one(db).await?;
    Ok(Some(version).filter(|one| *one > 0).map(Version::new))
}

pub(crate) async fn version(db: &PgPool, variant: i64) -> Result<Option<Version>, CommandError> {
    let sql = "SELECT version FROM download.variant WHERE variant_id = $1";
    let found = sqlx::query_scalar(sql).bind(variant).fetch_optional(db);
    Ok(found.await?.map(Version::new))
}

pub(crate) async fn files(db: &mut PgConnection, variant: i64) -> Result<Vec<i64>, CommandError> {
    let sql = "SELECT file_id FROM download.file WHERE variant_id = $1 ORDER BY place";
    Ok(sqlx::query_scalar(sql).bind(variant).fetch_all(db).await?)
}

/// Those that count for new orders.
pub(crate) async fn limits(
    db: &mut PgConnection,
    variant: i64,
) -> Result<Option<Limits>, CommandError> {
    let sql = "SELECT downloads, days FROM download.limits WHERE variant_id = $1 ORDER BY id DESC LIMIT 1";
    let found = sqlx::query_as(sql).bind(variant).fetch_optional(db);
    Ok(found.await?)
}

pub(crate) async fn has_variant(db: &mut PgConnection, file: i64) -> Result<bool, CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM download.file WHERE file_id = $1)";
    Ok(sqlx::query_scalar(sql).bind(file).fetch_one(db).await?)
}

pub(crate) async fn save_files(
    db: &mut PgConnection,
    variant: i64,
    version: Version,
    files: &[i64],
) -> Result<(), CommandError> {
    let sql = "UPDATE download.variant SET version = $2 WHERE variant_id = $1";
    let save = sqlx::query(sql).bind(variant).bind(version.number());
    save.execute(&mut *db).await?;
    let sql = "DELETE FROM download.file WHERE variant_id = $1";
    sqlx::query(sql).bind(variant).execute(&mut *db).await?;
    let sql = "INSERT INTO download.file (file_id, variant_id, place)
         SELECT file, $1, place FROM unnest($2::bigint[]) WITH ORDINALITY AS new (file, place)";
    let save = sqlx::query(sql).bind(variant).bind(files);
    save.execute(db).await?;
    Ok(())
}

pub(crate) async fn add_limits(
    db: &mut PgConnection,
    variant: i64,
    limits: Limits,
) -> Result<(), CommandError> {
    let sql = "INSERT INTO download.limits (variant_id, downloads, days) VALUES ($1, $2, $3)";
    let save = sqlx::query(sql).bind(variant);
    let save = save.bind(limits.downloads).bind(limits.days);
    save.execute(db).await?;
    Ok(())
}

type Row = (
    i64,
    i64,
    Option<i64>,
    i64,
    Option<i64>,
    Option<i64>,
    Option<bool>,
);

/// The files of a confirmed order, in the order of its lines.
pub(crate) async fn of_order(
    db: &mut PgConnection,
    order: &Order,
) -> Result<Vec<OrderFile>, CommandError> {
    let summary = &order.summary;
    let confirmed = summary.finished_at.unwrap_or(summary.created_at);
    let variants: Vec<_> = order.lines.iter().map(|line| line.variant).collect();
    let quantities = order.lines.iter().map(|line| i64::from(line.quantity));
    let quantities: Vec<_> = quantities.collect();
    // The limits from the time of the order. If there were none, the first ones after it.
    let sql = "SELECT f.file_id, f.variant_id, l.downloads * b.quantity,
             (SELECT count(*) FROM download.start s WHERE s.order_id = $1 AND s.file_id = f.file_id
                 AND (r.renewed_at IS NULL OR s.started_at > r.renewed_at)),
             (SELECT (extract(epoch FROM max(s.open_until)) * 1000000)::bigint FROM download.start s
                 WHERE s.order_id = $1 AND s.file_id = f.file_id AND s.open_until > clock_timestamp()),
             (extract(epoch FROM e.ends_at) * 1000000)::bigint,
             e.ends_at <= clock_timestamp()
         FROM (
             SELECT variant_id, sum(quantity)::bigint AS quantity, min(place) AS place
             FROM unnest($2::bigint[], $3::bigint[]) WITH ORDINALITY AS line (variant_id, quantity, place) GROUP BY variant_id
         ) b
         JOIN download.file f USING (variant_id)
         CROSS JOIN (SELECT 'epoch'::timestamptz + $4 * interval '1 microsecond' AS placed_at,
             'epoch'::timestamptz + $5 * interval '1 microsecond' AS confirmed_at) o
         LEFT JOIN download.renewal r ON r.order_id = $1
         CROSS JOIN LATERAL (
             SELECT downloads, days FROM download.limits WHERE variant_id = b.variant_id
             ORDER BY set_at <= o.placed_at DESC, CASE WHEN set_at <= o.placed_at THEN set_at END DESC, set_at LIMIT 1
         ) l
         CROSS JOIN LATERAL (
             SELECT coalesce(r.renewed_at, o.confirmed_at) + l.days * interval '24 hours' AS ends_at
         ) e
         ORDER BY b.place, f.place";
    let rows = sqlx::query_as(sql).bind(summary.id);
    let rows = rows.bind(variants).bind(quantities);
    let rows = rows
        .bind(micros(summary.created_at)?)
        .bind(micros(confirmed)?);
    let rows: Vec<Row> = rows.fetch_all(db).await?;
    let file = |(file, variant, allowed, used, open, ends, is_over): Row| OrderFile {
        file,
        variant,
        allowed,
        used,
        open_until: open.map(time),
        ends_at: ends.map(time),
        is_over: is_over.unwrap_or(false),
    };
    Ok(rows.into_iter().map(file).collect())
}

/// Gives its ID, and until when it is open.
pub(crate) async fn add_start(
    db: &mut PgConnection,
    order: i64,
    file: i64,
    owner: &str,
) -> Result<(i64, Time), CommandError> {
    let sql = "INSERT INTO download.start (order_id, file_id, owner, open_until)
         VALUES ($1, $2, $3, clock_timestamp() + make_interval(hours => $4))
         RETURNING id, (extract(epoch FROM open_until) * 1000000)::bigint";
    let row = sqlx::query_as(sql).bind(order).bind(file);
    let row = row.bind(owner).bind(OPEN_HOURS).fetch_one(db);
    let (id, until): (i64, i64) = row.await?;
    Ok((id, time(until)))
}

/// The orders with an open download of this file, if it still belongs to a variant.
pub(crate) async fn open_orders(
    db: &PgPool,
    file: i64,
    owner: &str,
) -> Result<Vec<i64>, CommandError> {
    let sql =
        "SELECT DISTINCT s.order_id FROM download.start s JOIN download.file f USING (file_id)
         WHERE s.file_id = $1 AND s.owner = $2 AND s.open_until > clock_timestamp()";
    let found = sqlx::query_scalar(sql).bind(file).bind(owner);
    Ok(found.fetch_all(db).await?)
}

/// Everything that was started for an order, the oldest first.
pub(crate) async fn starts(db: &PgPool, order: i64) -> Result<Vec<Start>, CommandError> {
    let sql = "SELECT file_id, (extract(epoch FROM started_at) * 1000000)::bigint
         FROM download.start WHERE order_id = $1 ORDER BY id";
    let rows: Vec<(i64, i64)> = sqlx::query_as(sql).bind(order).fetch_all(db).await?;
    let start = |(file, started)| Start {
        file,
        started_at: time(started),
    };
    Ok(rows.into_iter().map(start).collect())
}

/// Everything that was started for these orders, the oldest first. Gives the order of each.
pub(crate) async fn starts_of(
    db: &PgPool,
    orders: &[i64],
) -> Result<Vec<(i64, Start)>, CommandError> {
    let sql = "SELECT order_id, file_id, (extract(epoch FROM started_at) * 1000000)::bigint
         FROM download.start WHERE order_id = ANY ($1) ORDER BY id";
    let rows: Vec<(i64, i64, i64)> = sqlx::query_as(sql).bind(orders).fetch_all(db).await?;
    let start = |(order, file, started)| {
        let started_at = time(started);
        (order, Start { file, started_at })
    };
    Ok(rows.into_iter().map(start).collect())
}

pub(crate) async fn renew(db: &mut PgConnection, order: i64) -> Result<(), CommandError> {
    let sql = "INSERT INTO download.renewal VALUES ($1)
         ON CONFLICT (order_id) DO UPDATE SET renewed_at = clock_timestamp()";
    sqlx::query(sql).bind(order).execute(db).await?;
    Ok(())
}
