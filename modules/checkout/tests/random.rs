//! SC-001: random carts against a slow and simple calculation. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::HashMap;

use checkout::api::{Totals, totals};
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::money::Amount;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use support::{euro, shop};
use tax::api::SetProductTaxClass;
use tokio::task::JoinSet;

struct Dice(u64);

impl Dice {
    /// From 0 to `sides` - 1.
    fn roll(&mut self, sides: i64) -> i64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        i64::try_from(self.0 % sides.unsigned_abs()).unwrap()
    }

    fn one<T: Copy>(&mut self, all: &[T]) -> T {
        all[usize::try_from(self.roll(i64::try_from(all.len()).unwrap())).unwrap()]
    }
}

/// In cents, or `None` for no price. The numbers 8 and 9 are gift cards, and every third variant is a book.
const PRICES: [Option<i64>; 12] = [
    Some(1),
    Some(3),
    Some(199),
    Some(1999),
    Some(0),
    Some(7),
    Some(12_345),
    None,
    Some(2500),
    Some(33),
    Some(99),
    Some(501),
];
const PIECES: i64 = 1000;

/// Of all carts of a round.
#[derive(Clone, Copy, Debug)]
struct Setting {
    include_tax: bool,
    /// In percent, for everybody or with the code EARLY.
    discount: i64,
    needs_code: bool,
}

#[derive(Clone, Debug)]
struct Wanted {
    /// The number of a variant and the pieces.
    lines: Vec<(usize, i64)>,
    country: Option<&'static str>,
    method: Option<&'static str>,
    has_code: bool,
}

/// Rounded to the nearest, and a half up.
fn round(number: i64, divisor: i64) -> i64 {
    (2 * number + divisor) / (2 * divisor)
}

/// Gives the units one after the other, each to the part that is furthest below its exact share. The first one wins.
fn split(sum: i64, weights: &[i64]) -> Vec<i64> {
    let all: i64 = weights.iter().sum();
    let mut parts: Vec<_> = weights
        .iter()
        .map(|weight| if all == 0 { 0 } else { sum * weight / all })
        .collect();
    while parts.iter().sum::<i64>() < sum {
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

/// Goods, discount, shipping, tax and total in cents, then what is missing.
type Answer = ([Option<i64>; 5], Vec<&'static str>);

fn simple(wanted: &Wanted, setting: Setting) -> Answer {
    let mut missing = Vec::new();
    let lines = &wanted.lines;
    if lines.is_empty() {
        missing.push("no_lines");
    }
    if lines
        .iter()
        .any(|(n, pieces)| PRICES[*n].is_none() || (*pieces > PIECES && !is_gift(*n)))
    {
        missing.push("lines");
    }
    let counted: Vec<_> = lines
        .iter()
        .filter_map(|(n, pieces)| Some((*n, PRICES[*n]? * pieces)))
        .collect();
    let values: Vec<_> = counted.iter().map(|line| line.1).collect();
    let goods: i64 = values.iter().sum();
    let has_discount = !setting.needs_code || wanted.has_code;
    let discount = if has_discount {
        round(goods * setting.discount, 100)
    } else {
        0
    };
    let parts = split(discount, &values);
    let counted: Vec<_> = counted
        .iter()
        .zip(parts)
        .map(|((n, value), part)| (*n, value - part))
        .collect();
    let nothing =
        |shipping, missing| ([Some(goods), Some(discount), shipping, None, None], missing);
    let Some(country) = wanted.country else {
        missing.push("address");
        return nothing(None, missing);
    };
    if counted.is_empty() {
        return nothing(None, missing);
    }
    let shipped: i64 = counted
        .iter()
        .filter(|line| !is_gift(line.0))
        .map(|line| line.1)
        .sum();
    let is_shipped = counted.iter().any(|line| !is_gift(line.0));
    let shipping = match wanted.method {
        _ if !is_shipped => None,
        Some("standard") => Some(500),
        Some("express") => Some(1200),
        Some("free") if country == "FR" => Some(if shipped >= 5000 { 0 } else { 700 }),
        _ => {
            missing.push("shipping_method");
            return nothing(None, missing);
        }
    };
    // Tenths of a percent.
    let (standard, books) = if country == "FR" {
        (200, 55)
    } else {
        (210, 210)
    };
    let mut by_rate: HashMap<i64, i64> = HashMap::new();
    for (n, value) in &counted {
        *by_rate
            .entry(if n % 3 == 0 { books } else { standard })
            .or_default() += value;
    }
    *by_rate.entry(standard).or_default() += shipping.unwrap_or(0);
    let taxes = by_rate.iter().map(|(rate, value)| {
        round(
            value * rate,
            if setting.include_tax {
                1000 + rate
            } else {
                1000
            },
        )
    });
    let tax: i64 = taxes.sum();
    let on_top = if setting.include_tax { 0 } else { tax };
    let total = goods - discount + shipping.unwrap_or(0) + on_top;
    (
        [
            Some(goods),
            Some(discount),
            shipping,
            Some(tax),
            Some(total),
        ],
        missing,
    )
}

fn is_gift(n: usize) -> bool {
    n == 8 || n == 9
}

/// The parts must add up, whatever the simple calculation says.
fn check_sums(answer: &Totals) {
    let sum = |field: fn(&checkout::api::LineTotals) -> Option<Amount>| -> i64 {
        answer
            .lines
            .iter()
            .filter_map(field)
            .map(Amount::minor)
            .sum()
    };
    assert_eq!(sum(|line| line.total), answer.goods.minor());
    assert_eq!(sum(|line| line.discount), answer.discount.minor());
    assert_eq!(
        answer
            .discounts
            .iter()
            .map(|one| one.amount.minor())
            .sum::<i64>(),
        answer.discount.minor()
    );
    let Some((tax, total)) = answer.tax.zip(answer.total) else {
        assert!(answer.taxes.is_empty() && answer.lines.iter().all(|line| line.tax.is_none()));
        return;
    };
    assert_eq!(
        answer
            .taxes
            .iter()
            .map(|one| one.sums.tax.minor())
            .sum::<i64>(),
        tax.minor()
    );
    assert_eq!(
        answer
            .taxes
            .iter()
            .map(|one| one.sums.gross.minor())
            .sum::<i64>(),
        total.minor()
    );
    // What is left is the tax of shipping.
    let of_shipping = tax.minor() - sum(|line| line.tax);
    let shipping = answer.shipping.map_or(0, Amount::minor);
    assert!(
        (0..=shipping).contains(&of_shipping),
        "{of_shipping} of {shipping}"
    );
}

#[sqlx::test]
async fn ten_thousand_carts_are_right(db: PgPool) {
    let shop = shop(&db).await;
    shop.ready(true).await;
    shop.method(
        "free",
        "7",
        json!({"countries": ["FR"], "free_from": euro("50")}),
    )
    .await;
    let belgium = json!({"country": "BE", "rates": [{"class": "standard", "percent": "21"}]});
    shop.run::<tax::api::SetTaxRates>(belgium).await.unwrap();
    let mut variants = Vec::new();
    for (n, price) in PRICES.iter().enumerate() {
        let more = if is_gift(n) {
            json!({"delivery": "gift_card"})
        } else {
            Value::Null
        };
        let price = price.map(|cents| format!("{}.{:02}", cents / 100, cents % 100));
        variants.push(
            shop.sold(&format!("V{n}"), &price.unwrap_or_default(), more)
                .await,
        );
    }
    let books = "SELECT product_id::text FROM catalog.variant WHERE (id - (SELECT min(id) FROM catalog.variant)) % 3 = 0";
    let books = json!({"class": "books", "products": shop.texts(books).await});
    assert_eq!(
        shop.run::<SetProductTaxClass>(books).await.unwrap().changed,
        4
    );

    let mut dice = Dice(0x5851_f42d_4c95_7f2d);
    let (mut finished, mut seen) = (0, HashMap::new());
    for round in 0..20 {
        let setting = Setting {
            include_tax: round % 2 == 0,
            discount: dice.one(&[1, 5, 10, 33, 50, 99, 100]),
            needs_code: dice.roll(2) == 0,
        };
        sqlx::raw_sql(AssertSqlSafe(format!(
            "UPDATE tax.market SET prices_include_tax = {}; DELETE FROM cart.cart; DELETE FROM checkout.choice;
             UPDATE promotion.promotion SET ends_at = now() WHERE ends_at IS NULL",
            setting.include_tax
        ))).execute(&db).await.unwrap();
        let code = format!("EARLY{round}");
        let codes = if setting.needs_code {
            vec![code.as_str()]
        } else {
            Vec::new()
        };
        shop.promotion("Early", &setting.discount.to_string(), &codes, None)
            .await;

        let carts: Vec<_> = (0..500)
            .map(|_| {
                let mut lines = Vec::new();
                let most = dice.one(&[1, 3, 60, 1100]);
                for (n, price) in PRICES.iter().enumerate() {
                    // Lines without a price are rare, and some carts have only gift cards.
                    let sides = if price.is_none() { 20 } else { 4 };
                    if dice.roll(sides) == 0 {
                        lines.push((n, 1 + dice.roll(most)));
                    }
                }
                if dice.roll(10) == 0 {
                    lines.retain(|line| is_gift(line.0));
                }
                Wanted {
                    lines,
                    country: dice.one(&[None, Some("FR"), Some("FR"), Some("BE"), Some("BE")]),
                    method: dice.one(&[
                        None,
                        Some("standard"),
                        Some("standard"),
                        Some("express"),
                        Some("free"),
                        Some("free"),
                    ]),
                    has_code: dice.roll(3) > 0,
                }
            })
            .collect();
        // All carts of a round in one go, as their owners would save them.
        let owner = |n: usize| Caller::visitor(format!("guest-{n}"));
        let (mut choices, mut lines) = (Vec::new(), Vec::new());
        for (n, cart) in carts.iter().enumerate() {
            choices.push(json!({"owner": owner(n).to_string(), "country": cart.country, "method": cart.method,
                "codes": if cart.has_code { vec![code.as_str()] } else { Vec::new() }}));
            for (variant, pieces) in &cart.lines {
                lines.push(json!({"owner": owner(n).to_string(), "variant": variants[*variant], "pieces": pieces}));
            }
        }
        sqlx::query("WITH saved AS (INSERT INTO checkout.choice (owner, channel_id, country, method, codes)
                 SELECT owner, 1, country, method, ARRAY(SELECT jsonb_array_elements_text(codes))
                 FROM jsonb_to_recordset($1) AS c(owner text, country text, method text, codes jsonb))
             INSERT INTO cart.cart (owner, channel_id) SELECT value ->> 'owner', 1 FROM jsonb_array_elements($1)")
            .bind(Value::from(choices)).execute(&db).await.unwrap();
        sqlx::query("INSERT INTO cart.line (cart_id, variant_id, quantity)
             SELECT c.id, l.variant, l.pieces FROM jsonb_to_recordset($1) AS l(owner text, variant bigint, pieces bigint)
             JOIN cart.cart c USING (owner) ORDER BY l.variant")
            .bind(Value::from(lines)).execute(&db).await.unwrap();

        let mut callers = JoinSet::new();
        for start in 0..8 {
            let database = shop.database.clone();
            callers.spawn(async move {
                let mut answers = Vec::new();
                for n in (start..500).step_by(8) {
                    let caller = Caller::visitor(format!("guest-{n}"));
                    answers.push((
                        n,
                        totals(
                            &database,
                            &caller,
                            &catalog::api::ChannelCode::new("eu_web"),
                        )
                        .await
                        .unwrap(),
                    ));
                }
                answers
            });
        }
        for (n, answer) in callers.join_all().await.into_iter().flatten() {
            let cart = &carts[n];
            check_sums(&answer);
            let cents = |amount: Option<Amount>| amount.map(Amount::minor);
            let sums = [
                Some(answer.goods),
                Some(answer.discount),
                answer.shipping,
                answer.tax,
                answer.total,
            ]
            .map(cents);
            let missing = serde_json::to_value(&answer.missing).unwrap();
            let (expected, words) = simple(cart, setting);
            assert_eq!(
                (sums, missing),
                (expected, json!(words)),
                "{setting:?} {cart:?}"
            );
            finished += usize::from(answer.missing.is_empty());
            for word in words {
                *seen.entry(word).or_insert(0) += 1;
            }
        }
    }
    println!("{finished} can be ordered, missing: {seen:?}");
    assert!(finished > 3000 && seen.len() == 4 && seen.values().all(|count| *count > 200));
}
