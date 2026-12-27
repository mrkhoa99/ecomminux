//! Another module replaces the calculation. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use ecomminux_kernel::Module;
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::money::{Amount, Rate};
use ecomminux_kernel::service::Replacement;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, Sold, shop_with, short};
use tax::api::{
    Address, Answering, CALCULATION, Order, OwnTax, Part, TaxCalculation, TaxLine, Taxable, Taxed,
    taxes,
};

/// Answers by the country.
struct Company;

impl TaxCalculation for Company {
    fn tax<'a>(&'a self, database: &'a Database, asked: &'a Taxable) -> Answering<'a> {
        Box::pin(async move {
            let euro = |minor| Amount::from_minor(minor, asked.currency);
            let part = |value, tax| Part {
                rate: Rate::percent("8.875").unwrap(),
                value,
                tax: euro(tax),
            };
            let mut taxed = Taxed {
                lines: asked.lines.iter().map(|line| part(line.value, 7)).collect(),
                shipping: asked
                    .shipping
                    .map(|value| part(value, 3))
                    .into_iter()
                    .collect(),
            };
            match asked.address.country.as_str() {
                "US" => {}
                "ASKED" => {
                    assert_eq!((asked.market, asked.prices_include_tax), (1, true));
                    assert_eq!(asked.shipping_class.as_deref(), Some("standard"));
                    assert_eq!(asked.address.postcode.as_deref(), Some(" 10-01"));
                    assert_eq!(asked.at, SystemTime::UNIX_EPOCH);
                    let classes: Vec<_> =
                        asked.lines.iter().map(|line| line.class.as_str()).collect();
                    assert_eq!(classes, ["books", "standard"]);
                    assert_ne!(asked.lines[0].product, asked.lines[1].product);
                }
                "PARTS" => taxed.shipping = vec![part(euro(200), 1), part(euro(300), 0)],
                "ALLTAX" => taxed.lines[0].tax = taxed.lines[0].value,
                "FEWER" => _ = taxed.lines.pop(),
                "MORE" => taxed.lines.push(taxed.lines[0]),
                "VALUE" => taxed.lines[1].value = euro(1999),
                "TOOMUCH" => taxed.lines[0].tax = euro(taxed.lines[0].value.minor() + 1),
                "BELOWZERO" => taxed.lines[1].tax = euro(-1),
                "RATE" => taxed.lines[1].rate = Rate::percent("-1").unwrap(),
                "YEN" => taxed.lines[0].tax = Amount::from_minor(1, "JPY".parse().unwrap()),
                "SHIPPING" => taxed.shipping[0].value = euro(499),
                "NOSHIPPING" => taxed.shipping.clear(),
                "NEGATIVEPART" => taxed.shipping = vec![part(euro(501), 0), part(euro(-1), 0)],
                "YENPART" => taxed.shipping[0].tax = Amount::from_minor(1, "JPY".parse().unwrap()),
                "TOOMUCHPART" => taxed.shipping[0].tax = euro(501),
                "INVENTED" => taxed.shipping = vec![part(euro(0), 0)],
                "NEVER" => panic!("nobody may ask this"),
                "FAILS" => return Err(CommandError::internal("secret")),
                "SLEEPS" => tokio::time::sleep(Duration::from_secs(60)).await,
                _ => return OwnTax.tax(database, asked).await,
            }
            Ok(taxed)
        })
    }
}

struct MyCompany;

impl Module for MyCompany {
    fn name(&self) -> &'static str {
        "my_company"
    }
    fn replacements(&self) -> Vec<Replacement> {
        vec![CALCULATION.replace(Arc::new(Company))]
    }
}

async fn start(db: &PgPool, prices_include_tax: bool) -> (Shop, Sold, Sold) {
    let shop = shop_with(db, vec![Box::new(MyCompany)]).await;
    shop.country("FR", &[("standard", "20"), ("books", "5.5")])
        .await;
    shop.market(prices_include_tax, Some("standard")).await;
    let (book, mug) = (shop.sold("BOOK", "10").await, shop.sold("MUG", "20").await);
    shop.class("books", &[&book.product]).await;
    (shop, book, mug)
}

#[sqlx::test]
async fn the_tax_of_the_company_is_the_answer(db: PgPool) {
    let (shop, book, mug) = start(&db, true).await;
    let lines = [(&book, 1), (&mug, 1)];
    let expected = [
        "lines 8.875%: 9.93 + 0.07 = 10.00",
        "lines 8.875%: 19.93 + 0.07 = 20.00",
        "shipping: 4.97 + 0.03 = 5.00",
        "rates 8.875%: 34.83 + 0.17 = 35.00",
        "34.83 + 0.17 = 35.00",
    ];
    assert_eq!(shop.taxes(&lines, "US&shipping=5").await, expected);
    assert_eq!(
        shop.taxes(&lines, "PARTS&shipping=5").await[2],
        "shipping: 4.99 + 0.01 = 5.00"
    );
    assert_eq!(
        shop.taxes(&lines, "ALLTAX").await[0],
        "lines 8.875%: 0.00 + 10.00 = 10.00"
    );
    // The company does not do France, so it uses the rates of the shop.
    assert_eq!(
        shop.taxes(&lines, "FR").await[0],
        "lines 5.5%: 9.48 + 0.52 = 10.00"
    );

    // Everything that a caller says reaches the company.
    let line = |sold: &Sold, value| TaxLine {
        variant: sold.variant.parse().unwrap(),
        value: Amount::from_minor(value, "EUR".parse().unwrap()),
    };
    let order = Order {
        market: 1,
        address: Address {
            country: "ASKED".to_owned(),
            postcode: Some(" 10-01".to_owned()),
        },
        lines: vec![line(&book, 100), line(&mug, 0)],
        shipping: None,
        at: Some(SystemTime::UNIX_EPOCH),
    };
    // A tax of 0.07 on nothing is a wrong answer.
    assert!(matches!(
        taxes(&shop.database, &order).await,
        Err(CommandError::Internal(_))
    ));
    let order = Order {
        lines: vec![line(&book, 100), line(&mug, 7)],
        ..order
    };
    let answer = taxes(&shop.database, &order).await.unwrap();
    let answer = short(&serde_json::to_value(answer).unwrap());
    assert_eq!(answer.last().unwrap(), "0.93 + 0.14 = 1.07");
    // The company never sees a value below zero.
    let address = Address {
        country: "NEVER".to_owned(),
        postcode: None,
    };
    let order = Order {
        address,
        lines: vec![line(&book, -1)],
        ..order
    };
    assert!(matches!(
        taxes(&shop.database, &order).await,
        Err(CommandError::Internal(_))
    ));
}

#[sqlx::test]
async fn a_wrong_answer_never_reaches_a_buyer(db: PgPool) {
    let (shop, book, mug) = start(&db, true).await;
    let lines = format!("/markets/1/tax?lines={}:1,{}:1", book.variant, mug.variant);
    for country in [
        "FEWER&shipping=5",
        "MORE&shipping=5",
        "VALUE&shipping=5",
        "TOOMUCH&shipping=5",
        "BELOWZERO&shipping=5",
        "RATE&shipping=5",
        "YEN&shipping=5",
        "SHIPPING&shipping=5",
        "NOSHIPPING&shipping=5",
        "NEGATIVEPART&shipping=5",
        "YENPART&shipping=5",
        "TOOMUCHPART&shipping=5",
        "INVENTED",
        "FAILS",
    ] {
        let (status, answer) = shop.get(&format!("{lines}&country={country}")).await;
        assert_eq!(
            (status, &answer["code"]),
            (500, &json!("internal")),
            "{country}"
        );
        assert_eq!(answer["lines"], Value::Null);
        assert!(!answer.to_string().contains("secret"), "{answer}");
    }
}

/// Some taxes are higher than the price, so this is wrong only if prices include tax.
#[sqlx::test]
async fn tax_on_top_can_be_more_than_the_value(db: PgPool) {
    let (shop, book, mug) = start(&db, false).await;
    let answer = shop.taxes(&[(&book, 1), (&mug, 1)], "TOOMUCH").await;
    assert_eq!(answer[0], "lines 8.875%: 10.00 + 10.01 = 20.01");
    // A value below zero is wrong here too.
    let address = format!(
        "/markets/1/tax?lines={}:1&country=NEGATIVEPART&shipping=5",
        book.variant
    );
    assert_eq!(shop.get(&address).await.0, 500);
}

#[sqlx::test]
async fn nobody_waits_longer_than_five_seconds(db: PgPool) {
    let (shop, book, _) = start(&db, true).await;
    let begin = Instant::now();
    let address = format!("/markets/1/tax?lines={}:1&country=SLEEPS", book.variant);
    let (status, answer) = shop.get(&address).await;
    assert_eq!(status, 503, "{answer}");
    let waited = begin.elapsed();
    assert!((5.0..7.0).contains(&waited.as_secs_f32()), "{waited:?}");
}
