//! Staff set up markets and channels. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{AddChannel, AddMarket, EditChannel, EditMarket};
use ecomminux_kernel::command::Version;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, field, problems, shop};

fn europe() -> Value {
    json!({"code": "eu", "name": "Europe", "currency": "EUR", "countries": ["FR", "DE"]})
}

async fn first(shop: &Shop, address: &str) -> Value {
    shop.get(address).await["items"][0].clone()
}

#[sqlx::test]
async fn a_market_and_a_channel_are_added_and_opened(db: PgPool) {
    let shop = shop(&db).await;
    shop.run::<AddMarket>(europe()).await.unwrap();
    let web = json!({"code": "web", "name": "Website", "market": "1"});
    shop.run::<AddChannel>(web).await.unwrap();
    assert_eq!(
        first(&shop, "/markets").await,
        json!({
            "id": "1", "version": "1", "code": "eu", "name": "Europe", "currency": "EUR",
            "countries": ["DE", "FR"], "rest": false, "offers_all": true, "open": false,
            "time_zone": "UTC",
        })
    );
    let channel = json!({
        "id": "1", "version": "1", "code": "web", "name": "Website", "market": "1", "open": false,
        "time_zone": null,
    });
    assert_eq!(first(&shop, "/channels").await, channel);
    assert_eq!(first(&shop, "/channels?market=1").await, channel);
    assert_eq!(first(&shop, "/channels?market=2").await, json!(null));

    let edit = json!({
        "id": "1", "version": "1", "name": "EU", "countries": ["FR", "IT"], "offers_all": false,
        "open": true,
    });
    // The second time changes nothing.
    for version in ["1", "2"] {
        let mut edit = edit.clone();
        edit["version"] = json!(version);
        let saved = shop.run::<EditMarket>(edit).await.unwrap();
        assert_eq!(saved.version, Version::new(2));
    }
    let market = first(&shop, "/markets").await;
    for name in ["name", "countries", "offers_all", "open"] {
        assert_eq!(market[name], edit[name]);
    }
    for version in ["1", "2"] {
        let edit = json!({"channel": "web", "version": version, "name": "Shop", "open": true});
        shop.run::<EditChannel>(edit).await.unwrap();
    }
    let channel = first(&shop, "/channels").await;
    assert_eq!(
        (&channel["name"], &channel["open"]),
        (&json!("Shop"), &json!(true))
    );
    let market = ["created", "edited", "offers_all_changed"];
    assert_eq!(shop.changes_of("catalog.market", 1).await, market);
    let channel = ["created", "edited"];
    assert_eq!(shop.changes_of("catalog.channel", 1).await, channel);
    let old = json!({"id": "1", "version": "1", "name": "Old"});
    let error = shop.run::<EditMarket>(old).await.unwrap_err();
    assert_eq!(error.kind(), "conflict");
    let old = json!({"channel": "web", "version": "1", "name": "Old"});
    assert_eq!(
        shop.run::<EditChannel>(old).await.unwrap_err().kind(),
        "conflict"
    );
}

#[sqlx::test]
async fn all_problems_are_named_together(db: PgPool) {
    let shop = shop(&db).await;
    shop.run::<AddMarket>(europe()).await.unwrap();
    let mut wrong = europe();
    wrong["countries"] = json!(["JP", "UK", "FR", "JP"]);
    assert_eq!(
        problems(shop.run::<AddMarket>(wrong).await),
        [
            field("code", "taken"),
            field("countries[1]", "invalid"),
            field("countries[2]", "taken"),
            field("countries[3]", "repeated"),
        ]
    );
    let wrong = json!({"code": "Japan", "name": " ", "currency": "YEN"});
    assert_eq!(
        problems(shop.run::<AddMarket>(wrong).await),
        [field("currency", "invalid")]
    );
    let wrong = json!({"code": "Japan", "name": " ", "currency": "JPY"});
    let found = problems(shop.run::<AddMarket>(wrong).await);
    assert_eq!(found, [field("code", "invalid"), field("name", "required")]);

    let japan = json!({"code": "jp", "name": "Japan", "currency": "JPY", "countries": ["JP"]});
    let japan = shop.run::<AddMarket>(japan).await.unwrap().id.to_string();
    let take = json!({"id": japan, "version": "1", "countries": ["JP", "DE"]});
    assert_eq!(
        problems(shop.run::<EditMarket>(take).await),
        [field("countries[1]", "taken")]
    );
    // Its own countries are not taken, and a country can move after the other market gave it up.
    let less = json!({"id": "1", "version": "1", "countries": ["FR"]});
    shop.run::<EditMarket>(less).await.unwrap();
    let take = json!({"id": japan, "version": "1", "countries": ["JP", "DE"]});
    shop.run::<EditMarket>(take).await.unwrap();

    let web = json!({"code": "web", "name": "Web", "market": "1"});
    shop.run::<AddChannel>(web).await.unwrap();
    let wrong = json!({"code": "web", "name": "", "market": "9"});
    assert_eq!(
        problems(shop.run::<AddChannel>(wrong).await),
        [
            field("code", "taken"),
            field("name", "required"),
            field("market", "unknown")
        ]
    );
    let missing = json!({"id": "9", "version": "1"});
    let error = shop.run::<EditMarket>(missing).await.unwrap_err();
    assert_eq!(error.kind(), "not_found");
    let missing = json!({"channel": "9", "version": "1"});
    assert_eq!(
        shop.run::<EditChannel>(missing).await.unwrap_err().kind(),
        "not_found"
    );
}

#[sqlx::test]
async fn there_is_a_limit(db: PgPool) {
    let shop = shop(&db).await;
    sqlx::raw_sql(
        "INSERT INTO catalog.market (code, name, currency, countries, offers_all, open)
         SELECT 'm' || n, 'M', 'EUR', '{}', true, true FROM generate_series(1, 249) n;
         INSERT INTO catalog.channel (market_id, code, name, open)
         SELECT 1, 'c' || n, 'C', true FROM generate_series(1, 499) n;",
    )
    .execute(&db)
    .await
    .unwrap();
    for (n, allowed) in [(1, true), (2, false)] {
        let code = format!("last{n}");
        let market = json!({"code": code, "name": "M", "currency": "EUR"});
        assert_eq!(shop.run::<AddMarket>(market).await.is_ok(), allowed);
        let channel = json!({"code": code, "name": "C", "market": "1"});
        assert_eq!(shop.run::<AddChannel>(channel).await.is_ok(), allowed);
    }
}

#[sqlx::test]
async fn other_modules_can_ask_about_markets_and_variants(db: PgPool) {
    use catalog::api::{delivery_kinds, markets, variants_by_sku, variants_of_product};
    let shop = shop(&db).await;
    for (code, currency) in [("eu", "EUR"), ("jp", "JPY")] {
        let market = json!({"code": code, "name": code, "currency": currency});
        shop.run::<AddMarket>(market).await.unwrap();
    }
    let read = shop.database.read();
    let all = markets(read).await.unwrap();
    let all: Vec<_> = all
        .iter()
        .map(|market| (market.id, market.code.as_str(), market.currency.code()))
        .collect();
    assert_eq!(all, [(1, "eu", "EUR"), (2, "jp", "JPY")]);

    let product = json!({"name": "Shirt", "options": [{"name": "Size", "values": ["S", "M"]}],
        "variants": [{"sku": "TS-S", "values": {"Size": "S"}}, {"sku": "TS-M", "values": {"Size": "M"}}]});
    let product = shop.create(product).await.unwrap().id;
    let found = variants_by_sku(read, &[" ts-m", "NO", "TS-S", "TS-S"]).await;
    let found = found.unwrap();
    let kinds = delivery_kinds(shop.database.hooks()).unwrap();
    let own = variants_of_product(read, &kinds, product).await.unwrap();
    let own: Vec<_> = own
        .iter()
        .map(|variant| (variant.id, variant.sku.as_str(), variant.for_sale))
        .collect();
    let (small, medium) = (found[2].unwrap(), found[0].unwrap());
    assert_eq!(found, [Some(medium), None, Some(small), Some(small)]);
    assert_eq!(own, [(small, "TS-S", false), (medium, "TS-M", false)]);
    let none = variants_of_product(read, &kinds, 99).await.unwrap();
    assert!(none.is_empty());
}

/// A channel has the time zone of its market, or its own.
#[sqlx::test]
async fn time_zones(db: PgPool) {
    let shop = shop(&db).await;
    let mut market = europe();
    market["open"] = json!(true);
    market["time_zone"] = json!("europe/paris");
    shop.run::<AddMarket>(market).await.unwrap();
    // Its usual name is saved.
    assert_eq!(first(&shop, "/markets").await["time_zone"], "Europe/Paris");
    let web = json!({"code": "web", "name": "Website", "market": "1", "open": true});
    shop.run::<AddChannel>(web).await.unwrap();
    let now = async || {
        let open = catalog::api::ChannelCode::new("web");
        let open = catalog::api::open_channel(&shop.database, &open, None);
        let open = open.await.unwrap().time_zone;
        let places = catalog::api::channel_places(&db, &[1]).await.unwrap();
        assert_eq!(places[&1].time_zone, open);
        let all = catalog::api::channel_time_zones(&db).await.unwrap();
        assert_eq!(all, [(1, open.clone())]);
        open.name().to_owned()
    };
    assert_eq!(now().await, "Europe/Paris");
    for (version, zone, expected) in [("1", "Asia/Tokyo", "Asia/Tokyo"), ("2", "", "Europe/Paris")]
    {
        let edit = json!({"channel": "web", "version": version, "time_zone": zone});
        shop.run::<EditChannel>(edit).await.unwrap();
        assert_eq!(now().await, expected);
    }
    // Another change does not touch it.
    let edit = json!({"id": "1", "version": "1", "name": "EU"});
    shop.run::<EditMarket>(edit).await.unwrap();
    assert_eq!(now().await, "Europe/Paris");
    for wrong in ["Paris", "", "Etc/Unknown"] {
        let edit = json!({"id": "1", "version": "2", "time_zone": wrong});
        let refused = shop.run::<EditMarket>(edit).await;
        assert_eq!(
            problems(refused),
            [("time_zone".to_owned(), "unknown")],
            "{wrong}"
        );
    }
    let edit = json!({"channel": "web", "version": "3", "time_zone": "Mars"});
    let refused = shop.run::<EditChannel>(edit).await;
    assert_eq!(problems(refused), [("time_zone".to_owned(), "unknown")]);
}
