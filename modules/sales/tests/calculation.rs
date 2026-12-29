//! A past order is calculated again from its own facts. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;

use catalog::api::{AddCategory, PlaceProducts};
use ecomminux_kernel::Module;
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::money::{Amount, Rate as Percent, UnitPrice};
use ecomminux_kernel::service::Replacement;
use pricing::api::{AddPriceList, Calculated, PriceContext, SetListPrices, UNIT_PRICE};
use promotion::api::AddPromotion;
use sales::api::calculate_again;
use serde_json::{Value, json};
use shipping::api::{
    Answering as RatesAnswer, Parcel, RATES, Rate, Rates, SetWeights, ShippingRates,
};
use sqlx::postgres::PgPool;
use support::{ANNA, Shop, body, euro, place, read_own, shop, shop_with, viewer, with};
use tax::api::{
    Answering as TaxAnswer, CALCULATION, Part, SetProductTaxClass, TaxCalculation, Taxable, Taxed,
};

/// Everything that the calculation of a cart reads. Nothing of it is left.
const FORGET: &str = "TRUNCATE pricing.base_price, pricing.price_list, promotion.promotion, shipping.method, shipping.weight,
     tax.country, tax.market, tax.product CASCADE";

async fn sql(shop: &Shop, sql: &'static str) {
    sqlx::raw_sql(sql).execute(&shop.db).await.unwrap();
}

/// Orders the cart of Anna, whatever it costs.
async fn order(shop: &Shop) -> String {
    let totals = shop.read(ANNA).await;
    assert_eq!(totals["missing"], json!([]), "{totals}");
    let total = totals["total"]["amount"].as_str().unwrap();
    let (status, answer) = place(shop, ANNA, body(total)).await;
    assert_eq!(status, 200, "{answer}");
    answer["number"].as_str().unwrap().to_owned()
}

async fn again(shop: &Shop, key: &str, id: i64) -> (u16, Value) {
    let who = Some(("Authorization", key));
    let address = format!("admin/sales/orders/{id}/calculation");
    shop.request(who, "GET", &address, None, &Value::Null).await
}

/// The new result has the amounts of the order.
async fn is_the_same(shop: &Shop, key: &str, id: i64) -> Value {
    let (status, answer) = again(shop, key, id).await;
    assert_eq!((status, &answer["same"]), (200, &json!(true)), "{answer}");
    assert_eq!(answer["differences"], json!([]));
    let who = Some(("Authorization", key));
    let address = format!("admin/sales/orders/{id}");
    let (_, order) = shop.request(who, "GET", &address, None, &Value::Null).await;
    for part in [
        "goods",
        "discount",
        "shipping",
        "tax",
        "total",
        "taxes",
        "prices_include_tax",
    ] {
        assert_eq!(answer["result"][part], order[part], "{part}");
    }
    answer
}

/// Books in a sale, shirts with a free piece, a gift card, two codes, a limit, weights, and two tax classes.
async fn with_everything(shop: &Shop) {
    let shirt = shop.sold("SHIRT", "19.99", json!({})).await;
    let book = shop.sold("BOOK", "12.50", json!({})).await;
    let card = shop
        .sold("CARD", "7.77", json!({"delivery": "gift_card"}))
        .await;
    let books = json!({"products": ["2"], "class": "books"});
    shop.run::<SetProductTaxClass>(books).await.unwrap();
    let list = json!({"market": "1", "name": "Sale", "starts_at": "2020-01-01T00:00:00Z"});
    shop.run::<AddPriceList>(list).await.unwrap();
    let prices =
        json!({"id": "1", "prices": [{"variant": book, "price": euro("9.99"), "quantity": 2}]});
    shop.run::<SetListPrices>(prices).await.unwrap();
    let weights =
        json!({"weights": [{"variant": shirt, "grams": 300}, {"variant": book, "grams": 700}]});
    shop.run::<SetWeights>(weights).await.unwrap();
    let up_to =
        json!([{"up_to": 1000, "price": euro("3")}, {"up_to": 5000, "price": euro("6.90")}]);
    shop.method(
        "post",
        "0",
        json!({"rates": up_to, "free_from": euro("500"), "not_postcodes": ["20"]}),
    )
    .await;
    let free = json!({"market": "1", "name": "One free", "buy": 2, "free": 1, "products": ["1"], "combines": true,
        "starts_at": "2020-01-01T00:00:00Z"});
    shop.run::<AddPromotion>(free).await.unwrap();
    // Two categories, and only one of them has a promotion.
    for name in ["Novels", "New"] {
        shop.run::<AddCategory>(json!({"name": name}))
            .await
            .unwrap();
    }
    for category in ["1", "2"] {
        let place = json!({"id": category, "put": ["2"]});
        shop.run::<PlaceProducts>(place).await.unwrap();
    }
    let novels = json!({"market": "1", "name": "Novels", "percent": "2", "categories": ["1"], "combines": true,
        "starts_at": "2020-01-01T00:00:00Z"});
    shop.run::<AddPromotion>(novels).await.unwrap();
    shop.promotion("Winter", "15", &["WINTER"], None).await;
    let amount = json!({"market": "1", "name": "Too much", "amount": euro("5"), "minimum": euro("1000"), "combines": true,
        "starts_at": "2020-01-01T00:00:00Z"});
    shop.run::<AddPromotion>(amount).await.unwrap();
    for (variant, quantity) in [(&shirt, 4), (&book, 2), (&card, 1)] {
        shop.put_in(ANNA, variant, quantity).await;
    }
    shop.to_paris(ANNA).await;
    shop.choose(ANNA, "shipping_method", json!({"method": "post"}))
        .await;
    shop.choose(ANNA, "codes", json!({"codes": ["WINTER"]}))
        .await;
}

#[sqlx::test]
async fn the_result_is_the_same_when_everything_is_gone(db: PgPool) {
    let shop = shop(&db).await;
    with_everything(&shop).await;
    order(&shop).await;
    let key = viewer(&shop).await;
    let before = is_the_same(&shop, &key, 1).await;
    sql(&shop, FORGET).await;
    let after = is_the_same(&shop, &key, 1).await;
    assert_eq!(after, before);

    let result = &after["result"];
    // 4 shirts of 19.99, 2 books of 9.99, and the card.
    assert_eq!(result["goods"], euro("107.71"));
    assert_eq!(result["shipping"], euro("6.90"));
    assert_eq!(
        result["discounts"][0],
        json!({"name": "One free", "amount": euro("19.99")})
    );
    assert_eq!(result["discounts"][1]["name"], "Novels");
    let categories = &after["record"]["discounts"]["lines"][1]["categories"];
    assert_eq!(categories, &json!(["1"]), "only those that count");
    let facts = &after["record"];
    assert!(facts["tax"]["source"]["rates"].is_array(), "{facts}");
    assert!(facts["shipping"]["price"]["terms"].is_object(), "{facts}");
    // The facts say why.
    let record = after["record"].to_string();
    for fact in [
        "\"list\":\"1\"",
        "price_list",
        "One free",
        "Winter",
        "Too much",
        "\"up_to\":5000",
        "\"grams\":700",
        "75001",
        "\"millionths\":\"55000\"",
        "\"millionths\":\"200000\"",
        "\"class\":\"books\"",
    ] {
        assert!(record.contains(fact), "{fact}: {record}");
    }
    for person in ["ada@example.com", "Ada Example", "Long Road", "Paris"] {
        assert!(!record.contains(person), "{person}");
    }
}

/// A shop with prices without tax, and an order without shipping.
#[sqlx::test]
async fn other_kinds_of_orders(db: PgPool) {
    let shop = shop_with(&db, Vec::new(), false).await;
    let card = shop
        .sold("CARD", "7.77", json!({"delivery": "gift_card"}))
        .await;
    let shirt = shop.sold("SHIRT", "0.35", json!({})).await;
    shop.put_in(ANNA, &card, 3).await;
    shop.choose(ANNA, "address", json!({"country": "FR"})).await;
    order(&shop).await;
    // Shipping has the rates of the goods.
    sql(&shop, "UPDATE tax.market SET shipping_class = NULL").await;
    shop.put_in(ANNA, &shirt, 1).await;
    shop.put_in(ANNA, &card, 1).await;
    shop.to_paris(ANNA).await;
    order(&shop).await;
    // All goods are free, so shipping has the standard rate. Then nothing costs anything.
    shop.promotion("Free", "100", &[], None).await;
    shop.put_in(ANNA, &shirt, 2).await;
    shop.to_paris(ANNA).await;
    order(&shop).await;
    shop.put_in(ANNA, &card, 1).await;
    shop.choose(ANNA, "address", json!({"country": "FR"})).await;
    order(&shop).await;
    let key = viewer(&shop).await;
    sql(&shop, FORGET).await;
    let mut totals = Vec::new();
    for id in 1..=4 {
        let answer = is_the_same(&shop, &key, id).await;
        let shipping = answer["result"]["shipping"]["amount"]
            .as_str()
            .unwrap_or("none")
            .to_owned();
        totals.push((
            shipping,
            answer["result"]["total"]["amount"]
                .as_str()
                .unwrap()
                .to_owned(),
        ));
        assert_eq!(
            answer["record"]["shipping"].is_null(),
            answer["result"]["shipping"].is_null()
        );
    }
    let expected = [
        ("none", "27.97"),
        ("5.00", "15.74"),
        ("5.00", "6.00"),
        ("none", "0.00"),
    ];
    assert_eq!(
        totals,
        expected.map(|(shipping, total)| (shipping.to_owned(), total.to_owned()))
    );
}

/// A book: half cents in the discount and in the tax, and the only goods have another class than shipping.
async fn half_cents(shop: &Shop) {
    let book = shop.sold("BOOK", "6.01", json!({})).await;
    let books = json!({"products": ["1"], "class": "books"});
    shop.run::<SetProductTaxClass>(books).await.unwrap();
    shop.promotion("Half", "50", &[], None).await;
    shop.put_in(ANNA, &book, 1).await;
    shop.to_paris(ANNA).await;
    order(shop).await;
}

#[sqlx::test]
async fn shipping_has_another_class_than_the_goods(db: PgPool) {
    let shop = shop_with(&db, Vec::new(), false).await;
    half_cents(&shop).await;
    // Free goods, and shipping without a class: it has the standard rate.
    sql(&shop, "UPDATE tax.market SET shipping_class = NULL").await;
    shop.promotion("Free", "100", &[], None).await;
    shop.put_in(ANNA, "1", 1).await;
    shop.to_paris(ANNA).await;
    order(&shop).await;
    let key = viewer(&shop).await;
    sql(&shop, FORGET).await;
    let answer = is_the_same(&shop, &key, 1).await;
    let result = &answer["result"];
    // Half of 6.01 is 3.005. The tax of 3.00 is 0.165, and that of the shipping is 1.00.
    assert_eq!(
        (&result["discount"], &result["tax"]),
        (&euro("3.01"), &euro("1.17"))
    );
    let answer = is_the_same(&shop, &key, 2).await;
    assert_eq!(answer["result"]["total"], euro("6.00"));
}

/// The value of all shipped goods decides, and the card is not one of them.
#[sqlx::test]
async fn free_shipping_from_a_value(db: PgPool) {
    let shop = shop(&db).await;
    let card = shop
        .sold("CARD", "50", json!({"delivery": "gift_card"}))
        .await;
    let pen = shop.sold("PEN", "1", json!({})).await;
    let shirt = shop.sold("SHIRT", "30", json!({})).await;
    shop.method("gift", "4", json!({"free_from": euro("31")}))
        .await;
    for pens in [1, 0] {
        for (variant, quantity) in [(&card, 1), (&pen, pens), (&shirt, 1)] {
            if quantity > 0 {
                shop.put_in(ANNA, variant, quantity).await;
            }
        }
        shop.to_paris(ANNA).await;
        shop.choose(ANNA, "shipping_method", json!({"method": "gift"}))
            .await;
        order(&shop).await;
    }
    let key = viewer(&shop).await;
    sql(&shop, FORGET).await;
    for (id, price) in [(1, "0.00"), (2, "4.00")] {
        let answer = is_the_same(&shop, &key, id).await;
        assert_eq!(answer["result"]["shipping"], euro(price));
    }
}

/// It rounds prices, and answers for shipping and tax in its own way.
struct Company;

impl ShippingRates for Company {
    fn rates<'a>(&'a self, database: &'a Database, parcel: &'a Parcel) -> RatesAnswer<'a> {
        Box::pin(async move {
            // A method of the shop, but with another price.
            let mut rates: Rates = shipping::api::OwnRates.rates(database, parcel).await?;
            for rate in &mut rates.methods {
                rate.price = Amount::from_minor(777, parcel.currency);
            }
            rates.methods.push(Rate::new(
                "plane",
                "By plane",
                Amount::from_minor(9000, parcel.currency),
            ));
            Ok(rates)
        })
    }
}

impl TaxCalculation for Company {
    fn tax<'a>(&'a self, _: &'a Database, asked: &'a Taxable) -> TaxAnswer<'a> {
        let part = |value| Part {
            rate: Percent::percent("8.875").unwrap(),
            value,
            tax: Amount::from_minor(13, asked.currency),
        };
        let taxed = Taxed {
            lines: asked.lines.iter().map(|line| part(line.value)).collect(),
            shipping: asked.shipping.map(part).into_iter().collect(),
        };
        Box::pin(async { Ok(taxed) })
    }
}

fn ten_cents(context: &PriceContext, price: Calculated) -> Result<Calculated, CommandError> {
    let micros = price.price().micros() / 100_000 * 100_000;
    Ok(price.change(
        UnitPrice::from_micros(micros, context.currency),
        "company.ten_cents",
    ))
}

impl Module for Company {
    fn name(&self) -> &'static str {
        "company"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["pricing", "shipping", "tax"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::adjust(&UNIT_PRICE, ten_cents)]
    }
    fn replacements(&self) -> Vec<Replacement> {
        vec![
            RATES.replace(Arc::new(Self)),
            CALCULATION.replace(Arc::new(Self)),
        ]
    }
}

#[sqlx::test]
async fn answers_of_other_modules_are_facts(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(Company)], true).await;
    let shirt = shop.sold("SHIRT", "19.99", json!({})).await;
    shop.put_in(ANNA, &shirt, 2).await;
    shop.to_paris(ANNA).await;
    order(&shop).await;
    let key = viewer(&shop).await;
    is_the_same(&shop, &key, 1).await;
    // The module is gone, and the shop has its own prices, methods and rates.
    let shop = shop_with(&db, Vec::new(), true).await;
    let answer = is_the_same(&shop, &key, 1).await;
    let result = &answer["result"];
    assert_eq!(
        (&result["goods"], &result["shipping"]),
        (&euro("39.80"), &euro("7.77"))
    );
    assert_eq!(result["tax"], euro("0.26"));
    assert!(answer["record"].to_string().contains("company.ten_cents"));
}

#[sqlx::test]
async fn buyers_do_not_see_the_facts(db: PgPool) {
    let shop = shop(&db).await;
    with_everything(&shop).await;
    let totals = shop.read(ANNA).await.to_string();
    let number = order(&shop).await;
    let (_, own) = read_own(&shop, ANNA, &number).await;
    for secret in [
        "record",
        "calculation",
        "millionths",
        "reasons",
        "terms",
        "Too much",
        "parcel",
        "up_to",
    ] {
        assert!(
            !totals.contains(secret) && !own.to_string().contains(secret),
            "{secret}"
        );
    }
    let address = "admin/sales/orders/1/calculation";
    assert_eq!(shop.send(ANNA, "GET", address, Value::Null).await.0, 401);
    let none = shop.app("without").await;
    assert_eq!(again(&shop, &format!("Bearer {none}"), 1).await.0, 403);
}

#[sqlx::test]
async fn a_difference_has_a_name(db: PgPool) {
    let shop = shop(&db).await;
    with_everything(&shop).await;
    order(&shop).await;
    let key = viewer(&shop).await;
    for (change, back, names) in [
        (
            "UPDATE sales.line SET tax = tax + 1 WHERE place = 2",
            "UPDATE sales.line SET tax = tax - 1 WHERE place = 2",
            json!(["lines"]),
        ),
        (
            "UPDATE sales.line SET total = total + 1 WHERE place = 0",
            "UPDATE sales.line SET total = total - 1 WHERE place = 0",
            json!(["lines"]),
        ),
        (
            "UPDATE sales.purchase SET tax = tax + 1",
            "UPDATE sales.purchase SET tax = tax - 1",
            json!(["tax"]),
        ),
        (
            "UPDATE sales.purchase SET goods = goods + 1, total = total + 1",
            "UPDATE sales.purchase SET goods = goods - 1, total = total - 1",
            json!(["goods", "total"]),
        ),
        (
            "UPDATE sales.purchase SET discount = discount - 1, shipping = shipping - 1",
            "UPDATE sales.purchase SET discount = discount + 1, shipping = shipping + 1",
            json!(["discount", "shipping"]),
        ),
        (
            "UPDATE sales.purchase SET discounts = jsonb_set(discounts, '{0,name}', '\"X\"')",
            "UPDATE sales.purchase SET discounts = jsonb_set(discounts, '{0,name}', '\"One free\"')",
            json!(["discounts"]),
        ),
        (
            "UPDATE sales.purchase SET taxes = taxes - 0",
            "",
            json!(["taxes"]),
        ),
    ] {
        sql(&shop, change).await;
        let (status, answer) = again(&shop, &key, 1).await;
        assert_eq!(
            (status, &answer["same"], &answer["differences"]),
            (200, &json!(false), &names),
            "{change}"
        );
        sql(&shop, back).await;
    }
    // Facts that do not fit the order are seen as well, so they are really used.
    for (path, value, name) in [
        ("{discounts,lines,0,price,amount}", "\"20.00\"", "goods"),
        ("{discounts,promotions,0,kind,pieces,buy}", "9", "discount"),
        (
            "{shipping,price,terms,rates,1,price,amount}",
            "\"7.00\"",
            "shipping",
        ),
        ("{tax,source,rates,1,millionths}", "210000", "tax"),
    ] {
        let mut other = db.begin().await.unwrap();
        let change =
            "UPDATE sales.calculation SET record = jsonb_set(record, $1::text[], $2::jsonb, false)";
        sqlx::query("CREATE TEMP TABLE old ON COMMIT DROP AS SELECT record FROM sales.calculation")
            .execute(&mut *other)
            .await
            .unwrap();
        sqlx::query(change)
            .bind(path)
            .bind(value)
            .execute(&db)
            .await
            .unwrap();
        let (_, answer) = again(&shop, &key, 1).await;
        let names = answer["differences"].as_array().unwrap();
        assert!(names.contains(&json!(name)), "{path}: {names:?}");
        sqlx::query("UPDATE sales.calculation SET record = (SELECT record FROM old)")
            .execute(&mut *other)
            .await
            .unwrap();
        other.commit().await.unwrap();
    }
}

#[sqlx::test]
async fn orders_without_facts_or_with_unknown_ones(db: PgPool) {
    let shop = shop(&db).await;
    with_everything(&shop).await;
    order(&shop).await;
    let key = viewer(&shop).await;
    assert_eq!(again(&shop, &key, 99).await.0, 404);
    sql(
        &shop,
        "UPDATE sales.calculation SET record = jsonb_set(record, '{version}', '2')",
    )
    .await;
    assert_eq!(again(&shop, &key, 1).await.0, 500);
    let error = calculate_again(&shop.database, 1).await.unwrap_err();
    assert!(
        format!("{error:?}").contains("unknown version 2"),
        "{error:?}"
    );
    // An order from before.
    sql(&shop, "DELETE FROM sales.calculation").await;
    let (status, answer) = again(&shop, &key, 1).await;
    assert_eq!(status, 404);
    assert!(answer.to_string().contains("calculation"), "{answer}");
}

/// If the facts cannot be saved, there is no order.
#[sqlx::test]
async fn no_order_without_its_facts(db: PgPool) {
    let shop = shop(&db).await;
    with_everything(&shop).await;
    sql(
        &shop,
        "ALTER TABLE sales.calculation ADD CHECK (record IS NULL)",
    )
    .await;
    let totals = shop.read(ANNA).await;
    let payment = json!({});
    let request = with(body(totals["total"]["amount"].as_str().unwrap()), payment);
    assert_eq!(place(&shop, ANNA, request).await.0, 500);
    assert_eq!(shop.number("SELECT count(*) FROM sales.purchase").await, 0);
}

/// Writes the examples for the tests of the checkout. Run it once for each new version, and never change the old files:
/// `SAMPLES=modules/checkout/tests/samples cargo test -p sales --test calculation -- --ignored`
#[sqlx::test]
#[ignore = "writes files"]
async fn write_samples(db: PgPool) {
    let shop = shop(&db).await;
    with_everything(&shop).await;
    order(&shop).await;
    let shirt = "1";
    sql(
        &shop,
        "UPDATE tax.market SET shipping_class = NULL, prices_include_tax = false",
    )
    .await;
    shop.promotion("Big", "33.333", &[], None).await;
    shop.put_in(ANNA, shirt, 1).await;
    shop.put_in(ANNA, "2", 7).await;
    shop.to_paris(ANNA).await;
    order(&shop).await;
    for (id, name) in [(1, "everything"), (2, "tax_on_top")] {
        write_sample(&shop, id, name).await;
    }
    let old = "TRUNCATE sales.calculation, sales.purchase CASCADE; UPDATE catalog.product SET state = 'draft';
         TRUNCATE promotion.promotion CASCADE";
    sql(&shop, old).await;
    let book = shop.sold("HALF", "6.01", json!({})).await;
    let books = json!({"products": ["4"], "class": "books"});
    shop.run::<SetProductTaxClass>(books).await.unwrap();
    shop.promotion("Half", "50", &[], None).await;
    shop.put_in(ANNA, &book, 1).await;
    shop.to_paris(ANNA).await;
    order(&shop).await;
    write_sample(&shop, 3, "half_cents").await;
}

async fn write_sample(shop: &Shop, id: i64, name: &str) {
    let folder = std::env::var("SAMPLES").unwrap();
    {
        let again = calculate_again(&shop.database, id).await.unwrap();
        assert!(again.same);
        let sample = json!({"record": again.record, "result": again.result});
        let text = serde_json::to_string_pretty(&sample).unwrap() + "\n";
        std::fs::write(format!("{folder}/1_{name}.json"), text).unwrap();
    }
}
