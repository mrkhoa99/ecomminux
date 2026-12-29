//! The filters of a list, and how many products each value has. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{
    AddAttribute, AddLanguage, EditAttribute, EditCategory, EditChannel, SetProductState,
    TranslateAttribute, TranslateWords,
};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, active, category, encode, open_shop, product, ready, work};

const FILTERS: &str = "/search/filters?channel=web";

async fn filters(shop: &Shop, more: &str) -> Value {
    let (status, answer) = shop.get(None, &format!("{FILTERS}{more}")).await;
    assert_eq!(status, 200, "{more}: {answer}");
    answer
}

/// In short, such as `material: leather 2, wood 1` or `width: 1 from 10 to 10`.
fn short(answer: &Value) -> Vec<String> {
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let part = |part: &Value| {
        let name = part.get("code").or(part.get("option")).unwrap();
        let Some(values) = part.get("values") else {
            let (from, to) = (text(&part["from"]), text(&part["to"]));
            return format!("{}: {} from {from} to {to}", text(name), part["products"]);
        };
        let values = values.as_array().unwrap().iter();
        let values: Vec<_> = values
            .map(|value| format!("{} {}", text(&value["value"]), value["products"]))
            .collect();
        format!("{}: {}", text(name), values.join(", "))
    };
    let parts = ["attributes", "options"].map(|key| answer[key].as_array().unwrap());
    parts.into_iter().flatten().map(part).collect()
}

/// A shirt with these variants, which weigh 1, 2 and so on.
async fn shirt(shop: &Shop, name: &str, material: &str, variants: &[(&str, &str)]) -> i64 {
    let mut sizes: Vec<_> = variants.iter().map(|variant| variant.0).collect();
    let mut colours: Vec<_> = variants.iter().map(|variant| variant.1).collect();
    for list in [&mut sizes, &mut colours] {
        list.sort_unstable();
        list.dedup();
    }
    let variants = variants.iter().enumerate().map(|(place, (size, colour))| {
        json!({"sku": format!("{name}-{place}"), "values": {"Size": size, "Colour": colour},
            "attributes": {"weight": (place + 1).to_string()}})
    });
    let json = json!({
        "name": name, "attributes": {"material": material},
        "options": [{"name": "Size", "values": sizes}, {"name": "Colour", "values": colours}],
        "variants": variants.collect::<Vec<_>>(),
    });
    active(shop, json).await
}

// The clear rules. They were written before the code.

#[sqlx::test]
async fn values_are_counted_once_for_each_product(db: PgPool) {
    let shop = open_shop(&db).await;
    shirt(
        &shop,
        "A",
        "wood",
        &[("M", "Red"), ("M", "Blue"), ("L", "Red")],
    )
    .await;
    shirt(&shop, "B", "leather", &[("M", "Red")]).await;
    let values = json!({"material": "leather", "rooms": ["steel", "wood"], "width": "99.5",
        "made_on": "2026-01-31", "foldable": true, "care": "Wash", "margin": "3"});
    product(&shop, "C", values).await;
    let values = json!({"width": "-10", "made_on": "2025-12-01", "foldable": false});
    product(&shop, "D", values).await;
    product(&shop, "E", json!({"width": "1000", "foldable": false})).await;
    ready(&shop).await;
    let answer = filters(&shop, "").await;
    assert_eq!(answer["products"], 5);
    let expected = [
        "material: leather 2, wood 1",
        "rooms: wood 1, steel 1",
        "width: 3 from -10 to 1000",
        "made_on: 2 from 2025-12-01 to 2026-01-31",
        "foldable: true 1, false 2",
        "weight: 2 from 1 to 3",
        "Colour: Red 2, Blue 1",
        "Size: M 2, L 1",
    ];
    assert_eq!(short(&answer), expected);
}

#[sqlx::test]
async fn a_filter_does_not_count_for_its_own_values(db: PgPool) {
    let shop = open_shop(&db).await;
    shirt(&shop, "A", "wood", &[("M", "Red")]).await;
    shirt(&shop, "B", "leather", &[("M", "Blue"), ("L", "Red")]).await;
    shirt(&shop, "C", "leather", &[("L", "Blue")]).await;
    ready(&shop).await;
    let all = |parts: [&str; 4]| parts.map(ToOwned::to_owned).to_vec();
    for (more, products, expected) in [
        (
            "&options=Size:M",
            2,
            // Nobody can buy B in M and red.
            all([
                "material: leather 1, wood 1",
                "weight: 2 from 1 to 1",
                "Size: L 2, M 2",
                "Colour: Blue 1, Red 1",
            ]),
        ),
        (
            "&attributes=material:leather",
            2,
            all([
                "material: leather 2, wood 1",
                "weight: 2 from 1 to 2",
                "Colour: Blue 2, Red 1",
                "Size: L 2, M 1",
            ]),
        ),
        (
            "&attributes=material:leather&options=Size:M",
            1,
            all([
                "material: leather 1, wood 1",
                "weight: 1 from 1 to 1",
                "Size: L 2, M 1",
                "Colour: Blue 1",
            ]),
        ),
        (
            "&attributes=weight:2..",
            1,
            all([
                "material: leather 1",
                "weight: 3 from 1 to 2",
                "Colour: Red 1",
                "Size: L 1",
            ]),
        ),
        (
            "&options=Size:M;Colour:Red",
            1,
            all([
                "material: wood 1",
                "weight: 1 from 1 to 1",
                "Colour: Blue 1, Red 1",
                "Size: L 1, M 1",
            ]),
        ),
    ] {
        let answer = filters(&shop, more).await;
        assert_eq!(answer["products"], products, "{more}");
        assert_eq!(short(&answer), expected, "{more}");
    }
}

#[sqlx::test]
async fn shoppers_learn_nothing_that_is_hidden(db: PgPool) {
    let shop = open_shop(&db).await;
    let sofa = product(&shop, "Sofa", json!({"material": "wood", "width": "5"})).await;
    let draft = product(&shop, "Draft", json!({"material": "steel"})).await;
    let json = json!({"id": draft.to_string(), "version": "2", "state": "draft"});
    shop.run::<SetProductState>(json).await.unwrap();
    let home = category(&shop, "Home", None, &[sofa]).await;
    let mut indexer = ready(&shop).await;
    let expected = ["material: wood 1", "width: 1 from 5 to 5"];
    assert_eq!(short(&filters(&shop, "").await), expected);
    // At once, before the index knows it.
    let json = json!({"id": "1", "version": "1", "public": false});
    shop.run::<EditAttribute>(json).await.unwrap();
    let json = json!({"id": "3", "version": "1", "public": false});
    shop.run::<EditAttribute>(json).await.unwrap();
    assert_eq!(short(&filters(&shop, "").await), [""; 0]);
    // An archived one that is public.
    let json = json!({"id": "1", "version": "2", "public": true, "archived": true});
    shop.run::<EditAttribute>(json).await.unwrap();
    assert_eq!(short(&filters(&shop, "").await), [""; 0]);
    let more = "&attributes=material:wood";
    let (status, private) = shop.get(None, &format!("{FILTERS}{more}")).await;
    assert_eq!(status, 422);
    assert_eq!(private["problems"][0]["code"], "unknown");

    let json = json!({"id": home.to_string(), "version": "1", "visible": false});
    shop.run::<EditCategory>(json).await.unwrap();
    work(&mut indexer).await;
    let answer = filters(&shop, &format!("&category={home}")).await;
    assert_eq!(
        answer,
        json!({"price": null, "products": 0, "attributes": [], "options": []})
    );

    let json = json!({"channel": "web", "version": "1", "open": false});
    shop.run::<EditChannel>(json).await.unwrap();
    let (status, closed) = shop.get(None, FILTERS).await;
    let (other, missing) = shop.get(None, "/search/filters?channel=99").await;
    assert_eq!((status, other), (404, 404));
    assert_eq!(closed["detail"], missing["detail"]);
}

#[sqlx::test]
async fn a_number_is_that_of_the_list(db: PgPool) {
    let shop = open_shop(&db).await;
    shirt(&shop, "A", "wood", &[("M", "Red"), ("L", "a\\b: 1,5;")]).await;
    shirt(&shop, "B", "leather", &[("M", "Blue"), ("L", "Red")]).await;
    shirt(&shop, "C", "leather", &[("L", "blue")]).await;
    ready(&shop).await;
    let escape = |text: &str| {
        let special = |letter| matches!(letter, '\\' | ';' | ':' | ',');
        let letters = text.chars();
        letters.fold(String::new(), |all, letter| match special(letter) {
            true => format!("{all}\\{letter}"),
            false => format!("{all}{letter}"),
        })
    };
    let mut tried = 0;
    for part in filters(&shop, "").await["options"].as_array().unwrap() {
        let name = part["option"].as_str().unwrap();
        for value in part["values"].as_array().unwrap() {
            let filter = format!(
                "{}:{}",
                escape(name),
                escape(value["value"].as_str().unwrap())
            );
            let address = format!("/search/products?channel=web&options={}", encode(&filter));
            let (status, list) = shop.get(None, &address).await;
            assert_eq!(status, 200, "{filter}: {list}");
            let length = list["items"].as_array().unwrap().len();
            assert_eq!(value["products"], length, "{filter}");
            tried += 1;
        }
    }
    // `Blue` and `blue` are the same.
    assert_eq!(tried, 5);
}

// The rest

#[sqlx::test]
async fn names_are_in_the_language_of_the_shopper(db: PgPool) {
    let shop = open_shop(&db).await;
    for code in ["en", "fr"] {
        let json = json!({"code": code, "name": code});
        shop.run::<AddLanguage>(json).await.unwrap();
    }
    shirt(&shop, "A", "leather", &[("M", "Red")]).await;
    product(&shop, "B", json!({"material": "wood", "foldable": true})).await;
    let json =
        json!({"id": "1", "language": "fr", "name": "Matière", "choices": {"leather": "Cuir"}});
    shop.run::<TranslateAttribute>(json).await.unwrap();
    let words = json!([{"option": "colour", "text": "Couleur"},
        {"option": "Colour", "value": "RED", "text": "Rouge"}]);
    let json = json!({"language": "fr", "words": words});
    shop.run::<TranslateWords>(json).await.unwrap();
    ready(&shop).await;
    let french = filters(&shop, "&language=fr").await;
    let expected = json!([
        {"code": "material", "name": "Matière", "kind": "choice", "unit": null, "values": [
            {"value": "leather", "name": "Cuir", "products": 1},
            {"value": "wood", "name": "Wood", "products": 1}]},
        {"code": "foldable", "name": "foldable", "kind": "yes_no", "unit": null, "values": [
            {"value": "true", "name": null, "products": 1}]},
        {"code": "weight", "name": "weight", "kind": "number", "unit": null, "products": 1,
            "from": "1", "to": "1"},
    ]);
    assert_eq!(french["attributes"], expected);
    let expected = json!([
        {"option": "Colour", "name": "Couleur", "more": false,
            "values": [{"value": "Red", "name": "Rouge", "products": 1}]},
        {"option": "Size", "name": "Size", "more": false,
            "values": [{"value": "M", "name": "M", "products": 1}]},
    ]);
    assert_eq!(french["options"], expected);
    let main = filters(&shop, "").await;
    assert_eq!(main, filters(&shop, "&language=en").await);
    assert_eq!(main["attributes"][0]["values"][0]["name"], "Leather");
    assert_eq!(main["options"][0]["name"], "Colour");
}

#[sqlx::test]
async fn variants_have_attributes_of_all_kinds(db: PgPool) {
    let shop = open_shop(&db).await;
    let choices = json!([{"code": "new", "name": "New"}, {"code": "used", "name": "Used"}]);
    for json in [
        json!({"code": "tested_on", "name": "Tested", "owner": "variant", "kind": "date", "public": true}),
        json!({"code": "state", "name": "State", "owner": "variant", "kind": "choice", "public": true,
            "choices": choices}),
        json!({"code": "depth", "name": "Depth", "owner": "variant", "kind": "number", "unit": "cm",
            "public": true}),
    ] {
        shop.run::<AddAttribute>(json).await.unwrap();
    }
    let variant = |sku: &str, date: &str, state: &str, depth: &str| {
        json!({"sku": sku, "values": {"Size": sku},
            "attributes": {"tested_on": date, "state": state, "depth": depth}})
    };
    let json = json!({
        "name": "A", "options": [{"name": "Size", "values": ["S", "M"]}],
        "variants": [variant("S", "2026-03-01", "used", "9.5"), variant("M", "2025-03-01", "new", "10")],
    });
    active(&shop, json).await;
    let mut indexer = ready(&shop).await;
    let answer = filters(&shop, "").await;
    let dates = "tested_on: 1 from 2025-03-01 to 2026-03-01";
    let expected = [
        dates,
        "state: new 1, used 1",
        "depth: 1 from 9.5 to 10",
        "Size: M 1, S 1",
    ];
    assert_eq!(short(&answer), expected);
    assert_eq!(answer["attributes"][2]["unit"], "cm");
    let json =
        json!({"name": "B", "variants": [{"sku": "B", "attributes": {"tested_on": "2024-01-01"}}]});
    active(&shop, json).await;
    work(&mut indexer).await;
    let both = "tested_on: 2 from 2024-01-01 to 2026-03-01";
    assert_eq!(short(&filters(&shop, "").await)[0], both);
    let answer = filters(&shop, "&attributes=state:used;tested_on:2026-01-01..").await;
    let dates = "tested_on: 1 from 2026-03-01 to 2026-03-01";
    let expected = [
        dates,
        "state: used 1",
        "depth: 1 from 9.5 to 9.5",
        "Size: S 1",
    ];
    assert_eq!(short(&answer), expected);
}

#[sqlx::test]
async fn words_and_categories_limit_what_is_counted(db: PgPool) {
    let shop = open_shop(&db).await;
    let red = product(&shop, "Red sofa", json!({"material": "wood"})).await;
    product(&shop, "Blue sofa", json!({"material": "steel"})).await;
    let home = category(&shop, "Home", None, &[red]).await;
    ready(&shop).await;
    for (more, expected) in [
        ("&words=sof", vec!["material: wood 1, steel 1"]),
        ("&words=blue%20sofa", vec!["material: steel 1"]),
        (&format!("&category={home}"), vec!["material: wood 1"]),
        (&format!("&category={home}&words=blue"), vec![]),
        ("&words=--", vec![]),
        ("&words=", vec!["material: wood 1, steel 1"]),
    ] {
        let answer = filters(&shop, more).await;
        assert_eq!(short(&answer), expected, "{more}");
    }
    // It has no order and no pages.
    let (status, _) = shop.get(None, &format!("{FILTERS}&sort=name")).await;
    assert_eq!(status, 422);
    shop.sql("UPDATE kernel.index_state SET version = 1").await;
    let (status, _) = shop.get(None, FILTERS).await;
    assert_eq!(status, 503);
}

#[sqlx::test]
async fn an_option_shows_its_most_common_values(db: PgPool) {
    let shop = open_shop(&db).await;
    let cup = |sku: &str, names: Vec<String>| {
        let variants = names
            .iter()
            .enumerate()
            .map(|(place, name)| json!({"sku": format!("{sku}{place}"), "values": {"Name": name}}));
        json!({"name": sku, "options": [{"name": "Name", "values": names}],
            "variants": variants.collect::<Vec<_>>()})
    };
    let all = (0..99).map(|n| format!("N{n:03}")).collect();
    active(&shop, cup("A", all)).await;
    active(&shop, cup("B", vec!["N050".to_owned(), "Zoe".to_owned()])).await;
    let mut indexer = ready(&shop).await;
    let answer = filters(&shop, "").await;
    let option = &answer["options"][0];
    assert_eq!(option["values"].as_array().unwrap().len(), 100);
    assert_eq!(
        option["values"][0],
        json!({"value": "N050", "name": "N050", "products": 2})
    );
    assert_eq!(option["more"], false);
    active(
        &shop,
        cup(
            "C",
            ["Zoe", "Zo1", "Zo2", "Zo3"].map(ToOwned::to_owned).to_vec(),
        ),
    )
    .await;
    work(&mut indexer).await;
    let option = &filters(&shop, "").await["options"][0];
    assert_eq!(option["values"].as_array().unwrap().len(), 100);
    assert_eq!(option["values"][1]["value"], "Zoe");
    assert_eq!(option["more"], true);
}

#[sqlx::test]
async fn there_are_at_most_50_options(db: PgPool) {
    let shop = open_shop(&db).await;
    for (sku, option) in (0..52).map(|n| (n, n.min(50))) {
        let name = format!("O{option:02}");
        let json = json!({"name": name, "options": [{"name": name, "values": ["x"]}],
            "variants": [{"sku": format!("X{sku}"), "values": {&name: "x"}}]});
        active(&shop, json).await;
    }
    ready(&shop).await;
    let options = filters(&shop, "").await["options"].take();
    let options = options.as_array().unwrap();
    assert_eq!(options.len(), 50);
    // The most common one is there, although its name comes last.
    assert_eq!(options[0]["option"], "O50");
    assert_eq!(options[49]["option"], "O48");
}
