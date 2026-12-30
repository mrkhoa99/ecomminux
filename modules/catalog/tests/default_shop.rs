//! The market, the channel and the language of a new shop, and channels by their code. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{
    AddChannel, AddLanguage, AddMarket, ChannelCode, EditChannel, EditMarket, SetOffers, markets,
    open_market,
};
use ecomminux_kernel::command::CommandError;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, new_shop, shop};

fn mistakes<T: std::fmt::Debug>(result: Result<T, CommandError>) -> Vec<String> {
    let Err(CommandError::Invalid(problems)) = result else {
        panic!("{result:?}")
    };
    let problems = problems.iter();
    problems
        .map(|one| format!("{} {}", one.field, one.code))
        .collect()
}

async fn open_all(shop: &Shop) {
    let open = json!({"id": "1", "version": "1", "open": true});
    shop.run::<EditMarket>(open).await.unwrap();
    let open = json!({"channel": "default", "version": "1", "open": true});
    shop.run::<EditChannel>(open).await.unwrap();
}

#[sqlx::test]
async fn a_new_shop_can_sell_at_once(db: PgPool) {
    let shop = new_shop(&db, Vec::new()).await;
    let market = json!({"id": "1", "version": "1", "code": "default", "name": "Default",
        "currency": "USD", "countries": [], "rest": true, "offers_all": true, "open": false,
        "time_zone": "UTC"});
    assert_eq!(shop.get("/markets").await["items"], json!([market]));
    let channel = json!({"id": "1", "version": "1", "code": "default", "name": "Default",
        "market": "1", "open": false, "time_zone": null});
    assert_eq!(shop.get("/channels").await["items"], json!([channel]));
    let languages = shop.get("/languages").await;
    assert_eq!(languages["items"][0]["code"], "en");
    assert_eq!(languages["items"][0]["main"], true);

    // Nobody sees it before it is ready.
    let code = ChannelCode::default();
    let closed = open_market(&db, &code).await;
    assert!(matches!(closed, Err(CommandError::NotFound("channel"))));
    open_all(&shop).await;
    let open = open_market(&db, &code).await.unwrap();
    assert_eq!((open.id, open.channel), (1, 1));
}

/// A shop with its own market gets nothing, and one that has only a language keeps it.
#[sqlx::test]
async fn an_existing_shop_stays_as_it_is(db: PgPool) {
    let shop = shop(&db).await;
    let before = "ALTER TABLE catalog.market DROP COLUMN rest;
        DELETE FROM catalog._migrations WHERE version = 13";
    let rows = "SELECT (SELECT array_agg(code ORDER BY id) FROM catalog.market),
            (SELECT array_agg(code ORDER BY id) FROM catalog.channel),
            (SELECT array_agg(code ORDER BY id) FROM catalog.language)";
    type Codes = Option<Vec<String>>;
    let codes = async || -> [String; 3] {
        let (a, b, c): (Codes, Codes, Codes) = sqlx::query_as(rows).fetch_one(&db).await.unwrap();
        [a, b, c].map(|codes| codes.unwrap_or_default().join(","))
    };

    let market = json!({"code": "eu", "name": "Europe", "currency": "EUR", "countries": ["FR"]});
    shop.run::<AddMarket>(market).await.unwrap();
    sqlx::raw_sql(before).execute(&db).await.unwrap();
    new_shop(&db, Vec::new()).await;
    assert_eq!(codes().await, ["eu", "", ""]);
    let own = markets(&db).await.unwrap();
    assert_eq!(own[0].countries, ["FR"]);

    sqlx::raw_sql(before).execute(&db).await.unwrap();
    sqlx::raw_sql("DELETE FROM catalog.market")
        .execute(&db)
        .await
        .unwrap();
    let french = json!({"code": "fr", "name": "French"});
    shop.run::<AddLanguage>(french).await.unwrap();
    new_shop(&db, Vec::new()).await;
    assert_eq!(codes().await, ["default", "default", "fr"]);
}

#[sqlx::test]
async fn one_market_has_the_rest_of_the_world(db: PgPool) {
    let shop = new_shop(&db, Vec::new()).await;
    let countries = async || {
        let all = markets(&db).await.unwrap();
        all.into_iter()
            .map(|market| market.countries)
            .collect::<Vec<_>>()
    };
    assert_eq!(countries().await[0].len(), 249);

    let europe =
        json!({"code": "eu", "name": "Europe", "currency": "EUR", "countries": ["FR", "DE"]});
    shop.run::<AddMarket>(europe).await.unwrap();
    let now = countries().await;
    assert_eq!(
        (now[0].len(), &now[1]),
        (247, &vec!["DE".into(), "FR".into()])
    );
    assert!(!now[0].contains(&"FR".to_owned()) && now[0].contains(&"US".to_owned()));
    assert!(now[0].is_sorted());

    let other = json!({"code": "other", "name": "O", "currency": "EUR", "rest": true});
    assert_eq!(mistakes(shop.run::<AddMarket>(other).await), ["rest taken"]);
    let edit = |id: &str, version: &str, more: Value| {
        let mut json = json!({"id": id, "version": version});
        json.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        shop.run::<EditMarket>(json)
    };
    let own = edit("1", "1", json!({"countries": ["US"]})).await;
    assert_eq!(mistakes(own), ["countries invalid"]);
    // It changes to a market with a list, and then another one can have the rest.
    edit("1", "1", json!({"rest": false, "countries": ["US"]}))
        .await
        .unwrap();
    let kept = edit("2", "1", json!({"rest": true})).await;
    assert_eq!(mistakes(kept), ["countries invalid"]);
    edit("2", "1", json!({"rest": true, "countries": []}))
        .await
        .unwrap();
    let now = countries().await;
    assert_eq!((now[0].len(), now[1].len()), (1, 248));
}

/// The codes are numbers, and each is the ID of the other channel.
#[sqlx::test]
async fn a_code_is_never_an_id(db: PgPool) {
    let shop = shop(&db).await;
    let market = json!({"code": "eu", "name": "E", "currency": "EUR", "open": true});
    shop.run::<AddMarket>(market).await.unwrap();
    for code in ["2", "1"] {
        let channel =
            json!({"market": "1", "code": code, "name": format!("Code {code}"), "open": true});
        shop.run::<AddChannel>(channel).await.unwrap();
    }
    let id = shop.create(json!({"name": "Mug", "variants": [{"sku": "M"}]}));
    let id = id.await.unwrap().id;
    shop.set_state(id, "active").await.unwrap();

    assert_eq!(
        open_market(&db, &ChannelCode::new("2"))
            .await
            .unwrap()
            .channel,
        1
    );
    let other = open_market(&db, &ChannelCode::new("1")).await.unwrap();
    assert_eq!(other.channel, 2);
    let offers = json!({"channel": "2", "products": [id.to_string()], "offered": "no"});
    shop.run::<SetOffers>(offers).await.unwrap();
    assert_eq!(shop.get("/channels/2/products").await["items"], json!([]));
    let sold = shop.get("/channels/1/products").await;
    assert_eq!(sold["items"][0]["name"], "Mug");
    let close = json!({"channel": "2", "version": "1", "open": false});
    assert_eq!(shop.run::<EditChannel>(close).await.unwrap().id, 1);
    let open = shop.get("/open-channels/1").await;
    assert_eq!(open["name"], "Code 1");
}

#[sqlx::test]
async fn a_storefront_asks_about_its_channel(db: PgPool) {
    let shop = new_shop(&db, Vec::new()).await;
    let french = json!({"code": "fr", "name": "French"});
    shop.run::<AddLanguage>(french).await.unwrap();
    let ask = async |code: &str| {
        let (status, mut answer) = shop.visit(&format!("/open-channels/{code}")).await;
        answer.as_object_mut().unwrap().remove("request_id");
        (status, answer)
    };
    let (status, closed) = ask("default").await;
    assert_eq!(status, 404);
    assert_eq!(ask("nothing").await, (404, closed.clone()));

    open_all(&shop).await;
    let answer = json!({"code": "default", "name": "Default", "currency": "USD",
        "languages": [{"code": "en", "main": true}, {"code": "fr", "main": false}], "time_zone": "UTC"});
    assert_eq!(ask("default").await, (200, answer));
    assert_eq!(ask("1").await, (404, closed));
}
