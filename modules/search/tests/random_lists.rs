//! SC-003: random requests for lists have the same answer as a slow and simple program, which looks at
//! every product. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::collections::{BTreeMap, BTreeSet};

use catalog::api::{
    AddAttribute, AddCategory, AddChannel, AddLanguage, AddMarket, CreateProduct, PlaceProducts,
    SetOffers, SetProductState, SetSpecialValues,
};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Random, Shop, encode, shop, work};

/// Words as they are in names, and without accents.
const WORDS: [(&str, &str); 8] = [
    ("Sofa", "sofa"),
    ("sofabed", "sofabed"),
    ("Éclair", "eclair"),
    ("RED", "red"),
    ("reddish", "reddish"),
    ("Đèn", "den"),
    ("12", "12"),
    ("125", "125"),
];
const CHOICES: [&str; 3] = ["oak", "pine", "steel"];
const SIZES: [&str; 3] = ["S", "M", "L"];
const COLOURS: [&str; 3] = ["Red", "Blue", "Cẩm"];
const DATES: [&str; 3] = ["2025-12-31", "2026-01-01", "2026-06-15"];
const CATEGORIES: usize = 6;

/// All that the simple program knows about a product.
#[derive(Debug, Default)]
struct Known {
    id: i64,
    /// In English and French, as places in `WORDS`.
    names: [Vec<usize>; 2],
    material: Option<&'static str>,
    rooms: Vec<&'static str>,
    /// In tenths.
    width: Option<i64>,
    made_on: Option<&'static str>,
    foldable: Option<bool>,
    variants: Vec<KnownVariant>,
    /// With the place in each.
    categories: BTreeMap<usize, u64>,
    is_offered: [bool; 2],
}

#[derive(Debug)]
struct KnownVariant {
    size: &'static str,
    colour: &'static str,
    weight: i64,
}

fn pick<T: Copy>(random: &mut Random, all: &[T]) -> T {
    all[usize::try_from(random.below(all.len() as u64)).unwrap()]
}

fn some<T: Copy>(random: &mut Random, all: &[T]) -> Vec<T> {
    let all = all.iter().filter(|_| random.chance(2));
    all.copied().collect()
}

fn tenths(number: i64) -> String {
    let sign = if number < 0 { "-" } else { "" };
    let number = number.abs();
    format!("{sign}{}.{}", number / 10, number % 10)
}

fn name(words: &[usize]) -> String {
    let words: Vec<_> = words.iter().map(|word| WORDS[*word].0).collect();
    words.join(" ")
}

fn plain(words: &[usize]) -> String {
    let words: Vec<_> = words.iter().map(|word| WORDS[*word].1).collect();
    words.join(" ")
}

/// Category 0 has 1 and 2 inside, 1 has 3 inside, and 4 and 5 are alone. 5 is hidden.
fn parent(category: usize) -> Option<usize> {
    [None, Some(0), Some(0), Some(1), None, None][category]
}

async fn prepare(shop: &Shop) {
    let market = json!({"code": "eu", "name": "EU", "currency": "EUR", "countries": ["FR"],
        "open": true, "offers_all": false});
    shop.run::<AddMarket>(market).await.unwrap();
    for code in ["web", "app"] {
        let channel = json!({"market": "1", "code": code, "name": code, "open": true});
        shop.run::<AddChannel>(channel).await.unwrap();
    }
    for code in ["en", "fr"] {
        shop.run::<AddLanguage>(json!({"code": code, "name": code}))
            .await
            .unwrap();
    }
    let choices: Vec<_> = CHOICES
        .iter()
        .map(|code| json!({"code": code, "name": code}))
        .collect();
    for (code, owner, kind) in [
        ("material", "product", "choice"),
        ("rooms", "product", "choices"),
        ("width", "product", "number"),
        ("made_on", "product", "date"),
        ("foldable", "product", "yes_no"),
        ("weight", "variant", "number"),
    ] {
        let mut json = json!({"code": code, "name": code, "owner": owner, "kind": kind,
            "public": true});
        if kind.starts_with("choice") {
            json["choices"] = json!(choices);
        }
        shop.run::<AddAttribute>(json).await.unwrap();
    }
    for category in 0..CATEGORIES {
        let parent = parent(category).map(|id| (id + 1).to_string());
        let json =
            json!({"name": format!("C{category}"), "parent": parent, "visible": category != 5});
        let id = shop.run::<AddCategory>(json).await.unwrap().id;
        assert_eq!(id, i64::try_from(category).unwrap() + 1);
    }
}

fn random_product(random: &mut Random) -> Known {
    let mut names = || {
        let count = random.below(3) + 1;
        let word = |_| usize::try_from(random.below(WORDS.len() as u64)).unwrap();
        (0..count).map(word).collect::<Vec<_>>()
    };
    let names = [names(), names()];
    let mut variants = Vec::new();
    for size in SIZES {
        for colour in COLOURS {
            if random.chance(3) || (variants.is_empty() && size == "L" && colour == "Cẩm") {
                let weight = i64::try_from(random.below(5)).unwrap();
                variants.push(KnownVariant {
                    size,
                    colour,
                    weight,
                });
            }
        }
    }
    Known {
        names,
        material: random.chance(2).then(|| pick(random, &CHOICES)),
        rooms: some(random, &CHOICES),
        width: random
            .chance(2)
            .then(|| i64::try_from(random.below(400)).unwrap() - 100),
        made_on: random.chance(2).then(|| pick(random, &DATES)),
        foldable: random.chance(2).then(|| random.chance(2)),
        variants,
        is_offered: [!random.chance(5), !random.chance(3)],
        ..Known::default()
    }
}

/// Saves it, and gives it an ID.
async fn save(shop: &Shop, random: &mut Random, known: &mut Known, number: u64) {
    let used =
        |all: &[&'static str], own: fn(&KnownVariant) -> &'static str| -> Vec<&'static str> {
            let own: BTreeSet<_> = known.variants.iter().map(own).collect();
            all.iter()
                .copied()
                .filter(|value| own.contains(value))
                .collect()
        };
    let variants = known.variants.iter().enumerate().map(|(place, variant)| {
        json!({"sku": format!("Q{number}X{place}"),
            "values": {"Size": variant.size, "Colour": variant.colour},
            "attributes": {"weight": variant.weight.to_string()}})
    });
    let json = json!({
        "name": name(&known.names[0]),
        "options": [{"name": "Size", "values": used(&SIZES, |own| own.size)},
            {"name": "Colour", "values": used(&COLOURS, |own| own.colour)}],
        "variants": variants.collect::<Vec<_>>(),
        "attributes": {
            "material": known.material,
            "rooms": (!known.rooms.is_empty()).then_some(&known.rooms),
            "width": known.width.map(tenths),
            "made_on": known.made_on,
            "foldable": known.foldable,
        },
    });
    known.id = shop.run::<CreateProduct>(json).await.unwrap().id;
    let id = known.id.to_string();
    let active = json!({"id": id, "version": "1", "state": "active"});
    shop.run::<SetProductState>(active).await.unwrap();
    let french = json!({"id": id, "language": "fr", "name": name(&known.names[1])});
    shop.run::<SetSpecialValues>(french).await.unwrap();
    for (channel, is_offered) in known.is_offered.iter().enumerate() {
        let offered = if *is_offered { "yes" } else { "no" };
        let json =
            json!({"channel": (channel + 1).to_string(), "products": [id], "offered": offered});
        shop.run::<SetOffers>(json).await.unwrap();
    }
    for category in 0..CATEGORIES {
        if random.chance(4) {
            let json = json!({"id": (category + 1).to_string(), "put": [id], "position": "last"});
            shop.run::<PlaceProducts>(json).await.unwrap();
            known.categories.insert(category, number);
        }
    }
}

type Check = Box<dyn Fn(&Known) -> bool>;
type CheckVariant = Box<dyn Fn(&KnownVariant) -> bool>;

/// One or two values, and their text in a request.
fn values(random: &mut Random, all: &[&'static str]) -> (Vec<&'static str>, String) {
    let values: Vec<_> = (0..=random.below(2)).map(|_| pick(random, all)).collect();
    let text = values.join(",");
    (values, text)
}

/// A range, and its text. `text` makes the text of an end.
fn range(random: &mut Random, low: i64, high: i64, text: fn(i64) -> String) -> (i64, i64, String) {
    let mut end = || low + i64::try_from(random.below(u64::try_from(high - low).unwrap())).unwrap();
    let (a, b) = (end(), end());
    let (from, to) = (a.min(b), a.max(b));
    match random.below(4) {
        0 => (from, i64::MAX, format!("{}..", text(from))),
        1 => (i64::MIN, to, format!("..{}", text(to))),
        2 => (from, from, text(from)),
        _ => (from, to, format!("{}..{}", text(from), text(to))),
    }
}

/// A random request: its address, and the products that the simple program finds.
fn request(random: &mut Random, all: &[Known]) -> (String, Vec<i64>) {
    let channel = usize::try_from(random.below(2)).unwrap();
    let language = usize::try_from(random.below(2)).unwrap();
    let mut address = format!("/search/products?channel={}", channel + 1);
    if language == 1 || random.chance(2) {
        address += ["&language=en", "&language=fr"][language];
    }
    let mut checks: Vec<Check> = vec![Box::new(move |own| own.is_offered[channel])];
    if random.chance(3) {
        let words = (0..=random.below(2)).map(|_| {
            let plain = pick(random, &WORDS).1;
            let length = usize::try_from(random.below(plain.len() as u64)).unwrap() + 1;
            plain[..length].to_owned()
        });
        let words: Vec<_> = words.collect();
        address += &format!("&words={}", encode(&words.join(" ").to_uppercase()));
        checks.push(Box::new(move |own| {
            let own = &own.names[language];
            let has = |word: &String| {
                own.iter()
                    .any(|place| WORDS[*place].1.starts_with(word.as_str()))
            };
            words.iter().all(has)
        }));
    }
    let (mut attributes, mut options) = (Vec::new(), Vec::new());
    let mut for_variant: Vec<CheckVariant> = Vec::new();
    if random.chance(4) {
        let (wanted, text) = values(random, &CHOICES);
        attributes.push(format!("material:{text}"));
        checks.push(Box::new(move |own| {
            own.material.is_some_and(|own| wanted.contains(&own))
        }));
    }
    if random.chance(4) {
        let (wanted, text) = values(random, &CHOICES);
        attributes.push(format!("rooms:{text}"));
        checks.push(Box::new(move |own| {
            own.rooms.iter().any(|own| wanted.contains(own))
        }));
    }
    if random.chance(4) {
        let (from, to, text) = range(random, -110, 310, tenths);
        attributes.push(format!("width:{text}"));
        checks.push(Box::new(move |own| {
            own.width.is_some_and(|own| (from..=to).contains(&own))
        }));
    }
    if random.chance(5) {
        let date = pick(random, &DATES);
        attributes.push(format!("made_on:{date}.."));
        checks.push(Box::new(move |own| {
            own.made_on.is_some_and(|own| own >= date)
        }));
    }
    if random.chance(5) {
        let wanted = random.chance(2);
        attributes.push(format!("foldable:{wanted}"));
        checks.push(Box::new(move |own| own.foldable == Some(wanted)));
    }
    if random.chance(4) {
        let (from, to, text) = range(random, 0, 5, |number| number.to_string());
        attributes.push(format!("weight:{text}"));
        for_variant.push(Box::new(move |own| (from..=to).contains(&own.weight)));
    }
    if random.chance(3) {
        let (wanted, text) = values(random, &SIZES);
        options.push(format!("size:{text}"));
        for_variant.push(Box::new(move |own| wanted.contains(&own.size)));
    }
    if random.chance(3) {
        let (wanted, text) = values(random, &COLOURS);
        options.push(format!("Colour:{}", text.to_uppercase()));
        for_variant.push(Box::new(move |own| wanted.contains(&own.colour)));
    }
    for (field, filters) in [("attributes", attributes), ("options", options)] {
        if !filters.is_empty() {
            address += &format!("&{field}={}", encode(&filters.join(";")));
        }
    }
    let category = random
        .chance(2)
        .then(|| usize::try_from(random.below(CATEGORIES as u64)).unwrap());
    if let Some(category) = category {
        address += &format!("&category={}", category + 1);
        checks.push(Box::new(move |own| {
            category != 5 && own.categories.keys().any(|own| is_inside(*own, category))
        }));
    }
    let sort = pick(random, &["", "name", "newest", "place"]);
    let sort = if sort == "place" && category.is_none() {
        ""
    } else {
        sort
    };
    if !sort.is_empty() {
        address += &format!("&sort={sort}");
    }
    let found = all.iter().filter(|own| {
        checks.iter().all(|check| check(own))
            && own
                .variants
                .iter()
                .any(|variant| for_variant.iter().all(|check| check(variant)))
    });
    let mut found: Vec<_> = found.collect();
    match (sort, category) {
        ("name", _) => found.sort_by_key(|own| (plain(&own.names[language]), own.id)),
        ("", Some(category)) | ("place", Some(category)) => found.sort_by_key(|own| {
            let place = own.categories.get(&category);
            (place.is_none(), place.copied(), own.id)
        }),
        _ => found.sort_by_key(|own| -own.id),
    }
    (address, found.iter().map(|own| own.id).collect())
}

/// Is it the same category, or one inside it?
fn is_inside(own: usize, category: usize) -> bool {
    own == category || parent(own).is_some_and(|above| is_inside(above, category))
}

/// All pages, with a random length.
async fn all_pages(shop: &Shop, random: &mut Random, address: &str) -> Vec<i64> {
    let limit = pick(random, &[3, 7, 100]);
    let mut ids = Vec::new();
    let mut after = String::new();
    loop {
        let address = format!("{address}&limit={limit}{after}");
        let (status, answer) = shop.get(None, &address).await;
        assert_eq!(status, 200, "{address}: {answer}");
        let items = answer["items"].as_array().unwrap().iter();
        ids.extend(items.map(|item| item["id"].as_str().unwrap().parse::<i64>().unwrap()));
        match &answer["next"] {
            Value::String(next) => after = format!("&after={next}"),
            _ => return ids,
        }
    }
}

#[sqlx::test]
async fn random_requests_have_the_right_answer(db: PgPool) {
    let shop = shop(&db).await;
    prepare(&shop).await;
    let mut random = Random(42);
    let mut all = Vec::new();
    for number in 0..80 {
        let mut known = random_product(&mut random);
        save(&shop, &mut random, &mut known, number).await;
        all.push(known);
    }
    let mut indexer = shop.indexer().await;
    work(&mut indexer).await;
    let (mut found, mut empty) = (0, 0);
    for _ in 0..1000 {
        let (address, expected) = request(&mut random, &all);
        let ids = all_pages(&shop, &mut random, &address).await;
        assert_eq!(ids, expected, "{address}");
        found += usize::from(!ids.is_empty() && ids.len() < 50);
        empty += usize::from(ids.is_empty());
    }
    println!("{found} short lists, {empty} empty ones");
    assert!(found > 300 && empty > 50, "{found} {empty}");
}
