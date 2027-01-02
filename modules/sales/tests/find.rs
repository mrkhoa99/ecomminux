//! Finding orders, and their sums (spec 110). Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, Shop, key, shop, viewer};

/// (number, channel, state, currency, total, email, created, time zone)
type Row<'a> = (
    &'a str,
    i64,
    &'a str,
    &'a str,
    i64,
    &'a str,
    &'a str,
    Option<&'a str>,
);

/// Orders at chosen times, which cannot be placed over HTTP. Each has one line: product 7 twice, for the whole total.
async fn add(db: &PgPool, rows: &[Row<'_>]) {
    for &(number, channel, state, currency, total, email, created, zone) in rows {
        let sql = "INSERT INTO sales.purchase (number, owner, channel_id, market_id, currency, goods, discount, tax, total,
                prices_include_tax, email, name, street, city, country, discounts, taxes, state, created_at, time_zone,
                cancel_reason, finished_at)
            VALUES ($1, 'visitor ' || $1, $2, 1, $4, $5 + 100, 100, 0, $5, true, $6, 'A', 'S', 'C', 'FR', '[]', '[]', $3,
                $7::timestamptz, $8, CASE WHEN $3 = 'cancelled' THEN 'other' END, CASE WHEN $3 <> 'pending' THEN now() END)
            RETURNING id";
        let id: i64 = sqlx::query_scalar(sql)
            .bind(number)
            .bind(channel)
            .bind(state)
            .bind(currency)
            .bind(total)
            .bind(email)
            .bind(created)
            .bind(zone)
            .fetch_one(db)
            .await
            .unwrap();
        let sql = "INSERT INTO sales.line (purchase_id, place, product_id, variant_id, sku, name, options, quantity, total, discount, tax)
            VALUES ($1, 0, 7, 7, 'MUG', 'Mug of ' || $2, '{}', 2, $3 + 100, 100, 0)";
        let line = sqlx::query(sql).bind(id).bind(number).bind(total);
        line.execute(db).await.unwrap();
    }
}

const PARIS: Option<&str> = Some("Europe/Paris");
const ADA: &str = "Ada@Example.com";
const BEN: &str = "ben@example.com";

/// 1 to 6. The first is on 1 December in Paris, and in November in UTC.
async fn six(db: &PgPool) {
    add(
        db,
        &[
            (
                "222222221",
                1,
                "confirmed",
                "EUR",
                1000,
                ADA,
                "2026-11-30T23:30:00Z",
                PARIS,
            ),
            (
                "222222222",
                1,
                "confirmed",
                "EUR",
                2050,
                BEN,
                "2026-12-01T12:00:00Z",
                PARIS,
            ),
            (
                "222222223",
                1,
                "cancelled",
                "EUR",
                5000,
                ADA,
                "2026-12-01T13:00:00Z",
                PARIS,
            ),
            (
                "222222224",
                1,
                "pending",
                "EUR",
                700,
                BEN,
                "2026-12-02T12:00:00Z",
                PARIS,
            ),
            (
                "222222225",
                1,
                "confirmed",
                "CHF",
                900,
                BEN,
                "2026-12-02T12:00:00Z",
                PARIS,
            ),
            // The next day in Paris.
            (
                "222222226",
                1,
                "confirmed",
                "EUR",
                4000,
                ADA,
                "2026-12-02T23:00:00Z",
                PARIS,
            ),
        ],
    )
    .await;
}

async fn get(shop: &Shop, key: &str, address: &str) -> (u16, Value) {
    let who = Some(("Authorization", key));
    shop.request(
        who,
        "GET",
        &format!("admin/sales/{address}"),
        None,
        &Value::Null,
    )
    .await
}

fn ids(list: &Value) -> Vec<&str> {
    let items = list["items"].as_array().unwrap().iter();
    items.map(|one| one["id"].as_str().unwrap()).collect()
}

#[sqlx::test]
async fn filters_work_together(db: PgPool) {
    let shop = shop(&db).await;
    six(&db).await;
    let key = viewer(&shop).await;
    for (filter, expected) in [
        ("", &["6", "5", "4", "3", "2", "1"][..]),
        ("state=pending", &["4"]),
        ("state=confirmed", &["6", "5", "2", "1"]),
        ("from=2026-12-01&until=2026-12-01", &["3", "2", "1"]),
        ("until=2026-11-30", &[]),
        ("from=2026-12-03", &["6"]),
        ("from=2026-12-02&until=2026-12-02", &["5", "4"]),
        ("find=ada@example.COM", &["6", "3", "1"]),
        ("find=222-222-226", &["6"]),
        ("find=%20222222226%20", &["6"]),
        ("find=222-222-229", &[]),
        ("find=ada", &[]),
        (
            "find=ada@example.com&state=confirmed&until=2026-12-02",
            &["1"],
        ),
        ("guest=0", &[]),
        ("guest=1&state=cancelled", &["3"]),
    ] {
        let (status, list) = get(&shop, &key, &format!("orders?{filter}")).await;
        assert_eq!(status, 200, "{filter}: {list}");
        assert_eq!(ids(&list), expected, "{filter}");
    }
    // The next page keeps the filters.
    let filter = "orders?state=confirmed&from=2026-12-01&limit=3";
    let (_, page) = get(&shop, &key, filter).await;
    assert_eq!(ids(&page), ["6", "5", "2"]);
    let next = format!("{filter}&after={}", page["next"].as_str().unwrap());
    let (_, page) = get(&shop, &key, &next).await;
    assert_eq!((ids(&page), &page["next"]), (vec!["1"], &Value::Null));
}

#[sqlx::test]
async fn wrong_days_are_refused(db: PgPool) {
    let shop = shop(&db).await;
    let key = viewer(&shop).await;
    for (address, field) in [
        ("orders?from=yesterday", "from"),
        ("orders?until=2026-02-30", "until"),
        ("orders?from=2026-12-02&until=2026-12-01", "until"),
        ("orders?state=lost", "state"),
        ("sums?from=2026-12-02&until=2026-12-01", "until"),
        ("sums?from=2025-01-01&until=2026-01-02", "until"),
        ("sums?from=2026-12-01", "until"),
        ("sums?from=2026-12-1&until=2026-12-02", "from"),
        ("sums?from=2026-12-01&until=2026-12-01&limit=0", "limit"),
        ("sums?from=2026-12-01&until=2026-12-01&limit=1001", "limit"),
    ] {
        let (status, answer) = get(&shop, &key, address).await;
        assert!([400, 422].contains(&status), "{address}: {status} {answer}");
        assert!(answer.to_string().contains(field), "{address}: {answer}");
    }
    // A whole year with 366 days is allowed.
    let (status, answer) = get(&shop, &key, "sums?from=2028-01-01&until=2028-12-31").await;
    assert_eq!((status, &answer["lines"]), (200, &json!([])));
}

/// Each line as (currency, groups, name, orders, quantity, amount).
fn lines(sums: &Value) -> Vec<Value> {
    let lines = sums["lines"].as_array().unwrap().iter();
    let short = |one: &Value| {
        assert_eq!(one["currency"], one["total"]["currency"]);
        json!([
            one["currency"],
            one["by"],
            one["name"],
            one["orders"],
            one["quantity"],
            one["total"]["amount"]
        ])
    };
    lines.map(short).collect()
}

#[sqlx::test]
async fn sums_in_many_ways(db: PgPool) {
    let shop = shop(&db).await;
    six(&db).await;
    let key = viewer(&shop).await;
    let none = Value::Null;
    for (question, expected) in [
        // Only confirmed orders, and each currency by itself.
        (
            "",
            json!([
                ["CHF", {}, none, 1, none, "9.00"],
                ["EUR", {}, none, 2, none, "30.50"]
            ]),
        ),
        (
            "&state=pending",
            json!([["EUR", {}, none, 1, none, "7.00"]]),
        ),
        (
            "&by=state",
            json!([
                ["CHF", {"state": "confirmed"}, none, 1, none, "9.00"],
                ["EUR", {"state": "cancelled"}, none, 1, none, "50.00"],
                ["EUR", {"state": "confirmed"}, none, 2, none, "30.50"],
                ["EUR", {"state": "pending"}, none, 1, none, "7.00"],
            ]),
        ),
        (
            "&by=state&state=pending",
            json!([["EUR", {"state": "pending"}, none, 1, none, "7.00"]]),
        ),
        (
            "&by=day",
            json!([
                ["CHF", {"day": "2026-12-02"}, none, 1, none, "9.00"],
                ["EUR", {"day": "2026-12-01"}, none, 2, none, "30.50"],
            ]),
        ),
        // 1 December is a Tuesday. The name is that of the newest order.
        (
            "&by=week,product",
            json!([
                ["CHF", {"week": "2026-11-30", "product": "7"}, "Mug of 222222225", 1, 2, "9.00"],
                ["EUR", {"week": "2026-11-30", "product": "7"}, "Mug of 222222222", 2, 4, "30.50"],
            ]),
        ),
        (
            "&by=month,country&state=cancelled",
            json!([["EUR", {"month": "2026-12", "country": "FR"}, none, 1, none, "50.00"]]),
        ),
        (
            "&by=channel,guest",
            json!([
                ["CHF", {"channel": "eu_web", "guest": "1"}, none, 1, none, "9.00"],
                ["EUR", {"channel": "eu_web", "guest": "1"}, none, 2, none, "30.50"],
            ]),
        ),
    ] {
        let question = format!("sums?from=2026-12-01&until=2026-12-02{question}");
        let (status, sums) = get(&shop, &key, &question).await;
        assert_eq!(status, 200, "{question}: {sums}");
        assert_eq!(json!(lines(&sums)), expected, "{question}");
        assert_eq!(sums["more"], json!(false));
        assert!(!sums.to_string().contains("example.com"), "{sums}");
    }
    let (_, sums) = get(
        &shop,
        &key,
        "sums?from=2026-12-01&until=2026-12-02&by=day&limit=1",
    )
    .await;
    assert_eq!((lines(&sums).len(), &sums["more"]), (1, &json!(true)));
    for wrong in ["day,week,product", "day,day", "name", "email", ","] {
        let question = format!("sums?from=2026-12-01&until=2026-12-02&by={wrong}");
        let (status, answer) = get(&shop, &key, &question).await;
        assert_eq!(status, 422, "{wrong}: {answer}");
        assert!(answer.to_string().contains("\"by\""), "{answer}");
    }
}

/// The best comes first where the groups have no order of their own.
#[sqlx::test]
async fn sums_are_live_and_have_an_order(db: PgPool) {
    let shop = shop(&db).await;
    let day = "2026-12-01T12:00:00Z";
    add(
        &db,
        &[("222222221", 1, "confirmed", "EUR", 1000, ADA, day, PARIS)],
    )
    .await;
    add(
        &db,
        &[("222222222", 1, "confirmed", "EUR", 3000, ADA, day, PARIS)],
    )
    .await;
    let other = "UPDATE sales.purchase SET country = 'DE' WHERE id = 2; UPDATE sales.line SET product_id = 8 WHERE purchase_id = 2";
    sqlx::raw_sql(other).execute(&db).await.unwrap();
    let key = viewer(&shop).await;
    let ask = async |by: &str| {
        let question = format!("sums?from=2026-12-01&until=2026-12-01&by={by}");
        lines(&get(&shop, &key, &question).await.1)
    };
    let countries = ask("country").await;
    assert_eq!(
        (&countries[0][1]["country"], &countries[0][5]),
        (&json!("DE"), &json!("30.00"))
    );
    assert_eq!(ask("product").await[0][1]["product"], "8");
    let cancel =
        "UPDATE sales.purchase SET state = 'cancelled', cancel_reason = 'other' WHERE id = 2";
    sqlx::raw_sql(cancel).execute(&db).await.unwrap();
    let countries = ask("country").await;
    assert_eq!(
        (countries.len(), &countries[0][1]["country"]),
        (1, &json!("FR"))
    );
}

/// Days come in their order, also if a later one has sold more, and if the day is the second group.
#[sqlx::test]
async fn sums_of_days_are_in_their_order(db: PgPool) {
    let shop = shop(&db).await;
    six(&db).await;
    let key = viewer(&shop).await;
    for by in ["day", "country,day"] {
        let question = format!("sums?from=2026-12-01&until=2026-12-03&by={by}");
        let (_, sums) = get(&shop, &key, &question).await;
        let lines = lines(&sums);
        let euros = lines.iter().filter(|line| line[0] == "EUR");
        let days: Vec<_> = euros.map(|line| (&line[1]["day"], &line[5])).collect();
        let first = (&json!("2026-12-01"), &json!("30.50"));
        let second = (&json!("2026-12-03"), &json!("40.00"));
        assert_eq!(days, [first, second], "{by}");
    }
}

/// The same product twice, such as in two sizes, is still one order.
#[sqlx::test]
async fn an_order_with_two_lines_counts_once(db: PgPool) {
    let shop = shop(&db).await;
    six(&db).await;
    let line = "INSERT INTO sales.line (purchase_id, place, product_id, variant_id, sku, name, options, quantity, total, discount, tax)
        VALUES (2, 1, 7, 8, 'MUG-L', 'Mug of 222222222', '{}', 3, 500, 0, 0)";
    sqlx::raw_sql(line).execute(&db).await.unwrap();
    let key = viewer(&shop).await;
    let question = "sums?from=2026-12-01&until=2026-12-01&by=product";
    let (_, sums) = get(&shop, &key, question).await;
    let expected = json!([["EUR", {"product": "7"}, "Mug of 222222222", 2, 7, "35.50"]]);
    assert_eq!(json!(lines(&sums)), expected);
}

/// Late in the evening in America, it is already the next day in UTC.
#[sqlx::test]
async fn the_last_day_ends_in_the_time_zone_of_the_order(db: PgPool) {
    let shop = shop(&db).await;
    let zone = Some("America/New_York");
    let late = "2026-12-02T04:30:00Z";
    let next = "2026-12-02T05:30:00Z";
    add(
        &db,
        &[
            ("222222221", 1, "confirmed", "EUR", 1000, ADA, late, zone),
            ("222222222", 1, "confirmed", "EUR", 2000, ADA, next, zone),
        ],
    )
    .await;
    let key = viewer(&shop).await;
    let days = "from=2026-12-01&until=2026-12-01";
    let (_, list) = get(&shop, &key, &format!("orders?{days}")).await;
    assert_eq!(ids(&list), ["1"]);
    let (_, sums) = get(&shop, &key, &format!("sums?{days}")).await;
    assert_eq!(lines(&sums)[0][5], "10.00");
}

/// The time zone of the channel counts, as when the order is shown.
#[sqlx::test]
async fn an_old_order_has_the_day_that_it_shows(db: PgPool) {
    let shop = shop(&db).await;
    let zone = "UPDATE catalog.market SET time_zone = 'Asia/Tokyo'";
    sqlx::raw_sql(zone).execute(&db).await.unwrap();
    let old = (
        "222222221",
        1,
        "confirmed",
        "EUR",
        1000,
        ADA,
        "2026-12-01T20:00:00Z",
        None,
    );
    add(&db, &[old]).await;
    let key = viewer(&shop).await;
    let (_, list) = get(&shop, &key, "orders?from=2026-12-02&until=2026-12-02").await;
    assert_eq!(ids(&list), ["1"]);
    let shown = list["items"][0]["created_at_local"].as_str().unwrap();
    assert!(shown.starts_with("2026-12-02"), "{shown}");
    let (_, sums) = get(&shop, &key, "sums?from=2026-12-02&until=2026-12-02&by=day").await;
    assert_eq!(lines(&sums)[0][1]["day"], "2026-12-02");
}

#[sqlx::test]
async fn sums_need_the_permission(db: PgPool) {
    let shop = shop(&db).await;
    let address = "admin/sales/sums?from=2026-12-01&until=2026-12-01";
    assert_eq!(shop.send(ANNA, "GET", address, Value::Null).await.0, 401);
    let other = key(&shop, &["sales.cancel"]).await;
    let (status, _) = get(&shop, &other, "sums?from=2026-12-01&until=2026-12-01").await;
    assert_eq!(status, 403);
}

/// SC-001. Run it with `cargo test -p sales --test find -- --ignored --nocapture`.
#[sqlx::test]
#[ignore = "a measurement"]
async fn a_million_orders(db: PgPool) {
    let shop = shop(&db).await;
    sqlx::raw_sql(
        "INSERT INTO sales.purchase (number, owner, channel_id, market_id, currency, goods, discount, tax, total,
             prices_include_tax, email, name, street, city, country, discounts, taxes, state, finished_at, created_at, time_zone)
         SELECT 'old ' || n, 'visitor ' || n, 1, 1, 'EUR', n, 0, 0, n, true, 'a' || n || '@example.com', 'A', 'B', 'C', 'FR', '[]', '[]',
             CASE WHEN n % 50 = 0 THEN 'pending' ELSE 'confirmed' END, CASE WHEN n % 50 <> 0 THEN now() END,
             '2025-12-20'::timestamptz + n * interval '32 seconds', 'Europe/Paris'
         FROM generate_series(1, 1000000) n;
         INSERT INTO sales.line (purchase_id, place, product_id, variant_id, sku, name, options, quantity, total, discount, tax)
         SELECT n, 0, n % 1000, 1, 'SKU', 'Product ' || n % 1000, '{}', 1, n, 0, 0 FROM generate_series(1, 1000000) n;",
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::raw_sql("VACUUM ANALYZE").execute(&db).await.unwrap();
    let key = viewer(&shop).await;
    for address in [
        "orders",
        "orders?state=cancelled",
        "orders?from=2026-03-01&until=2026-03-31",
        "orders?from=2026-03-01&until=2026-03-31&state=pending",
        "orders?find=a77@example.com",
        "sums?from=2026-11-01&until=2026-11-30",
        "sums?from=2026-11-01&until=2026-11-30&by=day",
        "sums?from=2026-11-01&until=2026-11-30&by=week,product",
    ] {
        let begin = std::time::Instant::now();
        let (status, answer) = get(&shop, &key, address).await;
        let time = begin.elapsed();
        println!("{time:>12.1?} {address}");
        assert_eq!(status, 200, "{answer}");
        assert!(
            time < std::time::Duration::from_millis(500),
            "SC-001: {address}"
        );
    }
}
