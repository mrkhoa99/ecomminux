//! `money` seen from outside. The PostgreSQL test needs `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use std::cmp::Ordering;

use ecomminux_kernel::money::{Amount, Currency, MoneyError, Rate, Rounding, UnitPrice};
use serde_json::json;
use sqlx::postgres::PgPool;

fn currency(code: &str) -> Currency {
    code.parse().unwrap()
}

/// Reads `12.50 USD`.
fn amount(text: &str) -> Amount {
    let (number, code) = text.split_once(' ').unwrap();
    Amount::parse(number, currency(code)).unwrap()
}

/// The rows of one table in the agreed examples.
fn examples(title: &str) -> Vec<Vec<&'static str>> {
    let file = include_str!("../../../specs/002-money/contracts/examples.md");
    let section = file.split("\n## ").find(|s| s.starts_with(title)).unwrap();
    let rows = section.lines().filter(|line| line.starts_with('|')).skip(2);
    let cells = |row: &'static str| row.trim_matches('|').split('|').map(str::trim).collect();
    rows.map(cells).collect()
}

#[test]
fn results_are_exact() {
    let sum = amount("0.10 USD").add(amount("0.20 USD"));
    assert_eq!(sum, Ok(amount("0.30 USD")));
    let rest = amount("0.30 USD").subtract(amount("1.00 USD"));
    assert_eq!(rest, Ok(amount("-0.70 USD")));
    assert_eq!(amount("19.99 USD").multiply(3), Ok(amount("59.97 USD")));
    assert_eq!(amount("5 JPY").negate(), Ok(amount("-5 JPY")));
    let order = amount("2 JPY").compare(amount("10 JPY"));
    assert_eq!(order, Ok(Ordering::Less));

    let usd = currency("USD");
    let lines = [amount("1.10 USD"), amount("2.20 USD"), amount("-0.30 USD")];
    assert_eq!(Amount::sum(usd, lines), Ok(amount("3.00 USD")));
    assert_eq!(Amount::sum(usd, []), Ok(Amount::zero(usd)));
}

#[test]
fn an_amount_has_only_the_decimals_of_its_currency() {
    for (good, bad, code, allowed) in [
        ("1000", "1000.5", "JPY", 0),
        ("10.25", "10.255", "USD", 2),
        ("1.234", "1.2345", "KWD", 3),
    ] {
        let read = Amount::parse(good, currency(code)).unwrap();
        assert_eq!(read.to_string(), format!("{good} {code}"));
        let error = Amount::parse(bad, currency(code)).unwrap_err();
        assert_eq!(error, MoneyError::TooManyDecimals { allowed });
    }
}

#[test]
fn two_currencies_are_refused_everywhere() {
    let (usd, eur) = (amount("1.00 USD"), amount("1.00 EUR"));
    let error = MoneyError::CurrencyMismatch {
        left: currency("USD"),
        right: currency("EUR"),
    };
    assert_eq!(
        error.to_string(),
        "cannot use USD and EUR in one calculation"
    );
    assert_eq!(usd.add(eur), Err(error.clone()));
    assert_eq!(usd.subtract(eur), Err(error.clone()));
    assert_eq!(usd.compare(eur), Err(error.clone()));
    assert_eq!(Amount::sum(currency("USD"), [usd, eur]), Err(error));
    assert_ne!(usd, eur);
}

#[test]
fn a_result_that_is_too_large_is_refused() {
    let usd = currency("USD");
    let of = |minor| Amount::from_minor(minor, usd);
    let too_large = Err(MoneyError::TooLarge);
    assert_eq!(of(i64::MAX).add(of(1)), too_large);
    assert_eq!(of(i64::MIN).subtract(of(1)), too_large);
    assert_eq!(of(i64::MAX).multiply(2), too_large);
    assert_eq!(of(i64::MIN).negate(), too_large);
    assert_eq!(Amount::sum(usd, [of(i64::MAX), of(1)]), too_large);
    let double = Rate::percent("200").unwrap();
    let rule = Rounding::default();
    assert_eq!(of(i64::MAX).percentage(double, rule), too_large);
    let price = UnitPrice::from_micros(i64::MAX, usd);
    assert_eq!(price.total(i64::MAX, rule), too_large);

    // Only the final sum must fit.
    let back_in_range = [of(i64::MAX), of(1), of(-1)];
    assert_eq!(Amount::sum(usd, back_in_range), Ok(of(i64::MAX)));
}

#[test]
fn unit_price_examples() {
    let rows = examples("Unit price");
    assert_eq!(rows.len(), 8);
    for row in rows {
        let (number, code) = row[0].split_once(' ').unwrap();
        let price = UnitPrice::parse(number, currency(code)).unwrap();
        let total = price.total(row[1].parse().unwrap(), Rounding::default());
        assert_eq!(total.unwrap().to_string(), row[2], "{row:?}");
    }
}

#[test]
fn percentage_examples() {
    let rows = examples("Percentages");
    assert_eq!(rows.len(), 6);
    let rules = [
        Rounding::HalfAwayFromZero,
        Rounding::HalfEven,
        Rounding::TowardZero,
    ];
    for row in rows {
        let rate = Rate::percent(row[1]).unwrap();
        assert_eq!(rate.to_string(), format!("{}%", row[1]));
        for (rule, expected) in rules.into_iter().zip(&row[2..]) {
            let result = amount(row[0]).percentage(rate, rule).unwrap();
            assert_eq!(result.to_string(), *expected, "{row:?} {rule:?}");
        }
    }
}

#[test]
fn split_examples() {
    let rows = examples("Splits");
    assert_eq!(rows.len(), 7);
    for row in rows {
        let whole = amount(row[0]);
        let weights: Vec<u64> = row[1].split(", ").map(|w| w.parse().unwrap()).collect();
        let part = |text| Amount::parse(text, whole.currency()).unwrap();
        let expected: Vec<Amount> = row[2].split(", ").map(part).collect();
        assert_eq!(whole.split_by(&weights).unwrap(), expected, "{row:?}");
        if weights.iter().all(|&weight| weight == 1) {
            assert_eq!(whole.split_evenly(weights.len()).unwrap(), expected);
        }
    }
}

#[test]
fn a_split_needs_a_part_with_weight() {
    let whole = amount("5.00 USD");
    for weights in [&[][..], &[0, 0]] {
        assert_eq!(whole.split_by(weights), Err(MoneyError::InvalidSplit));
    }
    assert_eq!(whole.split_evenly(0), Err(MoneyError::InvalidSplit));
}

/// SplitMix64: random enough for tests, and the same at every run.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Small and very large numbers are equally likely.
    fn any_size(&mut self) -> u64 {
        let bits = self.next() % 64;
        self.next() >> bits
    }
}

#[test]
fn a_million_random_splits_add_up() {
    let usd = currency("USD");
    let mut random = Random(1);
    let check = |minor: i64, weights: &[u64]| {
        let parts = Amount::from_minor(minor, usd).split_by(weights).unwrap();
        assert_eq!(parts.len(), weights.len());
        let sum: i128 = parts.iter().map(|part| i128::from(part.minor())).sum();
        assert_eq!(sum, i128::from(minor), "{minor} {weights:?}");
        let total: u128 = weights.iter().map(|&w| u128::from(w)).sum();
        for (part, &weight) in parts.iter().zip(weights) {
            // Never more than one unit from the exact share, and never with the wrong sign.
            let exact = u128::from(minor.unsigned_abs()) * u128::from(weight) / total;
            let extra = u128::from(part.minor().unsigned_abs()) - exact;
            assert!(extra <= 1 && (weight > 0 || part.minor() == 0));
            assert!(part.minor() == 0 || (part.minor() < 0) == (minor < 0));
        }
    };
    let mut splits = 0;
    while splits < 1_000_000 {
        let minor = random.any_size() as i64
            * if random.next().is_multiple_of(2) {
                1
            } else {
                -1
            };
        let count = 1 + random.next() % 12;
        let mut weight = || random.any_size() * u64::from(!random.next().is_multiple_of(8));
        let weights: Vec<u64> = (0..count).map(|_| weight()).collect();
        if weights.iter().any(|&weight| weight > 0) {
            check(minor, &weights);
            splits += 1;
        }
    }
    for minor in [i64::MIN, i64::MAX] {
        check(minor, &[u64::MAX, u64::MAX, 1]);
        check(minor, &[1]);
    }
}

const VALUES: [i64; 7] = [i64::MIN, -1250, -1, 0, 1, 1250, i64::MAX];

#[test]
fn json_keeps_every_value() {
    for currency in Currency::all() {
        for value in VALUES {
            let amount = Amount::from_minor(value, currency);
            let text = serde_json::to_string(&amount).unwrap();
            assert_eq!(serde_json::from_str::<Amount>(&text).unwrap(), amount);
            let price = UnitPrice::from_micros(value, currency);
            let text = serde_json::to_string(&price).unwrap();
            assert_eq!(serde_json::from_str::<UnitPrice>(&text).unwrap(), price);
        }
    }
}

#[test]
fn json_has_the_agreed_form() {
    let twelve = json!({ "amount": "12.50", "currency": "USD" });
    assert_eq!(serde_json::to_value(amount("12.50 USD")).unwrap(), twelve);
    let yen = json!({ "amount": "1000", "currency": "JPY" });
    assert_eq!(serde_json::to_value(amount("1000 JPY")).unwrap(), yen);
    let price = UnitPrice::parse("0.0125", currency("USD")).unwrap();
    let expected = json!({ "amount": "0.0125", "currency": "USD" });
    assert_eq!(serde_json::to_value(price).unwrap(), expected);

    let read = serde_json::from_value::<Amount>;
    let short = json!({ "amount": "12.5", "currency": "USD" });
    assert_eq!(read(short).unwrap(), amount("12.50 USD"));
    for bad in [
        json!({ "amount": 12.5, "currency": "USD" }),
        json!({ "amount": 1250, "currency": "USD" }),
        json!({ "amount": "12.505", "currency": "USD" }),
        json!({ "amount": "1e3", "currency": "USD" }),
        json!({ "amount": "12.50", "currency": "usd" }),
        json!({ "amount": "12.50" }),
    ] {
        assert!(read(bad.clone()).is_err(), "{bad}");
    }
}

#[sqlx::test]
async fn postgresql_keeps_every_value(db: PgPool) {
    sqlx::raw_sql("CREATE TABLE saved (total_minor bigint, price_micros bigint, currency text)")
        .execute(&db)
        .await
        .unwrap();
    let mut saved = Vec::new();
    for currency in Currency::all() {
        for value in VALUES {
            let amount = Amount::from_minor(value, currency);
            let price = UnitPrice::from_micros(value, currency);
            sqlx::query("INSERT INTO saved VALUES ($1, $2, $3)")
                .bind(amount.minor())
                .bind(price.micros())
                .bind(currency)
                .execute(&db)
                .await
                .unwrap();
            saved.push((amount, price));
        }
    }
    let rows: Vec<(i64, i64, Currency)> =
        sqlx::query_as("SELECT * FROM saved ORDER BY currency COLLATE \"C\", total_minor")
            .fetch_all(&db)
            .await
            .unwrap();
    let read = rows.into_iter().map(|(minor, micros, currency)| {
        (
            Amount::from_minor(minor, currency),
            UnitPrice::from_micros(micros, currency),
        )
    });
    assert_eq!(read.collect::<Vec<_>>(), saved);

    let unknown = sqlx::query_scalar::<_, Currency>("SELECT 'ABC'");
    assert!(unknown.fetch_one(&db).await.is_err());
}

#[test]
fn a_percentage_inside_of_an_amount() {
    let eur: Currency = "EUR".parse().unwrap();
    let inside = |minor, percent: &str| {
        let rate = Rate::percent(percent).unwrap();
        let inside = Amount::from_minor(minor, eur).percentage_inside(rate, Rounding::default());
        inside.map(Amount::minor)
    };
    for (minor, percent, expected) in [
        (1200, "20", 200),
        (10, "20", 2),
        // Exactly half a cent.
        (3, "20", 1),
        (-3, "20", -1),
        (2, "20", 0),
        (1200, "0", 0),
        (1200, "100", 600),
        (10_888, "8.875", 888),
        (i64::MAX, "100", i64::MAX / 2 + 1),
    ] {
        assert_eq!(inside(minor, percent), Ok(expected), "{minor} {percent}");
    }
    // Below zero, there is no such part.
    for percent in ["-1", "-100", "-200"] {
        assert_eq!(inside(1200, percent), Err(MoneyError::NegativeRate));
    }
}
