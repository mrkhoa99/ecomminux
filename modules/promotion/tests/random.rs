//! SC-001 of M1 and SC-003 of M2: random carts with codes are compared with a slow and simple program. It looks at each piece, and tries every choice.
//! Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::time::{Duration, SystemTime};

use ecomminux_kernel::api::Time;
use promotion::api::{Discounts, discounts};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, euro, shop};

const PRODUCTS: usize = 24;
/// The parent of each category. 0 and 4 are at the top.
const PARENTS: [Option<usize>; 6] = [None, Some(0), Some(1), Some(0), None, Some(4)];

struct Dice(u64);

impl Dice {
    /// From 0 to `sides` - 1.
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }

    fn some(&mut self, count: u64, from: usize) -> Vec<usize> {
        let mut all: Vec<_> = (0..count)
            .map(|_| usize::try_from(self.roll(from as u64)).unwrap())
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }
}

struct Product {
    /// In millionths. `None` for no price.
    price: Option<i128>,
    categories: Vec<usize>,
}

#[derive(Debug, Default)]
struct Promotion {
    id: i64,
    /// In hours from now.
    start: Option<i64>,
    end: Option<i64>,
    percent: i128,
    amount: i128,
    buy: usize,
    free: usize,
    products: Vec<usize>,
    categories: Vec<usize>,
    minimum: i128,
    most: Option<i128>,
    combines: bool,
    /// It counts only with this.
    code: Option<String>,
}

/// Cents for some pieces with a price in millionths.
fn cents(price: i128, pieces: usize) -> i128 {
    (price * pieces as i128 + 5_000) / 10_000
}

impl Promotion {
    fn runs(&self, hour: i64) -> bool {
        self.start.is_some_and(|start| start <= hour) && self.end.is_none_or(|end| hour < end)
    }

    fn is_for(&self, number: usize, product: &Product) -> bool {
        let mut all = self.products.is_empty() && self.categories.is_empty();
        all |= self.products.contains(&number);
        for own in &product.categories {
            let mut next = Some(*own);
            while let Some(category) = next {
                all |= self.categories.contains(&category);
                next = PARENTS[category];
            }
        }
        all
    }
}

/// A line of the simple program.
#[derive(Clone)]
struct Line {
    product: usize,
    price: i128,
    total: i128,
    left: i128,
    /// Pieces that are not free.
    paid: usize,
}

/// Gives units one after the other to the line that is most behind its exact part.
fn split(amount: i128, weights: &[i128]) -> Vec<i128> {
    let whole: i128 = weights.iter().sum();
    let mut parts: Vec<_> = weights.iter().map(|own| amount * own / whole).collect();
    while parts.iter().sum::<i128>() < amount {
        let behind = |line: usize| amount * weights[line] - parts[line] * whole;
        let most = (0..parts.len()).map(behind).max().unwrap();
        let line = (0..parts.len()).find(|line| behind(*line) == most).unwrap();
        parts[line] += 1;
    }
    parts
}

/// The parts of a promotion, or why it does not count.
fn apply(
    promotion: &Promotion,
    lines: &mut [Line],
    products: &[Product],
) -> Result<Vec<i128>, &'static str> {
    let fits = |line: &Line| promotion.is_for(line.product, &products[line.product]);
    let own: Vec<bool> = lines.iter().map(fits).collect();
    if !own.contains(&true) {
        return Err("no_products");
    }
    let of_own = |value: fn(&Line) -> i128| -> Vec<i128> {
        let lines = lines.iter().zip(&own);
        lines
            .map(|(line, own)| if *own { value(line) } else { 0 })
            .collect()
    };
    if of_own(|line| line.total).iter().sum::<i128>() < promotion.minimum {
        return Err("below_minimum");
    }
    let left = of_own(|line| line.left);
    let whole: i128 = left.iter().sum();
    if whole == 0 {
        return Err("nothing_left");
    }
    let mut free = vec![0; lines.len()];
    let (weights, mut amount) = if promotion.buy > 0 {
        // Every piece by itself, the cheapest first.
        let mut pieces = Vec::new();
        for (number, line) in lines.iter().enumerate() {
            if left[number] > 0 {
                pieces.extend(vec![(line.price, number); line.paid]);
            }
        }
        pieces.sort_unstable();
        let groups = pieces.len() / (promotion.buy + promotion.free);
        if groups == 0 {
            return Err("too_few_pieces");
        }
        for (_, number) in &pieces[..groups * promotion.free] {
            free[*number] += 1;
        }
        let worth = |number: usize| {
            let line: &Line = &lines[number];
            cents(line.price, line.paid) - cents(line.price, line.paid - free[number])
        };
        let worth: Vec<_> = (0..lines.len()).map(worth).collect();
        let sum = worth.iter().sum();
        (worth, sum)
    } else if promotion.percent > 0 {
        let amount = (whole * promotion.percent * 2 + 1_000_000) / 2_000_000;
        (left, amount)
    } else {
        (left, promotion.amount.min(whole))
    };
    if let Some(most) = promotion.most {
        amount = amount.min(most);
    }
    if amount == 0 {
        return Err("nothing_left");
    }
    let parts = split(amount, &weights);
    for (number, line) in lines.iter_mut().enumerate() {
        line.left -= parts[number];
        line.paid -= free[number];
    }
    Ok(parts)
}

type Used = Vec<(i64, Vec<i128>)>;
type Unused = Vec<(i64, &'static str)>;

fn simple(promotions: &[&Promotion], lines: &[Line], products: &[Product]) -> (Used, Unused) {
    let rank = |one: &Promotion| {
        let rank = if one.buy > 0 {
            0
        } else if one.percent > 0 {
            1
        } else {
            2
        };
        (rank, one.id)
    };
    // All that can be combined are the first choice, and then each other one alone.
    let mut group: Vec<_> = promotions.iter().filter(|one| one.combines).collect();
    group.sort_by_key(|one| rank(one));
    let mut choices = vec![group];
    for one in promotions.iter().filter(|one| !one.combines) {
        choices.push(vec![one]);
    }
    let run = |choice: &[&&Promotion]| {
        let mut lines = lines.to_vec();
        let results = choice.iter();
        let results = results.map(|one| (one.id, apply(one, &mut lines, products)));
        results.collect::<Vec<_>>()
    };
    let results: Vec<_> = choices.iter().map(|choice| run(choice)).collect();
    let value = |result: &Vec<(i64, Result<Vec<i128>, _>)>| -> i128 {
        let parts = result.iter().filter_map(|(_, parts)| parts.as_ref().ok());
        parts.flatten().sum()
    };
    let most = results.iter().map(value).max().unwrap();
    let best = results
        .iter()
        .position(|result| value(result) == most)
        .unwrap();
    let mut used = Vec::new();
    let mut unused = Vec::new();
    for (number, choice) in choices.iter().enumerate() {
        for (place, one) in choice.iter().enumerate() {
            if number == best {
                match results[number][place].1.clone() {
                    Ok(parts) => used.push((one.id, parts)),
                    Err(reason) => unused.push((one.id, reason)),
                }
            } else {
                let alone = run(&[one]).remove(0).1;
                unused.push((one.id, alone.err().unwrap_or("another_is_better")));
            }
        }
    }
    unused.sort_unstable();
    (used, unused)
}

/// The answer of the module in the same form.
fn short(answer: &Discounts, places: &[usize]) -> (Used, Unused) {
    let used = answer.discounts.iter().map(|one| {
        let part = |place: &usize| {
            let part = one.lines.iter().find(|part| part.line == *place);
            part.map_or(0, |part| i128::from(part.amount.minor()))
        };
        let parts: Vec<_> = places.iter().map(part).collect();
        // No line is named that has no price.
        assert_eq!(parts.iter().sum::<i128>(), i128::from(one.amount.minor()));
        (one.promotion, parts)
    });
    let reasons = [
        "no_products",
        "below_minimum",
        "too_few_pieces",
        "nothing_left",
        "another_is_better",
    ];
    let unused = answer.others.iter().map(|one| {
        let text = serde_json::to_value(one.reason).unwrap();
        let known = reasons.iter().find(|reason| **reason == text).unwrap();
        (one.promotion, *known)
    });
    (used.collect(), unused.collect())
}

fn money(cents: i128) -> Value {
    euro(&format!("{}.{:02}", cents / 100, cents % 100))
}

fn hour(now: SystemTime, hours: i64) -> SystemTime {
    let time = Duration::from_secs(hours.unsigned_abs() * 3600);
    if hours < 0 { now - time } else { now + time }
}

async fn random_promotion(
    shop: &Shop,
    dice: &mut Dice,
    now: SystemTime,
    products: &[(String, String)],
    categories: &[String],
) -> Promotion {
    let mut one = Promotion::default();
    let mut json = json!({"market": "1", "name": "P"});
    match dice.roll(3) {
        0 => {
            one.percent = [5_000, 100_000, 125_000, 333_333, 500_000, 1_000_000]
                [usize::try_from(dice.roll(6)).unwrap()];
            json["percent"] = json!(format!(
                "{}.{:04}",
                one.percent / 10_000,
                one.percent % 10_000
            ));
        }
        1 => {
            one.amount = i128::from(dice.roll(6000)) + 1;
            json["amount"] = money(one.amount);
        }
        _ => {
            (one.buy, one.free) =
                [(1, 1), (2, 1), (3, 2), (1, 3)][usize::try_from(dice.roll(4)).unwrap()];
            (json["buy"], json["free"]) = (json!(one.buy), json!(one.free));
        }
    }
    if one.amount == 0 && dice.roll(3) == 0 {
        one.most = Some(i128::from(dice.roll(3000)) + 1);
        json["most"] = money(one.most.unwrap());
    }
    if dice.roll(3) == 0 {
        one.minimum = i128::from(dice.roll(20_000)) + 1;
        json["minimum"] = money(one.minimum);
    }
    if dice.roll(3) > 0 {
        let count = dice.roll(6);
        one.products = dice.some(count, PRODUCTS);
        let ids = one.products.iter().map(|number| &products[*number].0);
        json["products"] = json!(ids.collect::<Vec<_>>());
        let count = dice.roll(3);
        one.categories = dice.some(count, PARENTS.len());
        let ids = one.categories.iter().map(|number| &categories[*number]);
        json["categories"] = json!(ids.collect::<Vec<_>>());
    }
    one.combines = dice.roll(2) == 0;
    json["combines"] = json!(one.combines);
    if dice.roll(10) > 0 {
        let start = i64::try_from(dice.roll(6)).unwrap() - 3;
        one.start = Some(start);
        json["starts_at"] = json!(Time(hour(now, start)));
        if dice.roll(2) == 0 {
            let end = start + 1 + i64::try_from(dice.roll(4)).unwrap();
            one.end = Some(end);
            json["ends_at"] = json!(Time(hour(now, end)));
        }
    }
    let needs_code = dice.roll(3) == 0;
    json["needs_code"] = json!(needs_code);
    let (status, answer) = shop.post(&json).await;
    assert_eq!(status, 200, "{json} {answer}");
    let id = answer["id"].as_str().unwrap();
    one.id = id.parse().unwrap();
    if needs_code {
        let code = format!("CODE-{id}");
        let (status, _) = shop.coupons(id, json!({"codes": [code]})).await;
        assert_eq!(status, 200);
        one.code = Some(code);
    }
    one
}

async fn compare(db: &PgPool, seed: u64) {
    let shop = shop(db).await;
    let mut dice = Dice(seed);
    // Half an hour away from each start and end, so that the speed of the test does not matter.
    let now = SystemTime::now() - Duration::from_secs(1800);
    let mut categories: Vec<String> = Vec::new();
    for (number, parent) in PARENTS.iter().enumerate() {
        let parent = parent.map(|parent| categories[parent].clone());
        let name = format!("C{number}");
        categories.push(shop.category(&name, parent.as_deref()).await);
    }
    let (mut ids, mut products) = (Vec::new(), Vec::new());
    for number in 0..PRODUCTS {
        let own = shop.product(&format!("S{number}")).await;
        let price = match dice.roll(8) {
            0 => None,
            1 => Some(0),
            2 => Some(i128::from(dice.roll(40_000))),
            // Some prices are the same.
            3 | 4 => Some(i128::from(dice.roll(4) + 1) * 5_000_000),
            _ => Some(i128::from(dice.roll(9000) + 1) * 10_000),
        };
        if let Some(price) = price {
            let text = format!("{}.{:06}", price / 1_000_000, price % 1_000_000);
            shop.price("1", &own.1, euro(&text)).await;
        }
        let count = dice.roll(3);
        let inside = dice.some(count, PARENTS.len());
        for category in &inside {
            shop.place(&categories[*category], &[&own.0]).await;
        }
        ids.push(own);
        products.push(Product {
            price,
            categories: inside,
        });
    }
    let mut seen = std::collections::BTreeMap::new();
    for _ in 0..25 {
        let clear = "DELETE FROM promotion.coupon; DELETE FROM promotion.promotion";
        sqlx::raw_sql(clear).execute(db).await.unwrap();
        let mut promotions = Vec::new();
        for _ in 0..dice.roll(9) {
            let one = random_promotion(&shop, &mut dice, now, &ids, &categories);
            promotions.push(one.await);
        }
        for _ in 0..125 {
            let count = dice.roll(7) + 1;
            let mut cart: Vec<(usize, u32)> = Vec::new();
            for _ in 0..count {
                // A variant can be there twice.
                let product = usize::try_from(dice.roll(PRODUCTS as u64)).unwrap();
                cart.push((product, u32::try_from(dice.roll(7) + 1).unwrap()));
            }
            // It is half past the hour 0.
            let later = i64::try_from(dice.roll(4)).unwrap();
            let at = (later > 0).then(|| hour(now, later) + Duration::from_secs(1800));
            let asked: Vec<(i64, u32)> = cart
                .iter()
                .map(|(product, pieces)| (ids[*product].1.parse().unwrap(), *pieces))
                .collect();
            let codes = promotions.iter().filter_map(|one| one.code.as_deref());
            let codes: Vec<_> = codes.filter(|_| dice.roll(3) > 0).collect();
            let answer = discounts(&shop.database, 1, None, &asked, &codes, at);
            let answer = answer.await.unwrap();

            let (mut places, mut lines) = (Vec::new(), Vec::new());
            for (place, (product, pieces)) in cart.iter().enumerate() {
                let Some(price) = products[*product].price else {
                    assert!(answer.lines[place].total.is_none());
                    assert!(answer.lines[place].discount.is_none());
                    continue;
                };
                places.push(place);
                let paid = usize::try_from(*pieces).unwrap();
                let total = cents(price, paid);
                lines.push(Line {
                    product: *product,
                    price,
                    total,
                    left: total,
                    paid,
                });
            }
            let has_code = |one: &Promotion| {
                let code = one.code.as_deref();
                code.is_none_or(|code| codes.contains(&code))
            };
            let running = promotions
                .iter()
                .filter(|one| one.runs(later) && has_code(one));
            let running: Vec<_> = running.collect();
            let expected = simple(&running, &lines, &products);
            assert_eq!(
                short(&answer, &places),
                expected,
                "{cart:?} {later} {running:?}"
            );

            // Each code has the result of its promotion.
            for (code, result) in codes.iter().zip(&answer.codes) {
                let own = promotions
                    .iter()
                    .find(|one| one.code.as_deref() == Some(code));
                let own = own.unwrap();
                assert_eq!(
                    (result.code.as_str(), result.promotion),
                    (*code, Some(own.id))
                );
                let reason = expected.1.iter().find(|(id, _)| *id == own.id);
                let reason = reason.map(|(_, reason)| *reason);
                let reason = if own.runs(later) {
                    reason
                } else {
                    Some("not_running")
                };
                assert_eq!(serde_json::to_value(result.reason).unwrap(), json!(reason));
                let counts = answer.discounts.iter().find(|one| one.promotion == own.id);
                assert_eq!(
                    counts.and_then(|one| one.coupon),
                    result.coupon.filter(|_| reason.is_none())
                );
                let what = if reason.is_none() {
                    "code counts"
                } else {
                    "code does not count"
                };
                *seen.entry(what.to_owned()).or_insert(0) += 1;
            }

            // The limits, without the simple program.
            let minor = |amount: ecomminux_kernel::money::Amount| i128::from(amount.minor());
            let mut sum = 0;
            for (line, place) in lines.iter().zip(&places) {
                let total = minor(answer.lines[*place].total.unwrap());
                let discount = minor(answer.lines[*place].discount.unwrap());
                assert_eq!(total, line.total);
                assert!((0..=total).contains(&discount));
                sum += discount;
            }
            assert_eq!(sum, minor(answer.discount));
            for one in &answer.discounts {
                let promotion = running.iter().find(|own| own.id == one.promotion);
                let most = promotion.unwrap().most.unwrap_or(i128::MAX);
                assert!(minor(one.amount) <= most);
            }
            *seen
                .entry(format!("{} count", expected.0.len()))
                .or_insert(0) += 1;
            for (_, reason) in expected.1 {
                *seen.entry(reason.to_owned()).or_insert(0) += 1;
            }
        }
    }
    println!("{seen:?}");
    // The carts were not too simple.
    for what in [
        "1 count",
        "2 count",
        "3 count",
        "too_few_pieces",
        "nothing_left",
        "another_is_better",
        "code counts",
    ] {
        assert!(
            seen.get(what).is_some_and(|times| *times > 5),
            "{what}: {seen:?}"
        );
    }
}

#[sqlx::test]
async fn as_a_simple_program_1(db: PgPool) {
    compare(&db, 0x1234_5678_9abc_def1).await;
}

#[sqlx::test]
async fn as_a_simple_program_2(db: PgPool) {
    compare(&db, 0x0fed_cba9_8765_4321).await;
}

#[sqlx::test]
async fn as_a_simple_program_3(db: PgPool) {
    compare(&db, 0x5555_1111_7777_3333).await;
}

#[sqlx::test]
async fn as_a_simple_program_4(db: PgPool) {
    compare(&db, 0x0246_8ace_1357_9bdf).await;
}
