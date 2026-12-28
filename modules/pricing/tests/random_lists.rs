//! SC-001: random changes over many months, compared with a simple model. The model only remembers how the shop
//! looked after each change, and finds everything out from that. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::BTreeMap;

use ecomminux_kernel::money::UnitPrice;
use pricing::api::{CurrentPrice, Reason, current_prices, price_offers};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{FIVE_CENTS, Rule, Shop, euro, in_minutes, shop_with, text};

/// In the time of the model. Each step takes one, so that later is always larger. Changes come at full hours, and
/// lists start and end at half past, so that the real clock cannot make a difference.
const HOUR: i64 = 1_000_000;

struct Random(u64);

impl Random {
    fn below(&mut self, end: i64) -> i64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % end.unsigned_abs()).cast_signed()
    }
}

/// A list and from how many pieces on. `None` is the base price.
type Source = Option<(usize, u32)>;

#[derive(Clone, Default)]
struct State {
    time: i64,
    /// Start and end of each list.
    periods: Vec<(Option<i64>, Option<i64>)>,
    /// In whole euros, by the variant.
    prices: BTreeMap<(usize, Source), i64>,
}

struct Model(Vec<State>);

/// A variant, and the group of who buys it.
type Buyer = (usize, Option<i64>);

const WHOLESALE: Option<i64> = Some(2);
/// This list is only for them.
const FOR_WHOLESALE: usize = 2;

impl Model {
    fn state(&self, time: i64) -> Option<&State> {
        let after = self.0.partition_point(|state| state.time <= time);
        self.0[..after].last()
    }

    /// The prices of a variant that count at a moment for a group.
    fn counting(&self, (variant, group): Buyer, time: i64) -> Vec<(Source, i64)> {
        let Some(state) = self.state(time) else {
            return Vec::new();
        };
        let own = state.prices.iter().filter(|((of, _), _)| *of == variant);
        let own = own.map(|((_, source), price)| (*source, *price));
        own.filter(|(source, _)| {
            source.is_none_or(|(list, _)| {
                let (start, end) = state.periods[list];
                let is_for_all = list != FOR_WHOLESALE;
                (is_for_all || group == WHOLESALE)
                    && start.is_some_and(|start| start <= time)
                    && end.is_none_or(|end| time < end)
            })
        })
        .collect()
    }

    /// Every moment when something could have changed, in order.
    fn moments(&self) -> Vec<i64> {
        let of = |state: &State| {
            let times = state.periods.iter().flat_map(|(start, end)| [*start, *end]);
            times.flatten().chain([state.time]).collect::<Vec<_>>()
        };
        let mut all: Vec<_> = self.0.iter().flat_map(of).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// What the shop must say about a line, before any rule.
    fn price(&self, moments: &[i64], variant: Buyer, quantity: u32, time: i64) -> Option<Line> {
        let began = |one: &(Source, i64)| {
            let before = moments.iter().rev().filter(|moment| **moment <= time);
            let same = before.take_while(|moment| self.counting(variant, **moment).contains(one));
            same.last().copied().unwrap()
        };
        let counting = self.counting(variant, time).into_iter();
        let fitting =
            counting.filter(|(source, _)| source.is_none_or(|(_, from)| from <= quantity));
        let best = fitting.min_by_key(|one| match one.0 {
            None => (one.1, 0, 0, 0),
            Some((list, from)) => (one.1, from, began(one), list),
        });
        let best = best?;
        let base = self.counting(variant, time).into_iter();
        let mut line = Line {
            price: best.1,
            base: base
                .clone()
                .find(|(source, _)| source.is_none())
                .map(|(_, price)| price),
            list: best.0,
            former: None,
        };
        if let Some((_, 1)) = best.0 {
            let end = began(&best);
            let start = end - 720 * HOUR;
            let between = moments
                .iter()
                .filter(|moment| (start..end).contains(*moment));
            let single = between.chain([&start]).flat_map(|moment| {
                let all = self.counting(variant, *moment).into_iter();
                all.filter(|(source, _)| source.is_none_or(|(_, from)| from == 1))
            });
            line.former = single.map(|(_, price)| price).min();
        }
        Some(line)
    }
}

/// In whole euros.
struct Line {
    price: i64,
    base: Option<i64>,
    /// And from how many pieces on it counts.
    list: Source,
    former: Option<i64>,
}

const SEVEN_PERCENT: Rule = Rule("wholesale", |context, price| {
    if context.quantity < 4 {
        return Ok(price);
    }
    let less = UnitPrice::from_micros(price.price().micros() / 100 * 93, context.currency);
    Ok(price.change(less, "wholesale.seven_percent"))
});

impl Line {
    /// As [`shown`], with a simple calculation in cents.
    fn text(&self, quantity: u32, has_rules: bool) -> String {
        let mut reasons = String::new();
        if let Some(base) = self.base {
            reasons += &format!(", base {}", base * 100);
        }
        if let Some((list, from)) = self.list {
            reasons += &format!(", list {} from {from} {}", list + 1, self.price * 100);
        }
        let discount = if has_rules && quantity >= 4 { 7 } else { 0 };
        let price = self.price * (100 - discount);
        if discount > 0 {
            reasons += &format!(", wholesale.seven_percent {price}");
        }
        let round = |cents: i64| match cents % 5 {
            _ if !has_rules => cents,
            rest @ 0..3 => cents - rest,
            rest => cents - rest + 5,
        };
        if round(price) != price {
            reasons += &format!(", swiss.five_cents {}", round(price));
        }
        let price = round(price);
        let former = self.former.map(|former| round(former * (100 - discount)));
        let former = former.filter(|former| *former > price);
        let total = price * i64::from(quantity);
        format!("{price}, total {total}, former {former:?}{reasons}")
    }
}

/// In cents, such as `700, total 700, former Some(900), base 900, list 1 from 1 700`.
fn shown(line: &CurrentPrice) -> String {
    let cents = |price: UnitPrice| {
        assert_eq!(price.micros() % 10_000, 0);
        price.micros() / 10_000
    };
    let former = line.former.map(cents);
    let (price, total) = (cents(line.price), line.total.minor());
    let mut text = format!("{price}, total {total}, former {former:?}");
    for reason in &line.reasons {
        text += &match reason {
            Reason::BasePrice { price } => format!(", base {}", cents(*price)),
            Reason::PriceList {
                list,
                quantity,
                price,
            } => format!(", list {list} from {quantity} {}", cents(*price)),
            Reason::Rule { code, price } => format!(", {code} {}", cents(*price)),
            other => panic!("{other:?}"),
        };
    }
    text
}

const VARIANTS: usize = 3;
const LISTS: usize = 3;

/// Changes the period of a list as somebody could, and the state in the same way.
async fn change_period(shop: &Shop, random: &mut Random, state: &mut State) {
    let list = usize::try_from(random.below(3)).unwrap();
    let id = (list + 1).to_string();
    let now = state.time;
    let old = state.periods[list];
    let half = |hours: i64| {
        (
            now + hours * HOUR + HOUR / 2,
            text(in_minutes(hours * 60 + 30)),
        )
    };
    let hours = random.below(300) - 60;
    let start = match random.below(5) {
        0 => None,
        1 | 2 if old.0.is_some() => Some((old.0.unwrap(), shop.start_of(&id).await)),
        _ => Some(half(hours)),
    };
    let end = match random.below(4) {
        0 => None,
        _ => Some(half(hours + 1 + random.below(600))),
    };
    let new = (
        start.as_ref().map(|start| start.0),
        end.as_ref().map(|end| end.0),
    );
    if new.0.zip(new.1).is_some_and(|(start, end)| end <= start) {
        return;
    }
    let is_running = old.0.is_some_and(|start| start <= now) && old.1.is_none_or(|end| now < end);
    let refused = is_running && new.0 != old.0 && new.0.is_some_and(|start| start <= now);
    let start = start.as_ref().map(|start| start.1.as_str());
    let end = end.as_ref().map(|end| end.1.as_str());
    let (status, answer) = shop.plan(&id, start, end).await;
    assert_eq!(status, if refused { 422 } else { 200 }, "{answer}");
    if !refused {
        state.periods[list] = new;
    }
}

async fn compare(db: PgPool, seed: u64, has_rules: bool) {
    let rules = if has_rules {
        vec![SEVEN_PERCENT, FIVE_CENTS]
    } else {
        Vec::new()
    };
    let shop = shop_with(&db, rules).await;
    let (_, ids) = shop.product(&["A", "B", "C"]).await;
    let numbers: Vec<i64> = ids.iter().map(|id| id.parse().unwrap()).collect();
    let mut state = State::default();
    for list in 0..LISTS {
        let group = if list == FOR_WHOLESALE {
            json!("2")
        } else {
            Value::Null
        };
        shop.list_for(group, None, None).await;
        state.periods.push((None, None));
    }
    let mut model = Model(Vec::new());
    let mut random = Random(seed);
    let (mut compared, mut from_list, mut with_former, mut changing) = (0, 0, 0, 0);
    let mut for_group = 0;
    let mut hours = 0;
    for step in 0..250 {
        if random.below(2) == 0 {
            let time = random.below(200) + 1;
            shop.wait(&format!("{time} hours")).await;
            hours += time;
        }
        state.time = hours * HOUR + step * 2;
        let variant = usize::try_from(random.below(3)).unwrap();
        let price = (random.below(5) > 0).then(|| random.below(9) + 1);
        let json = price.map_or(Value::Null, |price| euro(&price.to_string()));
        let source = match random.below(10) {
            0..3 => {
                shop.base(&ids[variant], json).await;
                Some(None)
            }
            3..7 => {
                let list = usize::try_from(random.below(3)).unwrap();
                let from = [1, 1, 5][usize::try_from(random.below(3)).unwrap()];
                let id = (list + 1).to_string();
                shop.in_list(&id, &ids[variant], from, json).await;
                Some(Some((list, from)))
            }
            _ => {
                change_period(&shop, &mut random, &mut state).await;
                None
            }
        };
        if let Some(source) = source {
            match price {
                Some(price) => state.prices.insert((variant, source), price),
                None => state.prices.remove(&(variant, source)),
            };
        }
        model.0.push(state.clone());

        let moments = model.moments();
        let quantities = [1, 4, 9];
        let asked = numbers
            .iter()
            .flat_map(|id| quantities.map(|quantity| (*id, quantity)));
        let asked: Vec<_> = asked.collect();
        let later = random.below(900);
        let later_at = Some(later);
        let offers = price_offers(shop.database.read(), &numbers).await.unwrap();
        let periods = offers.periods(shop.database.hooks()).unwrap();
        for hours in [0, later, later / 9] {
            // Not now, because a list could begin between the two questions.
            let time = in_minutes(hours * 60 + 15);
            let asked: Vec<_> = numbers.iter().map(|id| (*id, 1)).collect();
            let found = current_prices(&shop.database, 1, None, &asked, Some(time)).await;
            for (id, found) in numbers.iter().zip(found.unwrap()) {
                let own = periods.get(&(*id, 1)).into_iter().flatten();
                let period = own
                    .clone()
                    .find(|own| own.until.is_none_or(|until| until > time));
                let price = period.and_then(|period| period.price);
                assert_eq!(
                    price,
                    found.map(|one| one.price),
                    "seed {seed}, step {step}"
                );
                changing += u32::from(own.count() > 1);
            }
        }
        // General has no list, so it is as for a guest.
        let group = [None, WHOLESALE, Some(1)][usize::try_from(step % 3).unwrap()];
        let questions = [
            (None, None),
            (later_at, None),
            (None, WHOLESALE),
            (later_at, group),
        ];
        for (at, group) in questions {
            let time = at.map(|hours| in_minutes(hours * 60 + 30));
            let found = current_prices(&shop.database, 1, group, &asked, time).await;
            let time = state.time + 1 + at.map_or(0, |hours| hours * HOUR + HOUR / 2);
            for (place, found) in found.unwrap().into_iter().enumerate() {
                let found = found.as_ref().map_or("none".to_owned(), shown);
                let (variant, quantity) = (place / quantities.len(), quantities[place % 3]);
                let expected = model.price(&moments, (variant, group), quantity, time);
                let expected = expected.map(|line| line.text(quantity, has_rules));
                let expected = expected.unwrap_or("none".to_owned());
                let what =
                    format!("seed {seed}, step {step}, {variant}, {quantity}, {at:?}, {group:?}");
                assert_eq!(found, expected, "{what}");
                compared += 1;
                from_list += u32::from(found.contains(", list"));
                with_former += u32::from(found.contains("former Some"));
                for_group += u32::from(found.contains(", list 3"));
            }
        }
    }
    assert_eq!(numbers.len(), VARIANTS);
    println!(
        "{compared} compared, {from_list} from a list, {with_former} with a former price, {for_group} for a group"
    );
    assert!(for_group > 20, "{for_group}");
    assert!(from_list > 800 && with_former > 100 && changing > 100);
}

#[sqlx::test]
async fn as_a_simple_model_1(db: PgPool) {
    compare(db, 0x9E37, false).await;
}

#[sqlx::test]
async fn as_a_simple_model_2(db: PgPool) {
    compare(db, 0xBEEF, false).await;
}

#[sqlx::test]
async fn as_a_simple_model_3(db: PgPool) {
    compare(db, 77, false).await;
}

#[sqlx::test]
async fn as_a_simple_model_4(db: PgPool) {
    compare(db, 20_270_108, false).await;
}

#[sqlx::test]
async fn as_a_simple_model_with_rules_1(db: PgPool) {
    compare(db, 31, true).await;
}

#[sqlx::test]
async fn as_a_simple_model_with_rules_2(db: PgPool) {
    compare(db, 4711, true).await;
}
