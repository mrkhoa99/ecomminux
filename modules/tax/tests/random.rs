//! SC-001: random rates and orders against a slow and simple calculation. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::BTreeSet;
use std::time::{Duration, SystemTime};

use ecomminux_kernel::api::Time;
use ecomminux_kernel::money::Amount;
use serde_json::json;
use sqlx::postgres::PgPool;
use support::shop;
use tax::api::{Address, Order, Sums, TaxLine, taxes};

struct Dice(u64);

impl Dice {
    /// From 0 to `sides` - 1.
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }

    fn one<T: Copy>(&mut self, all: &[T]) -> T {
        all[usize::try_from(self.roll(all.len() as u64)).unwrap()]
    }

    /// Often so small that rounding matters, sometimes nothing, and sometimes a lot.
    fn value(&mut self) -> i128 {
        let sides = self.one(&[1, 5, 40, 2_000, 1_000_000_000_000]);
        i128::from(self.roll(sides))
    }
}

const CLASSES: [&str; 4] = ["standard", "books", "food", "parcels"];
const PERCENTS: [(&str, i128); 8] = [
    ("0", 0),
    ("0.0001", 1),
    ("2.5", 25_000),
    ("5.5", 55_000),
    ("8.875", 88_750),
    ("19", 190_000),
    ("20", 200_000),
    ("100", 1_000_000),
];
const DAY: u64 = 86_400;

/// A rate as the test knows it: class, day of the start, millionths. Day 0 means always.
type Known = (&'static str, u64, i128);

fn rate(rates: &[Known], class: &str, day: u64) -> i128 {
    let mut found = None;
    for wanted in 0..=day {
        for (own, start, percent) in rates {
            if *own == class && *start == wanted {
                found = Some(*percent);
            }
        }
    }
    found.unwrap_or_else(|| rate(rates, "standard", day))
}

/// Gives the units one after the other, each to the part that is furthest below its exact share. The first one wins.
fn split(sum: i128, weights: &[i128]) -> Vec<i128> {
    let all: i128 = weights.iter().sum();
    let mut parts: Vec<_> = weights
        .iter()
        .map(|weight| if all == 0 { 0 } else { sum * weight / all })
        .collect();
    while parts.iter().sum::<i128>() < sum {
        let missing = |n: usize| sum * weights[n] - parts[n] * all;
        let mut most = 0;
        for n in 1..weights.len() {
            if missing(n) > missing(most) {
                most = n;
            }
        }
        parts[most] += 1;
    }
    parts
}

fn numbers(sums: Sums) -> [i128; 3] {
    [sums.net, sums.tax, sums.gross].map(|amount| i128::from(amount.minor()))
}

#[sqlx::test]
async fn ten_thousand_orders_are_right(db: PgPool) {
    let shop = shop(&db).await;
    let mut dice = Dice(0x5851_f42d_4c95_7f2d);
    let currency = "EUR".parse().unwrap();
    let mut variants: Vec<(i64, &str)> = Vec::new();
    let all: Vec<_> = CLASSES.iter().map(|class| (*class, "1")).collect();
    shop.country("BE", &all).await;
    for n in 0..12 {
        let sold = shop.sold(&format!("V{n}"), "").await;
        let class = CLASSES[n % 3];
        shop.class(class, &[&sold.product]).await;
        variants.push((sold.variant.parse().unwrap(), class));
    }
    let (mut split_shipping, mut several_rates, mut with_rest) = (0, 0, 0);
    for round in 0..50 {
        sqlx::raw_sql("DELETE FROM tax.country WHERE country = 'FR'; DELETE FROM tax.market")
            .execute(&db)
            .await
            .unwrap();
        let mut rates: Vec<Known> = vec![("standard", 0, dice.one(&PERCENTS).1)];
        for _ in 0..dice.roll(8) {
            let new = (dice.one(&CLASSES), dice.roll(5) * 10, dice.one(&PERCENTS).1);
            if rates.iter().all(|old| (old.0, old.1) != (new.0, new.1)) {
                rates.push(new);
            }
        }
        let sent = rates.iter().map(|(class, day, millionths)| {
            let percent = PERCENTS.iter().find(|one| one.1 == *millionths).unwrap().0;
            let start = Time(SystemTime::UNIX_EPOCH + Duration::from_secs(day * DAY));
            json!({"class": class, "percent": percent, "starts_at": (*day > 0).then_some(start)})
        });
        let sent = json!({"rates": sent.collect::<Vec<_>>()});
        assert_eq!(shop.put("/countries/FR", &sent).await.0, 200);
        let include_tax = dice.roll(2) == 0;
        let shipping_class = dice.one(&[None, None, Some("standard"), Some("parcels")]);
        shop.market(include_tax, shipping_class).await;

        for _ in 0..200 {
            // Exactly at the start of a rate too.
            let day = dice.roll(50);
            let mut lines = Vec::new();
            for _ in 0..dice.roll(9) {
                lines.push((dice.one(&variants), dice.value()));
            }
            let shipping = (dice.roll(3) > 0).then(|| dice.value());
            let money = |minor: i128| Amount::from_minor(i64::try_from(minor).unwrap(), currency);
            let tax_line = |((variant, _), value): &((i64, &str), i128)| TaxLine {
                variant: *variant,
                value: money(*value),
            };
            let order = Order {
                market: 1,
                address: Address {
                    country: "FR".to_owned(),
                    postcode: None,
                },
                lines: lines.iter().map(tax_line).collect(),
                shipping: shipping.map(money),
                at: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(day * DAY)),
            };
            let answer = taxes(&shop.database, &order).await.unwrap();

            // All parts as rate and value, shipping last.
            let mut parts: Vec<_> = lines
                .iter()
                .map(|((_, class), value)| (rate(&rates, class, day), *value))
                .collect();
            if let Some(shipping) = shipping {
                let goods: i128 = parts.iter().map(|part| part.1).sum();
                if let Some(class) = shipping_class {
                    parts.push((rate(&rates, class, day), shipping));
                } else if goods == 0 {
                    parts.push((rate(&rates, "standard", day), shipping));
                } else {
                    let own: BTreeSet<_> = parts
                        .iter()
                        .filter(|part| part.1 > 0)
                        .map(|part| part.0)
                        .collect();
                    let own: Vec<_> = own.into_iter().rev().collect();
                    let value = |rate: &i128| {
                        parts
                            .iter()
                            .filter(|part| part.0 == *rate)
                            .map(|part| part.1)
                            .sum()
                    };
                    let values: Vec<i128> = own.iter().map(value).collect();
                    split_shipping += usize::from(own.len() > 1);
                    parts.extend(own.into_iter().zip(split(shipping, &values)));
                }
            }
            let mut taxes = vec![0; parts.len()];
            let known: BTreeSet<_> = parts.iter().map(|part| part.0).collect();
            several_rates += usize::from(known.len() > 1);
            let mut by_rate = Vec::new();
            for rate in known.into_iter().rev() {
                let places: Vec<_> = (0..parts.len()).filter(|n| parts[*n].0 == rate).collect();
                let values: Vec<_> = places.iter().map(|n| parts[*n].1).collect();
                let value: i128 = values.iter().sum();
                let divisor = if include_tax {
                    1_000_000 + rate
                } else {
                    1_000_000
                };
                with_rest += usize::from(value * rate % divisor > 0);
                // A half goes up.
                let tax = (2 * value * rate + divisor) / (2 * divisor);
                for (place, tax) in places.iter().zip(split(tax, &values)) {
                    taxes[*place] = tax;
                }
                by_rate.push((rate, value, tax));
            }
            let sums = |value: i128, tax: i128| {
                if include_tax {
                    [value - tax, tax, value]
                } else {
                    [value, tax, value + tax]
                }
            };
            let place = format!("round {round}, day {day}: {rates:?} {lines:?} {shipping:?}");
            assert_eq!(answer.lines.len(), lines.len());
            for (n, line) in answer.lines.iter().enumerate() {
                assert_eq!(i128::from(line.rate.millionths()), parts[n].0, "{place}");
                assert_eq!(numbers(line.sums), sums(parts[n].1, taxes[n]), "{place}");
            }
            let from = lines.len();
            let expected = shipping.map(|value| sums(value, taxes[from..].iter().sum()));
            assert_eq!(answer.shipping.map(numbers), expected, "{place}");
            let own: Vec<_> = answer
                .rates
                .iter()
                .map(|one| (i128::from(one.rate.millionths()), numbers(one.sums)))
                .collect();
            let expected: Vec<_> = by_rate
                .iter()
                .map(|(rate, value, tax)| (*rate, sums(*value, *tax)))
                .collect();
            assert_eq!(own, expected, "{place}");
            let value = by_rate.iter().map(|one| one.1).sum();
            let tax = by_rate.iter().map(|one| one.2).sum();
            assert_eq!(numbers(answer.sums), sums(value, tax), "{place}");
        }
    }
    println!("shipping split {split_shipping}, several rates {several_rates}, rounded {with_rest}");
    assert!(split_shipping > 500 && several_rates > 2_000 && with_rest > 2_000);
}
