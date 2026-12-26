//! Lists of products for shoppers. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{
    AddAttribute, AddCategory, AddChannel, AddLanguage, AddMarket, CreateProduct, EditAttribute,
    EditCategory, EditChannel, EditMarket, PRODUCT_IMAGE, PlaceProducts, SetImages, SetOffers,
    SetProductState, SetSpecialValues,
};
use ecomminux_kernel::index::Indexer;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, TEST, encode, shop, work};

const LIST: &str = "/search/products?channel=1";

/// An open market with an open channel, and attributes of all kinds. `margin` is private.
async fn open_shop(db: &PgPool) -> Shop {
    let shop = shop(db).await;
    let market = json!({"code": "eu", "name": "EU", "currency": "EUR", "countries": ["FR"],
        "open": true});
    shop.run::<AddMarket>(market).await.unwrap();
    let channel = json!({"market": "1", "code": "web", "name": "Web", "open": true});
    shop.run::<AddChannel>(channel).await.unwrap();
    let choices = json!([{"code": "leather", "name": "Leather"}, {"code": "wood", "name": "Wood"},
        {"code": "steel", "name": "Steel"}]);
    for (code, owner, kind, public) in [
        ("material", "product", "choice", true),
        ("rooms", "product", "choices", true),
        ("width", "product", "number", true),
        ("made_on", "product", "date", true),
        ("foldable", "product", "yes_no", true),
        ("care", "product", "text", true),
        ("margin", "product", "number", false),
        ("weight", "variant", "number", true),
    ] {
        let mut json = json!({"code": code, "name": code, "owner": owner, "kind": kind,
            "public": public});
        if kind.starts_with("choice") {
            json["choices"] = choices.clone();
        }
        shop.run::<AddAttribute>(json).await.unwrap();
    }
    shop
}

/// An active product with one variant.
async fn product(shop: &Shop, name: &str, attributes: Value) -> i64 {
    let sku = name.replace(' ', "-").to_uppercase();
    let json = json!({"name": name, "attributes": attributes, "variants": [{"sku": sku}]});
    active(shop, json).await
}

async fn active(shop: &Shop, json: Value) -> i64 {
    let id = shop.run::<CreateProduct>(json).await.unwrap().id;
    let json = json!({"id": id.to_string(), "version": "1", "state": "active"});
    shop.run::<SetProductState>(json).await.unwrap();
    id
}

async fn category(shop: &Shop, name: &str, parent: Option<i64>, products: &[i64]) -> i64 {
    let parent = parent.map(|id| id.to_string());
    let json = json!({"name": name, "parent": parent, "visible": true});
    let id = shop.run::<AddCategory>(json).await.unwrap().id;
    let products: Vec<_> = products.iter().map(ToString::to_string).collect();
    if !products.is_empty() {
        let json = json!({"id": id.to_string(), "put": products});
        shop.run::<PlaceProducts>(json).await.unwrap();
    }
    id
}

async fn ready(shop: &Shop) -> Box<Indexer> {
    let mut indexer = shop.indexer().await;
    work(&mut indexer).await;
    indexer
}

/// The names that a visitor gets. `more` is the rest of the address.
async fn names(shop: &Shop, more: &str) -> Vec<String> {
    let (status, answer) = shop.get(None, &format!("{LIST}{more}")).await;
    assert_eq!(status, 200, "{more}: {answer}");
    let items = answer["items"].as_array().unwrap().iter();
    items
        .map(|item| item["name"].as_str().unwrap().to_owned())
        .collect()
}

/// The fields and codes of the mistakes.
async fn mistakes(shop: &Shop, more: &str) -> Vec<(String, String)> {
    let (status, answer) = shop.get(None, &format!("{LIST}{more}")).await;
    assert_eq!(status, 422, "{more}: {answer}");
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let problems = answer["problems"].as_array().unwrap().iter();
    problems
        .map(|problem| (text(&problem["field"]), text(&problem["code"])))
        .collect()
}

fn mistake(field: &str, code: &str) -> Vec<(String, String)> {
    vec![(field.to_owned(), code.to_owned())]
}

// The clear rules. They were written before the code.

#[sqlx::test]
async fn a_closed_channel_does_not_exist_for_shoppers(db: PgPool) {
    let shop = open_shop(&db).await;
    product(&shop, "Sofa", json!({})).await;
    let mut indexer = ready(&shop).await;
    assert_eq!(names(&shop, "").await, ["Sofa"]);
    let (status, unknown) = shop.get(None, "/search/products?channel=99").await;
    assert_eq!((status, &unknown["code"]), (404, &json!("not_found")));
    let same = |mut answer: Value| {
        answer["request_id"] = unknown["request_id"].clone();
        assert_eq!(answer, unknown);
    };

    // The index does not know it yet.
    let edit = |version: &str, open: bool| json!({"id": "1", "version": version, "open": open});
    shop.run::<EditChannel>(edit("1", false)).await.unwrap();
    same(shop.get(None, LIST).await.1);
    // Also not for staff, because it is the same request for all.
    let key = shop.app("catalog.view").await;
    same(shop.get(Some(&key), LIST).await.1);
    shop.run::<EditChannel>(edit("2", true)).await.unwrap();
    assert_eq!(names(&shop, "").await, ["Sofa"]);
    shop.run::<EditMarket>(edit("1", false)).await.unwrap();
    same(shop.get(None, LIST).await.1);
    work(&mut indexer).await;
    same(shop.get(None, LIST).await.1);
    shop.run::<EditMarket>(edit("2", true)).await.unwrap();
    assert_eq!(names(&shop, "").await, ["Sofa"]);
}

#[sqlx::test]
async fn a_private_attribute_does_not_exist_for_shoppers(db: PgPool) {
    let shop = open_shop(&db).await;
    let values = json!({"margin": "40", "width": "200"});
    product(&shop, "Sofa", values).await;
    let mut indexer = ready(&shop).await;
    let ask = async |code: &str| {
        let address = format!("{LIST}&attributes={code}:40");
        let (status, mut answer) = shop.get(None, &address).await;
        answer["request_id"] = json!(null);
        (status, answer.to_string().replace(code, "CODE"))
    };
    let unknown = ask("nothing").await;
    assert_eq!(unknown.0, 422);
    assert_eq!(ask("margin").await, unknown);
    assert_eq!(names(&shop, "&attributes=width:200").await, ["Sofa"]);

    // The index does not know it yet.
    let id = "SELECT id FROM catalog.attribute WHERE code = 'width'";
    let id = shop.number(id).await.to_string();
    let edit = json!({"id": id, "version": "1", "public": false});
    shop.run::<EditAttribute>(edit).await.unwrap();
    assert_eq!(ask("width").await, unknown);
    let edit = json!({"id": id, "version": "2", "public": true, "archived": true});
    shop.run::<EditAttribute>(edit).await.unwrap();
    assert_eq!(ask("width").await, unknown);
    work(&mut indexer).await;
    assert_eq!(ask("width").await, unknown);
}

#[sqlx::test]
async fn only_products_that_the_channel_sells_are_there(db: PgPool) {
    let shop = open_shop(&db).await;
    product(&shop, "Sofa", json!({})).await;
    let other = product(&shop, "Lamp", json!({})).await;
    let draft = json!({"name": "Draft", "variants": [{"sku": "DRAFT"}]});
    shop.run::<CreateProduct>(draft).await.unwrap();
    let old = product(&shop, "Old", json!({})).await;
    let archive = json!({"id": old.to_string(), "version": "2", "state": "archived"});
    shop.run::<SetProductState>(archive).await.unwrap();
    let no = json!({"channel": "1", "products": [other.to_string()], "offered": "no"});
    shop.run::<SetOffers>(no).await.unwrap();
    ready(&shop).await;
    assert_eq!(names(&shop, "").await, ["Sofa"]);
    for word in ["lamp", "draft", "old"] {
        let none: [&str; 0] = [];
        assert_eq!(names(&shop, &format!("&words={word}")).await, none);
    }
}

#[sqlx::test]
async fn a_hidden_category_has_no_products(db: PgPool) {
    let shop = open_shop(&db).await;
    let sofa = product(&shop, "Sofa", json!({})).await;
    let home = category(&shop, "Home", None, &[]).await;
    let sofas = category(&shop, "Sofas", Some(home), &[sofa]).await;
    let mut indexer = ready(&shop).await;
    let none: [&str; 0] = [];
    for id in [home, sofas] {
        assert_eq!(names(&shop, &format!("&category={id}")).await, ["Sofa"]);
    }
    let hide = json!({"id": home.to_string(), "version": "1", "visible": false});
    shop.run::<EditCategory>(hide).await.unwrap();
    work(&mut indexer).await;
    for id in [home, sofas, 99] {
        assert_eq!(names(&shop, &format!("&category={id}")).await, none);
    }
}

#[sqlx::test]
async fn one_variant_must_have_everything(db: PgPool) {
    let shop = open_shop(&db).await;
    let shirt = json!({
        "name": "Shirt",
        "options": [{"name": "Size", "values": ["M", "L"]}, {"name": "Colour", "values": ["Red", "Blue"]}],
        "variants": [
            {"sku": "M-BLUE", "values": {"Size": "M", "Colour": "Blue"}, "attributes": {"weight": "1"}},
            {"sku": "L-RED", "values": {"Size": "L", "Colour": "Red"}, "attributes": {"weight": "2"}},
        ],
    });
    active(&shop, shirt).await;
    ready(&shop).await;
    for (more, is_there) in [
        ("&options=Size:M", true),
        ("&options=Colour:Red", true),
        ("&options=Size:M;Colour:Red", false),
        ("&options=Size:M,L;Colour:Red", true),
        ("&options=Size:L;Colour:Red&attributes=weight:2", true),
        ("&options=Size:M&attributes=weight:2", false),
        ("&options=Size:M&attributes=weight:..1", true),
    ] {
        let found = names(&shop, more).await;
        assert_eq!(!found.is_empty(), is_there, "{more}");
    }
}

// Story 1

#[sqlx::test]
async fn a_visitor_gets_names_and_images(db: PgPool) {
    let shop = open_shop(&db).await;
    for code in ["en", "fr"] {
        let language = json!({"code": code, "name": code});
        shop.run::<AddLanguage>(language).await.unwrap();
    }
    let sofa = product(&shop, "Sofa", json!({"margin": "40"})).await;
    let french = json!({"id": sofa.to_string(), "language": "fr", "name": "Canapé"});
    shop.run::<SetSpecialValues>(french).await.unwrap();
    let lamp = product(&shop, "Lamp", json!({})).await;
    let files = [photo(&shop).await, photo(&shop).await];
    let images = json!({"id": sofa.to_string(), "version": "1", "images": [
        {"file": files[1].to_string(), "text": "A sofa", "translations": {"fr": "Un canapé"}},
        {"file": files[0].to_string()},
    ]});
    shop.run::<SetImages>(images).await.unwrap();
    ready(&shop).await;

    let key = format!("SELECT key FROM kernel.file WHERE id = {}", files[1]);
    let address = format!("/files/{}", shop.texts(&key).await[0]);
    let image = |text: &str| json!({"address": address, "width": 800, "height": 600, "copies": [], "text": text});
    let expected = |name: &str, text: &str| {
        json!({"items": [
            {"id": lamp.to_string(), "name": "Lamp", "image": null},
            {"id": sofa.to_string(), "name": name, "image": image(text)},
        ], "next": null})
    };
    for (more, name, text) in [
        ("", "Sofa", "A sofa"),
        ("&language=en", "Sofa", "A sofa"),
        ("&language=fr", "Canapé", "Un canapé"),
        ("&language=FR", "Canapé", "Un canapé"),
    ] {
        let answer = shop.get(None, &format!("{LIST}{more}")).await;
        assert_eq!(answer, (200, expected(name, text)), "{more}");
    }
    let wrong = mistake("language", "unknown");
    assert_eq!(mistakes(&shop, "&language=de").await, wrong);
    assert_eq!(mistakes(&shop, "&language=").await, wrong);
}

/// The ID of a new file.
async fn photo(shop: &Shop) -> i64 {
    let (db, kind) = (&shop.database, &PRODUCT_IMAGE);
    let file = db.begin_file(&TEST, kind, "a.jpg").await.unwrap();
    let done = db.finish_file(&TEST, file.id, "image/jpeg", 9, &[7; 32], Some((800, 600)));
    done.await.unwrap().id
}

#[sqlx::test]
async fn words_find_the_beginning_of_words(db: PgPool) {
    let shop = open_shop(&db).await;
    let red = json!({"name": "Canapé d'angle ROUGE", "variants": [{"sku": "SOFA-RED.2"}]});
    active(&shop, red).await;
    let two = json!({
        "name": "Đèn bàn Straße", "options": [{"name": "Size", "values": ["S", "M"]}],
        "variants": [{"sku": "LAMP-1", "values": {"Size": "S"}}, {"sku": "X9", "values": {"Size": "M"}}],
    });
    active(&shop, two).await;
    product(&shop, "диван 100% 家具", json!({})).await;
    ready(&shop).await;
    for (words, found) in [
        ("canape", "Can"),
        ("CANAPÉ rouge", "Can"),
        ("rouge can", "Can"),
        ("angl", "Can"),
        ("d'angle", "Can"),
        ("cana  -- roug!", "Can"),
        // The same letters, written with a separate accent.
        ("canape\u{301}", "Can"),
        ("sofa-red.2", "Can"),
        ("red", "Can"),
        ("den ban", "Đèn"),
        ("đèn", "Đèn"),
        ("strasse", "Đèn"),
        ("x9 lamp-1", "Đèn"),
        ("ДИВАН", "див"),
        ("家", "див"),
        ("100", "див"),
        ("100%", "див"),
        ("anape", ""),
        ("canape blue", ""),
        ("canape den", ""),
        ("具", ""),
        ("--", ""),
        ("%", ""),
        ("can:* | den", ""),
        ("' & '", ""),
    ] {
        let more = format!("&words={}", encode(words));
        let list = names(&shop, &more).await;
        match found {
            "" => assert!(list.is_empty(), "{words}: {list:?}"),
            start => {
                assert_eq!(list.len(), 1, "{words}: {list:?}");
                assert!(list[0].starts_with(start), "{words}: {list:?}");
            }
        }
    }
    for empty in ["", "%20%20"] {
        let list = names(&shop, &format!("&words={empty}")).await;
        assert_eq!(list.len(), 3, "{empty}");
    }
    assert_eq!(
        mistakes(&shop, &format!("&words={}", "a".repeat(101))).await,
        mistake("words", "too_long")
    );
    // Only the first ten count.
    let many = "canape%20".repeat(10) + "nothing";
    assert_eq!(names(&shop, &format!("&words={many}")).await.len(), 1);
}

#[sqlx::test]
async fn a_very_long_word_stops_nothing(db: PgPool) {
    let shop = open_shop(&db).await;
    // This character has 6 letters in its compatible form, and no space between them.
    let long = "\u{3316}".repeat(255);
    product(&shop, "Sofa", json!({})).await;
    let json = json!({"name": long, "variants": [{"sku": "LONG"}]});
    active(&shop, json).await;
    ready(&shop).await;
    let name = &names(&shop, "&words=long").await[0];
    assert_eq!(name, &long);
    let words = encode(&"\u{3316}".repeat(100));
    assert_eq!(names(&shop, &format!("&words={words}")).await.len(), 1);
    assert_eq!(names(&shop, "&sort=name").await.len(), 2);
}

// Story 2

#[sqlx::test]
async fn filters_of_all_kinds(db: PgPool) {
    let shop = open_shop(&db).await;
    let values = json!({"material": "leather", "rooms": ["wood", "steel"], "width": "99.5",
        "made_on": "2026-01-31", "foldable": true, "care": "Wash"});
    product(&shop, "A", values).await;
    let values = json!({"material": "wood", "rooms": ["leather"], "width": "-10",
        "made_on": "2025-12-01", "foldable": false});
    product(&shop, "B", values).await;
    product(&shop, "C", json!({"width": "1000"})).await;
    let bottle = json!({
        "name": "D", "options": [{"name": "Size: big; or not", "values": ["1,5 l", "a\\b"]}],
        "variants": [{"sku": "D1", "values": {"Size: big; or not": "1,5 l"}},
            {"sku": "D2", "values": {"Size: big; or not": "a\\b"}}],
    });
    active(&shop, bottle).await;
    ready(&shop).await;
    for (more, found) in [
        ("&attributes=material:leather", "A"),
        ("&attributes=material:leather,wood", "BA"),
        ("&attributes=material:leather,nothing", "A"),
        ("&attributes=material:nothing", ""),
        ("&attributes=rooms:steel", "A"),
        ("&attributes=rooms:leather,steel", "BA"),
        ("&attributes=rooms:wood;material:wood", ""),
        ("&attributes=foldable:true", "A"),
        ("&attributes=foldable:false", "B"),
        ("&attributes=foldable:false,true", "BA"),
        ("&attributes=width:99.5", "A"),
        ("&attributes=width:99.50", "A"),
        ("&attributes=width:99.5..", "CA"),
        ("&attributes=width:..99.5", "BA"),
        ("&attributes=width:-10..0", "B"),
        ("&attributes=width:-9.9..99.4", ""),
        ("&attributes=width:..", "CBA"),
        ("&attributes=width:-10,1000", "CB"),
        ("&attributes=width:..0,500..", "CB"),
        ("&attributes=made_on:2026-01-31", "A"),
        ("&attributes=made_on:2026-01-01..2026-01-31", "A"),
        ("&attributes=made_on:..2026-01-30", "B"),
        (
            "&attributes=material:leather,wood;width:0..;foldable:true",
            "A",
        ),
        ("&attributes=", "DCBA"),
        ("&options=", "DCBA"),
        (r"&options=Size\: big\; or not:1\,5 l", "D"),
        (r"&options=size\: BIG\; or not:1\,5 L", "D"),
        (r"&options=Size\: big\; or not:a\\b", "D"),
        (r"&options=Size\: big\; or not:1,5 l", ""),
        // An attribute is not an option.
        ("&options=material:leather", ""),
        ("&options=nothing:x", ""),
    ] {
        let list = names(&shop, &encode_values(more)).await.concat();
        assert_eq!(list, found, "{more}");
    }
}

/// Encodes everything after the first `=`.
fn encode_values(more: &str) -> String {
    let (name, value) = more.split_once('=').unwrap();
    format!("{name}={}", encode(value))
}

#[sqlx::test]
async fn mistakes_are_explained(db: PgPool) {
    let shop = open_shop(&db).await;
    ready(&shop).await;
    let many = format!("&attributes={}", ["width:1"; 11].join(";"));
    let long = format!("&attributes=width:{}", ["1"; 51].join(","));
    for (more, field, code) in [
        ("&attributes=nothing:1", "attributes.nothing", "unknown"),
        ("&attributes=care:Wash", "attributes.care", "invalid"),
        ("&attributes=width:wide", "attributes.width", "invalid"),
        ("&attributes=width:1..2..3", "attributes.width", "invalid"),
        ("&attributes=width:1e3", "attributes.width", "invalid"),
        ("&attributes=width:", "attributes.width", "invalid"),
        ("&attributes=width:NaN", "attributes.width", "invalid"),
        (
            "&attributes=made_on:2026-02-30",
            "attributes.made_on",
            "invalid",
        ),
        ("&attributes=foldable:yes", "attributes.foldable", "invalid"),
        ("&attributes=width", "attributes", "invalid"),
        ("&attributes=width:1;", "attributes", "invalid"),
        (r"&attributes=width:1\", "attributes", "invalid"),
        ("&attributes=:1", "attributes", "invalid"),
        (
            "&attributes=width:1;width:2",
            "attributes.width",
            "repeated",
        ),
        ("&options=Size:M;size:L", "options.size", "repeated"),
        ("&options=Size:", "options.Size", "invalid"),
        (&many, "attributes", "too_many"),
        (&long, "attributes.width", "too_many"),
        ("&sort=price", "sort", "invalid"),
        ("&sort=place", "sort", "invalid"),
        ("&category=x", "category", "invalid"),
        ("&colour=red", "colour", "unknown_field"),
    ] {
        let more = encode_values(more);
        assert_eq!(mistakes(&shop, &more).await, mistake(field, code), "{more}");
    }
    let (status, answer) = shop.get(None, "/search/products").await;
    assert_eq!(
        (status, &answer["problems"][0]["field"]),
        (422, &json!("channel"))
    );
}

// Story 3

#[sqlx::test]
async fn orders_and_pages(db: PgPool) {
    let shop = open_shop(&db).await;
    let mut ids = Vec::new();
    for name in [
        "Émile", "zoo", "Bar", "éclair", "Ábaco", "bar", "Zoo", "foo", "Apfel",
    ] {
        let json = json!({"name": name, "variants": [{"sku": format!("S{}", ids.len())}]});
        ids.push(active(&shop, json).await);
    }
    let (own, inside) = ids.split_at(5);
    let own: Vec<_> = own.iter().rev().copied().collect();
    let home = category(&shop, "Home", None, &own).await;
    category(&shop, "Inside", Some(home), inside).await;
    ready(&shop).await;
    let by_name = [
        "Ábaco", "Apfel", "Bar", "bar", "éclair", "Émile", "foo", "zoo", "Zoo",
    ];
    let newest = [
        "Apfel", "foo", "Zoo", "bar", "Ábaco", "éclair", "Bar", "zoo", "Émile",
    ];
    let place = [
        "Ábaco", "éclair", "Bar", "zoo", "Émile", "bar", "Zoo", "foo", "Apfel",
    ];
    for (more, expected) in [
        ("", newest),
        ("&sort=newest", newest),
        ("&sort=name", by_name),
        (&format!("&category={home}"), place),
        (&format!("&category={home}&sort=place"), place),
        (&format!("&category={home}&sort=name"), by_name),
        (&format!("&category={home}&sort=newest"), newest),
    ] {
        assert_eq!(names(&shop, more).await, expected, "{more}");
        for limit in [1, 2, 4, 9] {
            let mut list = Vec::new();
            let mut after = String::new();
            let mut pages = 0;
            loop {
                let address = format!("{LIST}{more}&limit={limit}{after}");
                let (status, answer) = shop.get(None, &address).await;
                assert_eq!(status, 200, "{address}: {answer}");
                for item in answer["items"].as_array().unwrap() {
                    list.push(item["name"].as_str().unwrap().to_owned());
                }
                pages += 1;
                let Some(next) = answer["next"].as_str() else {
                    break;
                };
                after = format!("&after={next}");
            }
            assert_eq!(list, expected, "{more} {limit}");
            assert_eq!(pages, 9_usize.div_ceil(limit), "{more} {limit}");
        }
    }
}

#[sqlx::test]
async fn pages_go_on_while_products_change(db: PgPool) {
    let shop = open_shop(&db).await;
    let mut ids = Vec::new();
    for n in 0..8 {
        ids.push(product(&shop, &format!("P{n}"), json!({})).await);
    }
    let home = category(&shop, "Home", None, &ids).await;
    let mut indexer = ready(&shop).await;
    for (more, step) in [
        ("&sort=name".to_owned(), 1),
        ("&sort=newest".to_owned(), -1),
        (format!("&category={home}"), 1),
    ] {
        let first = shop.get(None, &format!("{LIST}{more}&limit=3")).await.1;
        // The last one of the page disappears, and another one comes before it.
        let last = first["items"][2]["id"].as_str().unwrap().to_owned();
        let sql = format!("SELECT version::text FROM catalog.product WHERE id = {last}");
        let version = shop.texts(&sql).await.remove(0);
        let state =
            |version: &str, state: &str| json!({"id": last, "version": version, "state": state});
        shop.run::<SetProductState>(state(&version, "draft"))
            .await
            .unwrap();
        work(&mut indexer).await;
        let next = first["next"].as_str().unwrap();
        let rest = names(&shop, &format!("{more}&after={next}")).await;
        let expected: Vec<_> = if step == 1 {
            (3..8).map(|n| format!("P{n}")).collect()
        } else {
            (0..5).rev().map(|n| format!("P{n}")).collect()
        };
        assert_eq!(rest, expected, "{more}");
        let version = shop.texts(&sql).await.remove(0);
        shop.run::<SetProductState>(state(&version, "active"))
            .await
            .unwrap();
        work(&mut indexer).await;
    }
    // The place belongs to the same request.
    let first = shop.get(None, &format!("{LIST}&limit=3")).await.1;
    let next = first["next"].as_str().unwrap();
    let other = format!("&sort=name&after={next}");
    assert_eq!(mistakes(&shop, &other).await, mistake("after", "invalid"));
    // Its start is no secret, so anybody can write the rest.
    let more = format!("&category={home}&limit=3");
    let first = shop.get(None, &format!("{LIST}{more}")).await.1;
    let start = &first["next"].as_str().unwrap()[..16];
    for forged in ["1 sofa", "1 ", "1 9223372036854775808", "1 1.5", "sofa", ""] {
        let forged: String = forged.bytes().map(|byte| format!("{byte:02x}")).collect();
        let forged = format!("{more}&after={start}{forged}");
        assert_eq!(mistakes(&shop, &forged).await, mistake("after", "invalid"));
    }
}

// After an update

#[sqlx::test]
async fn an_older_index_is_not_searched(db: PgPool) {
    let shop = open_shop(&db).await;
    let (status, _) = shop.get(None, LIST).await;
    assert_eq!(status, 503);
    product(&shop, "Sofa", json!({})).await;
    ready(&shop).await;
    assert_eq!(names(&shop, "").await, ["Sofa"]);
    shop.sql("UPDATE kernel.index_state SET version = 1").await;
    let (status, _) = shop.get(None, LIST).await;
    assert_eq!(status, 503);
    // Staff can still see what it has.
    let key = shop.app("catalog.view").await;
    let (status, _) = shop.get(Some(&key), "/search/products/1").await;
    assert_eq!(status, 200);
}
