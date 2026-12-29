//! Changes at the same moment. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{ANNA, shop};
use tokio::task::JoinSet;

/// Tabs change different choices at once, also the very first ones. Each choice of the end was made by somebody, and none is lost.
#[sqlx::test]
async fn choices_do_not_disturb_each_other(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    for round in 0..20 {
        let changes = [
            (
                "address",
                json!({"country": "FR", "postcode": format!("P{round}")}),
            ),
            ("shipping_method", json!({"method": format!("m{round}")})),
            ("codes", json!({"codes": [format!("CODE{round}")]})),
        ];
        let mut tabs = JoinSet::new();
        for (what, body) in changes.iter().cycle().take(9).cloned() {
            let shop = Arc::clone(&shop);
            tabs.spawn(async move { shop.put(ANNA, what, body).await });
        }
        let answers = tabs.join_all().await;
        assert!(
            answers.iter().all(|(status, _)| *status == 200),
            "{answers:?}"
        );
        // Three tabs wanted the same, so only one of them has changed something.
        let changed = answers
            .iter()
            .filter(|(_, answer)| answer["changed"] == true)
            .count();
        assert_eq!(changed, 3);
        let answer = shop.read(ANNA).await;
        assert_eq!(answer["address"]["postcode"], format!("P{round}"));
        assert_eq!(answer["shipping_method"], format!("m{round}"));
        assert_eq!(answer["codes"][0]["code"], format!("CODE{round}"));
        if round % 2 == 0 {
            let (status, _) = shop
                .send(ANNA, "DELETE", "checkout/channels/eu_web", Value::Null)
                .await;
            assert_eq!(status, 200);
        }
    }
    // 3 changes in each of 20 rounds, and 10 times everything was forgotten.
    assert_eq!(shop.log().await.len(), 70);
}
