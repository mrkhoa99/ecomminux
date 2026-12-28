use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::money::{Currency, UnitPrice};
use sqlx::postgres::PgExecutor;

use crate::calculate::Candidate;
use crate::periods::Offer;

/// Every price of these variants that counts at a moment, for up to this many pieces. Without a moment, now.
pub(crate) async fn candidates(
    db: impl PgExecutor<'_>,
    (market, group): (i64, Option<i64>),
    variants: &[i64],
    pieces: u32,
    at: Option<i64>,
) -> Result<Vec<Candidate>, CommandError> {
    // `now()` could be before a price that this query already sees, and then the variant had no price.
    // `clock_timestamp()` is read later than that. `greatest` leaves out a missing `at`.
    let sql = "WITH clock AS MATERIALIZED (
             SELECT greatest(clock_timestamp(),
                 timestamptz 'epoch' + interval '1 microsecond' * $4) AS at
         )
         SELECT variant_id, micros, currency, NULL::bigint, 1::bigint, 0::bigint
         FROM pricing.base_price WHERE market_id = $1 AND variant_id = ANY($2)
         UNION ALL
         SELECT p.variant_id, p.micros, p.currency, l.id, p.quantity::bigint,
             (extract(epoch FROM greatest(p.since, l.since, l.starts_at)) * 1000000)::bigint
         FROM clock, pricing.list_price p JOIN pricing.price_list l ON l.id = p.list_id
         WHERE p.variant_id = ANY($2) AND p.quantity <= $3 AND l.market_id = $1
             AND (l.group_id IS NULL OR l.group_id = $5)
             AND l.starts_at IS NOT NULL AND greatest(p.since, l.since, l.starts_at) <= clock.at
             AND (l.ends_at IS NULL OR l.ends_at > clock.at)";
    type Row = (i64, i64, Currency, Option<i64>, i64, i64);
    let rows = sqlx::query_as(sql).bind(market).bind(variants);
    let rows = rows.bind(i64::from(pieces)).bind(at).bind(group);
    let rows: Vec<Row> = rows.fetch_all(db).await?;
    let candidate = |(variant, micros, currency, list, quantity, began): Row| Candidate {
        variant,
        price: UnitPrice::from_micros(micros, currency),
        list,
        quantity,
        began,
    };
    Ok(rows.into_iter().map(candidate).collect())
}

/// A variant and a market, with a price there.
pub(crate) type Own = ((i64, i64), Offer);

/// Every price for one piece that counts now or later for everybody, in all markets.
pub(crate) async fn offers(
    db: impl PgExecutor<'_>,
    variants: &[i64],
) -> Result<Vec<Own>, CommandError> {
    // The clock is read after the snapshot, as in `candidates`.
    let sql = "WITH clock AS MATERIALIZED (SELECT clock_timestamp() AS at)
         SELECT variant_id, market_id, micros, currency, NULL::bigint, NULL::bigint
         FROM pricing.base_price WHERE variant_id = ANY($1)
         UNION ALL
         SELECT p.variant_id, l.market_id, p.micros, p.currency,
             CASE WHEN l.starts_at > clock.at
                 THEN (extract(epoch FROM l.starts_at) * 1000000)::bigint END,
             (extract(epoch FROM l.ends_at) * 1000000)::bigint
         FROM clock, pricing.list_price p JOIN pricing.price_list l ON l.id = p.list_id
         WHERE p.variant_id = ANY($1) AND p.quantity = 1 AND l.starts_at IS NOT NULL
             AND l.group_id IS NULL AND (l.ends_at IS NULL OR l.ends_at > clock.at)";
    type Row = (i64, i64, i64, Currency, Option<i64>, Option<i64>);
    let rows: Vec<Row> = sqlx::query_as(sql).bind(variants).fetch_all(db).await?;
    let offer = |(variant, market, micros, currency, from, until): Row| {
        let price = UnitPrice::from_micros(micros, currency);
        ((variant, market), Offer { price, from, until })
    };
    Ok(rows.into_iter().map(offer).collect())
}

/// The lowest price for one piece that this group could pay, in millionths, in the 30 days before a moment. In the order of the question.
///
/// This can be another query than the one before. The past never changes, so both see the same.
pub(crate) async fn lowest_before(
    db: impl PgExecutor<'_>,
    (market, group): (i64, Option<i64>),
    asked: &[(i64, i64)],
) -> Result<Vec<Option<i64>>, CommandError> {
    let (variants, moments): (Vec<_>, Vec<_>) = asked.iter().copied().unzip();
    // Not `30 days`, which can be an hour more or less when the clocks change. `least` leaves out what is missing.
    let sql = "SELECT least(
             (SELECT min(p.micros) FROM pricing.past_price p
              WHERE p.variant_id = n.variant_id AND p.market_id = $1
                  AND (p.group_id IS NULL OR p.group_id = $4)
                  AND p.counted_from < n.began AND p.counted_until > n.began - interval '720 hours'),
             (SELECT p.micros FROM pricing.base_price p
              WHERE p.variant_id = n.variant_id AND p.market_id = $1 AND p.since < n.began),
             (SELECT min(p.micros)
              FROM pricing.list_price p JOIN pricing.price_list l ON l.id = p.list_id
              WHERE p.variant_id = n.variant_id AND p.quantity = 1 AND l.market_id = $1
                  AND (l.group_id IS NULL OR l.group_id = $4)
                  AND l.starts_at IS NOT NULL
                  AND greatest(p.since, l.since, l.starts_at) < least(n.began, l.ends_at)
                  AND (l.ends_at IS NULL OR l.ends_at > n.began - interval '720 hours')))
         FROM (SELECT a.variant_id, a.place,
                 timestamptz 'epoch' + interval '1 microsecond' * a.moment AS began
             FROM unnest($2::bigint[], $3::bigint[]) WITH ORDINALITY
                 AS a (variant_id, moment, place)) n
         ORDER BY n.place";
    let lowest = sqlx::query_scalar(sql).bind(market).bind(variants);
    Ok(lowest.bind(moments).bind(group).fetch_all(db).await?)
}
