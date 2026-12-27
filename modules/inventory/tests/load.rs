//! FR-008: files with levels. Written from the spec, before the code. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::shop;

fn results(answers: &[Value]) -> Vec<&str> {
    let answers = answers.iter();
    answers
        .map(|answer| answer["result"].as_str().unwrap())
        .collect()
}

#[sqlx::test]
async fn a_file_sets_the_levels_that_it_contains(db: PgPool) {
    let shop = shop(&db).await;
    let (product, ids) = shop.product(&["S", "M", "L"]).await;
    shop.count("1", &[(&ids[2], 9, 0)]).await;
    let file = [
        json!({"sku": "S", "levels": {"paris": 12, "lyon": 0}}),
        json!({"sku": " m ", "levels": {"lyon": 3}}),
        json!({"sku": "L", "levels": {"lyon": 4}}),
    ];
    let (answers, end) = shop.load(&file).await;
    assert_eq!(results(&answers), ["added", "added", "changed"]);
    assert_eq!((&end["added"], &end["changed"]), (&json!(2), &json!(1)));
    assert_eq!(answers[0]["id"], json!(ids[0]));
    let all = ["S 1 12", "S 2 0", "M 2 3", "L 1 9", "L 2 4"];
    assert_eq!(shop.levels(&product).await, all);
    assert_eq!(shop.history(&ids[1]).await, ["2 3 = 3 loaded"]);
    let log = shop.log().await.len();

    // Again. A location that has no level is a change.
    let (answers, _) = shop.load(&file).await;
    assert_eq!(results(&answers), ["unchanged"; 3]);
    assert_eq!(answers[1]["id"], json!(ids[1]));
    assert_eq!(shop.log().await.len(), log);
    let file = [
        json!({"sku": "S", "levels": {"paris": 10, "lyon": 0}}),
        json!({"sku": "M", "levels": {"paris": 0, "lyon": 3}}),
        json!({"sku": "L", "levels": {}}),
    ];
    let (answers, _) = shop.load(&file).await;
    assert_eq!(results(&answers), ["changed", "changed", "unchanged"]);
    let all = ["S 1 10", "S 2 0", "M 1 0", "M 2 3", "L 1 9", "L 2 4"];
    assert_eq!(shop.levels(&product).await, all);
    let expected = ["1 -2 = 10 loaded", "2 0 = 0 loaded", "1 12 = 12 loaded"];
    let mut history = shop.history(&ids[0]).await;
    history[1..].sort_unstable_by(|a, b| b.cmp(a));
    assert_eq!(history, expected);
    shop.check_history().await;
}

#[sqlx::test]
async fn lines_with_mistakes_do_not_stop_the_others(db: PgPool) {
    let shop = shop(&db).await;
    let (product, _) = shop.product(&["S", "M", "L", "XL", "XXL"]).await;
    let file = [
        json!({"sku": "X", "levels": {"paris": 1, "rome": 1}}),
        json!({"sku": "S", "levels": {"paris": -1, "lyon": 5}}),
        json!({"sku": "L", "levels": {"paris": 1_000_000_001}}),
        json!({"sku": "XL", "levels": {"paris": 1.5}}),
        json!({"sku": "XXL", "levels": {"paris": null}}),
        json!({"sku": "M", "levels": {"paris": 1}}),
    ];
    let (answers, end) = shop.load(&file).await;
    assert_eq!(end["refused"], 5, "{answers:?}");
    let fields = |answer: &Value| -> Vec<String> {
        let problems = answer["problems"].as_array().unwrap().iter();
        let problems = problems.map(|one| {
            let text = |field: &str| one[field].as_str().unwrap().to_owned();
            format!("{} {}", text("field"), text("code"))
        });
        problems.collect()
    };
    assert_eq!(fields(&answers[0]), ["sku unknown", "levels.rome unknown"]);
    assert_eq!(fields(&answers[1]), ["levels.paris invalid"]);
    assert_eq!(fields(&answers[2]), ["levels.paris invalid"]);
    assert_eq!(shop.levels(&product).await, ["M 1 1"]);
}
