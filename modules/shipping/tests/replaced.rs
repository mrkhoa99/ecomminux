//! Another module replaces the calculation. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use ecomminux_kernel::Module;
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::money::Amount;
use ecomminux_kernel::service::Replacement;
use serde_json::{Value, json};
use shipping::api::{Answering, NotOffered, OwnRates, Parcel, RATES, Rate, Rates, ShippingRates};
use sqlx::postgres::PgPool;
use support::{Shop, shop_with};

/// Answers by the postcode.
struct Company;

impl ShippingRates for Company {
    fn rates<'a>(&'a self, database: &'a Database, parcel: &'a Parcel) -> Answering<'a> {
        Box::pin(async move {
            let money = |minor| Amount::from_minor(minor, parcel.currency);
            let mut rates = Rates::default();
            let mut add = |code: &str, minor| {
                rates
                    .methods
                    .push(Rate::new(code, "By plane", money(minor)));
            };
            match parcel.address.postcode.as_deref().unwrap() {
                // More than the shop's own methods.
                "OWN" => {
                    rates = OwnRates.rates(database, parcel).await?;
                    rates
                        .methods
                        .push(Rate::new("plane", "By plane", money(100)));
                }
                "PARCEL" => {
                    let goods = &parcel.goods;
                    assert_eq!((parcel.market, goods.len()), (1, 2));
                    assert_eq!((goods[0].quantity, goods[0].grams), (2, Some(150)));
                    assert_eq!((goods[1].quantity, goods[1].grams), (1, Some(7)));
                    assert_eq!(goods[0].value, money(2000));
                    assert_eq!(parcel.address.country, "FR");
                    add("weight", i64::try_from(parcel.grams().unwrap()).unwrap());
                    add("value", parcel.value().minor());
                    rates.others.push(NotOffered::new("b", "B", "on_strike"));
                    rates.others.push(NotOffered::new("a", "A", "on_strike"));
                }
                "FIFTY" => (0..50).for_each(|n| add(&format!("m{n}"), 0)),
                "FIFTYONE" => (0..51).for_each(|n| add(&format!("m{n}"), 0)),
                "BELOWZERO" => add("plane", -1),
                "TWICE" => (0..2).for_each(|_| add("plane", 1)),
                "CODE" => add("By plane", 1),
                "YEN" => {
                    let yen = Amount::from_minor(1, "JPY".parse().unwrap());
                    rates.methods.push(Rate::new("plane", "By plane", yen));
                }
                "FAILS" => return Err(CommandError::internal("secret")),
                "SLEEPS" => tokio::time::sleep(Duration::from_secs(60)).await,
                other => panic!("{other}"),
            }
            Ok(rates)
        })
    }
}

struct MyCompany;

impl Module for MyCompany {
    fn name(&self) -> &'static str {
        "my_company"
    }
    fn replacements(&self) -> Vec<Replacement> {
        vec![RATES.replace(Arc::new(Company))]
    }
}

async fn start(db: &PgPool) -> (Shop, String, String) {
    let shop = shop_with(db, vec![Box::new(MyCompany)]).await;
    let (mug, cup) = (
        shop.variant("MUG", "10").await,
        shop.variant("CUP", "0.01").await,
    );
    shop.weigh(&mug, 150).await;
    shop.weigh(&cup, 7).await;
    shop.add("standard", json!({})).await;
    (shop, mug, cup)
}

#[sqlx::test]
async fn the_methods_of_the_company_are_the_answer(db: PgPool) {
    let (shop, mug, cup) = start(&db).await;
    let gift = shop.other("GIFT", "virtual", "50").await;
    let lines = [(mug.as_str(), 2), (gift.as_str(), 1), (cup.as_str(), 1)];
    let rates = async |postcode: &str| {
        let address = format!("country=FR&postcode={postcode}");
        shop.rates(&lines, &address).await
    };
    // In the order of the platform, not in that of the company.
    let expected = ["weight 3.07", "value 20.01", "a: on_strike", "b: on_strike"];
    assert_eq!(rates("parcel").await, expected);
    assert_eq!(rates("own").await, ["plane 1.00", "standard 5.00"]);
    // Those with the same price are sorted by code.
    let fifty = rates("fifty").await;
    assert_eq!(fifty.len(), 50);
    assert_eq!(fifty[..3], ["m0 0.00", "m1 0.00", "m10 0.00"]);
    // Nobody asks the company if nothing is shipped.
    let answer = shop
        .try_it(&[(&gift, 1)], "country=FR&postcode=fails")
        .await;
    assert_eq!((answer.0, &answer.1["needed"]), (200, &json!(false)));
}

#[sqlx::test]
async fn a_wrong_answer_never_reaches_a_buyer(db: PgPool) {
    let (shop, mug, _) = start(&db).await;
    for postcode in ["fiftyone", "belowzero", "twice", "code", "yen", "fails"] {
        let address = format!("country=FR&postcode={postcode}");
        let (status, answer) = shop.try_it(&[(&mug, 1)], &address).await;
        assert_eq!(
            (status, &answer["code"]),
            (500, &json!("internal")),
            "{postcode}"
        );
        assert_eq!(answer["methods"], Value::Null);
        assert!(!answer.to_string().contains("secret"), "{answer}");
    }
}

#[sqlx::test]
async fn nobody_waits_longer_than_five_seconds(db: PgPool) {
    let (shop, mug, _) = start(&db).await;
    let begin = Instant::now();
    let (status, answer) = shop
        .try_it(&[(&mug, 1)], "country=FR&postcode=sleeps")
        .await;
    assert_eq!(status, 503, "{answer}");
    let waited = begin.elapsed();
    assert!((5.0..7.0).contains(&waited.as_secs_f32()), "{waited:?}");
}
