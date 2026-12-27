//! SC-001: random methods and requests against a slow and simple calculation. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::HashMap;

use ecomminux_kernel::money::Amount;
use serde_json::{Value, json};
use shipping::api::{Address, Goods, Offer, shipping_rates};
use sqlx::postgres::PgPool;
use support::{euro, shop};

struct Dice(u64);

impl Dice {
    /// From 0 to `sides` - 1.
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }

    /// Some of these, often none.
    fn some(&mut self, all: &[&str]) -> Vec<String> {
        if self.roll(2) == 0 {
            return Vec::new();
        }
        let some = all.iter().filter(|_| self.roll(3) == 0);
        some.map(|one| (*one).to_owned()).collect()
    }
}

/// A method as the test knows it.
struct Known {
    code: String,
    countries: Vec<String>,
    only: Vec<String>,
    not: Vec<String>,
    free_from: Option<i64>,
    /// 0 grams means any weight.
    rates: Vec<(u64, i64)>,
}

const STARTS: [&str; 6] = ["1", "2", "20", "201", "3", "75"];
const POSTCODES: [&str; 8] = ["", "1000", "2", "20", "20 1", "2-01", "75001", "9"];

fn text(minor: i64) -> Value {
    euro(&format!("{}.{:02}", minor / 100, minor % 100))
}

/// What one method costs, step by step as in the spec.
fn simple(
    method: &Known,
    country: &str,
    postcode: &str,
    grams: Option<u64>,
    value: i64,
) -> Result<i64, &'static str> {
    if !method.countries.is_empty() && !method.countries.iter().any(|own| own == country) {
        return Err("country");
    }
    let postcode = postcode.replace([' ', '-'], "");
    let begins = |starts: &[String]| {
        let mut found = false;
        for start in starts {
            found = found || (postcode.len() >= start.len() && postcode[..start.len()] == **start);
        }
        found
    };
    if method.only.len() + method.not.len() > 0 && postcode.is_empty() {
        return Err("postcode_missing");
    }
    if (!method.only.is_empty() && !begins(&method.only)) || begins(&method.not) {
        return Err("postcode");
    }
    if method.rates[0].0 > 0 && grams.is_none() {
        return Err("weight_missing");
    }
    let mut price = Err("too_heavy");
    // From heavy to light, so that the lightest one that fits stays.
    for (limit, own) in method.rates.iter().rev() {
        if *limit == 0 || grams.unwrap() <= *limit {
            price = Ok(*own);
        }
    }
    if price.is_ok() && method.free_from.is_some_and(|from| value >= from) {
        price = Ok(0);
    }
    price
}

fn short(offer: &Offer) -> Vec<String> {
    let methods = offer.methods.iter();
    let methods = methods.map(|rate| format!("{} {}", rate.code, rate.price.minor()));
    let others = offer.others.iter();
    let others = others.map(|other| format!("{}: {}", other.code, other.reason));
    methods.chain(others).collect()
}

#[sqlx::test]
async fn ten_thousand_requests_are_right(db: PgPool) {
    let shop = shop(&db).await;
    let mut dice = Dice(0x5851_f42d_4c95_7f2d);
    // The weight of each variant. The first two have none, and the next two are not shipped.
    let mut variants = Vec::new();
    let mut weights = HashMap::new();
    for n in 0..12 {
        let delivery = if n == 2 || n == 3 {
            "virtual"
        } else {
            "shipped"
        };
        let id = shop.other(&format!("V{n}"), delivery, "").await;
        if n > 2 {
            let grams = 1 + dice.roll(400);
            shop.weigh(&id, grams).await;
            weights.insert(n, grams);
        }
        variants.push(id.parse::<i64>().unwrap());
    }
    let currency = "EUR".parse().unwrap();
    let (mut offered, mut reasons) = (0, HashMap::new());
    for round in 0..50 {
        sqlx::raw_sql("DELETE FROM shipping.method")
            .execute(&db)
            .await
            .unwrap();
        let mut methods = Vec::new();
        for n in 0..8 {
            let mut limit = 0;
            let mut rates: Vec<_> = (0..1 + dice.roll(4))
                .map(|_| {
                    limit += 1 + dice.roll(900);
                    (limit, i64::try_from(dice.roll(4) * 250).unwrap())
                })
                .collect();
            if dice.roll(2) == 0 {
                rates.last_mut().unwrap().0 = 0;
            }
            let method = Known {
                code: format!("m{n}"),
                countries: dice.some(&["FR", "BE"]),
                only: dice.some(&STARTS),
                not: dice.some(&STARTS),
                free_from: (dice.roll(3) == 0).then(|| 1 + i64::try_from(dice.roll(4000)).unwrap()),
                rates,
            };
            let rates = method.rates.iter();
            let rates = rates.map(|(limit, price)| json!({"up_to": (*limit > 0).then_some(limit), "price": text(*price)}));
            let more = json!({"countries": method.countries, "only_postcodes": method.only, "not_postcodes": method.not,
                "free_from": method.free_from.map(text), "rates": rates.collect::<Vec<_>>()});
            shop.add(&method.code, more).await;
            methods.push(method);
        }
        for _ in 0..200 {
            // Most requests have a weight for everything.
            let first = if dice.roll(6) == 0 { 0 } else { 2 };
            let mut lines = Vec::new();
            for n in first..12 {
                if dice.roll(4) == 0 {
                    lines.push((n, 1 + dice.roll(3), i64::try_from(dice.roll(1500)).unwrap()));
                }
            }
            let goods: Vec<_> = lines
                .iter()
                .map(|(n, quantity, value)| Goods {
                    variant: variants[*n],
                    quantity: u32::try_from(*quantity).unwrap(),
                    value: Amount::from_minor(*value, currency),
                })
                .collect();
            let country = ["FR", "BE"][usize::try_from(dice.roll(2)).unwrap()];
            let postcode = POSTCODES[usize::try_from(dice.roll(8)).unwrap()];
            let address = Address {
                country: country.to_owned(),
                postcode: Some(postcode.to_owned()),
            };
            let offer = shipping_rates(&shop.database, 1, &goods, &address)
                .await
                .unwrap();

            let (mut grams, mut value, mut needed) = (Some(0), 0, false);
            for (n, quantity, own) in &lines {
                if *n != 2 && *n != 3 {
                    needed = true;
                    value += own;
                    grams = match (grams, weights.get(n)) {
                        (Some(sum), Some(one)) => Some(sum + quantity * one),
                        _ => None,
                    };
                }
            }
            let (mut good, mut bad) = (Vec::new(), Vec::new());
            for method in methods.iter().filter(|_| needed) {
                match simple(method, country, postcode, grams, value) {
                    Ok(price) => good.push((price, method.code.clone())),
                    Err(reason) => {
                        *reasons.entry(reason).or_insert(0) += 1;
                        bad.push(format!("{}: {reason}", method.code));
                    }
                }
            }
            good.sort();
            offered += good.len();
            let good = good
                .into_iter()
                .map(|(price, code)| format!("{code} {price}"));
            let expected: Vec<_> = good.chain(bad).collect();
            assert_eq!(
                short(&offer),
                expected,
                "round {round}: {lines:?} {address:?}"
            );
            assert_eq!((offer.needed, offer.grams.map(u64::from)), (needed, grams));
        }
    }
    println!("{offered} offered, {reasons:?}");
    assert!(offered > 10_000 && reasons.len() == 5 && reasons.values().all(|count| *count > 500));
}
