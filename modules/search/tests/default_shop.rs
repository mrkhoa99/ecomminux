//! A new shop, from the set-up to the first shopper. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{EditChannel, EditMarket};
use serde_json::json;
use sqlx::postgres::PgPool;
use support::{new_shop, product, ready};

#[sqlx::test(migrations = false)]
async fn a_request_without_a_channel_is_for_the_default_one(db: PgPool) {
    let shop = new_shop(&db, Vec::new()).await;
    product(&shop, "Mug", json!({})).await;
    shop.sql(
        "INSERT INTO pricing.base_price (variant_id, market_id, micros, currency, since)
         SELECT id, 1, 5000000, 'USD', now() FROM catalog.variant",
    )
    .await;
    let _indexer = ready(&shop).await;
    let pages = ["/search/products", "/search/filters"];
    for page in pages {
        assert_eq!(shop.get(None, page).await.0, 404, "{page}");
    }
    let open = json!({"id": "1", "version": "1", "open": true});
    shop.run::<EditMarket>(open).await.unwrap();
    let open = json!({"channel": "default", "version": "1", "open": true});
    shop.run::<EditChannel>(open).await.unwrap();
    for page in pages {
        let (status, answer) = shop.get(None, page).await;
        assert_eq!(status, 200, "{answer}");
        let named = shop.get(None, &format!("{page}?channel=default")).await;
        assert_eq!(named, (200, answer.clone()));
        // A mistake never leads to the default one, and an ID is not a code.
        for wrong in ["fx", "1", ""] {
            let (status, _) = shop.get(None, &format!("{page}?channel={wrong}")).await;
            assert_eq!(status, 404, "{page} {wrong}");
        }
    }
    let (_, answer) = shop.get(None, "/search/products").await;
    assert_eq!(answer["items"][0]["name"], "Mug");
    assert_eq!(answer["items"][0]["price"]["currency"], "USD");
}

/// Prices keep the currency, but a list without prices can be kept too.
#[sqlx::test(migrations = false)]
async fn a_new_currency_clears_the_kept_pages(db: PgPool) {
    let shop = new_shop(&db, Vec::new()).await;
    product(&shop, "Mug", json!({})).await;
    let _indexer = ready(&shop).await;
    let open = json!({"id": "1", "version": "1", "open": true});
    shop.run::<EditMarket>(open).await.unwrap();
    let open = json!({"channel": "default", "version": "1", "open": true});
    shop.run::<EditChannel>(open).await.unwrap();
    let cached = shop.cached().await;
    let page = "/search/products";
    assert!(!cached.get(page).await.1);
    assert!(cached.get(page).await.1);
    let yen = json!({"id": "1", "version": "2", "currency": "JPY"});
    shop.run::<EditMarket>(yen).await.unwrap();
    // As long as an old answer may be given.
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    assert!(!cached.get(page).await.1);
}
