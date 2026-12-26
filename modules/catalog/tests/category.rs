//! Staff build the tree of categories. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{AddCategory, DeleteCategory, EditCategory, MoveCategory, PlaceProducts};
use ecomminux_kernel::command::Version;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, book, field, problems, shop, text};

async fn add(shop: &Shop, name: &str, parent: Option<i64>) -> i64 {
    let json = json!({"name": name, "parent": parent.map(|id| id.to_string())});
    shop.run::<AddCategory>(json).await.unwrap().id
}

async fn place(shop: &Shop, id: i64, json: Value) -> Result<i64, Vec<(String, &'static str)>> {
    let mut json = json;
    json["id"] = json!(id.to_string());
    match shop.run::<MoveCategory>(json).await {
        Ok(saved) => Ok(saved.id),
        error => Err(problems(error)),
    }
}

async fn changes(shop: &Shop, id: i64) -> Vec<String> {
    shop.changes_of("catalog.category", id).await
}

#[sqlx::test]
async fn a_tree_is_built_and_sorted(db: PgPool) {
    let shop = shop(&db).await;
    let clothing = add(&shop, "Clothing", None).await;
    let men = add(&shop, "Men", Some(clothing)).await;
    let women = add(&shop, "Women", Some(clothing)).await;
    let shoes = add(&shop, "Shoes", None).await;
    let boots = add(&shop, "Boots", Some(shoes)).await;
    let all = shop.get("/categories").await;
    let all = all["items"].as_array().unwrap().iter();
    let all: Vec<_> = all
        .map(|c| (text(&c["name"]), c["level"].as_i64().unwrap()))
        .collect();
    let expected = [
        ("Clothing", 1),
        ("Men", 2),
        ("Women", 2),
        ("Shoes", 1),
        ("Boots", 2),
    ];
    assert_eq!(all, expected.map(|(name, level)| (name.to_owned(), level)));
    let parent = json!(clothing.to_string());
    place(&shop, women, json!({"parent": parent, "position": "first"}))
        .await
        .unwrap();
    let kids = json!({"name": "Kids", "parent": parent, "after": women.to_string()});
    let kids = shop.run::<AddCategory>(kids).await.unwrap().id;
    assert_eq!(names(&shop, Some(clothing)).await, ["Women", "Kids", "Men"]);
    // A whole branch moves.
    place(&shop, shoes, json!({"parent": men.to_string()}))
        .await
        .unwrap();
    assert_eq!(names(&shop, None).await, ["Clothing"]);
    assert_eq!(names(&shop, Some(men)).await, ["Shoes"]);
    assert_eq!(names(&shop, Some(shoes)).await, ["Boots"]);
    place(&shop, boots, json!({"position": "first"}))
        .await
        .unwrap();
    assert_eq!(names(&shop, None).await, ["Boots", "Clothing"]);
    // It is already there.
    for same in [
        json!({"parent": parent}),
        json!({"parent": parent, "after": kids.to_string()}),
    ] {
        place(&shop, men, same).await.unwrap();
    }
    assert_eq!(changes(&shop, men).await, ["created"]);
    let expected = ["created", "moved", "parent_changed"];
    assert_eq!(changes(&shop, boots).await, expected);
}

/// The names of those directly inside, in their order.
async fn names(shop: &Shop, parent: Option<i64>) -> Vec<String> {
    let all = shop.get("/categories").await;
    let parent = json!(parent.map(|id| id.to_string()));
    let items = all["items"].as_array().unwrap().iter();
    let inside = items.filter(|item| item["parent"] == parent);
    inside.map(|item| text(&item["name"])).collect()
}

#[sqlx::test]
async fn a_category_is_edited(db: PgPool) {
    let shop = shop(&db).await;
    let men = add(&shop, " Men ", None).await;
    let shown = json!({
        "id": men.to_string(), "version": "1", "parent": null, "level": 1, "name": "Men",
        "visible": false, "shown": false, "description": "",
    });
    assert_eq!(shop.get(&format!("/categories/{men}")).await, shown);
    let edit = |version: &str, json: Value| {
        let mut json = json;
        json["id"] = json!(men.to_string());
        json["version"] = json!(version);
        shop.run::<EditCategory>(json)
    };
    let new = json!({"name": "Man", "description": "All\nfor men", "visible": true});
    let saved = edit("1", new.clone()).await.unwrap();
    assert_eq!(saved.version, Version::new(2));
    let category = shop.get(&format!("/categories/{men}")).await;
    for name in ["name", "description", "visible"] {
        assert_eq!(category[name], new[name]);
    }
    // The same again, and the same name in another case.
    assert_eq!(edit("2", new).await.unwrap().version, Version::new(2));
    edit("2", json!({"name": "MAN"})).await.unwrap();
    assert_eq!(
        edit("2", json!({"name": "Old"})).await.unwrap_err().kind(),
        "conflict"
    );
    let expected = ["created", "edited", "visibility_changed", "edited"];
    assert_eq!(changes(&shop, men).await, expected);
}

#[sqlx::test]
async fn what_is_not_allowed(db: PgPool) {
    let shop = shop(&db).await;
    let clothing = add(&shop, "Clothing", None).await;
    let men = add(&shop, "Men", Some(clothing)).await;
    let shirts = add(&shop, "Shirts", Some(men)).await;
    let other = add(&shop, "men", None).await;
    let before = shop.get("/categories").await;
    for inside in [clothing, men, shirts] {
        let refused = place(&shop, clothing, json!({"parent": inside.to_string()})).await;
        assert_eq!(refused, Err(vec![field("parent", "invalid")]));
    }
    // "Men" is already there, in another case.
    let refused = place(&shop, other, json!({"parent": clothing.to_string()})).await;
    assert_eq!(refused, Err(vec![field("parent", "taken")]));
    let refused = place(&shop, men, json!({"parent": "999"})).await;
    assert_eq!(refused, Err(vec![field("parent", "unknown")]));
    for after in [shirts, men, 999] {
        let to = json!({"parent": clothing.to_string(), "after": after.to_string()});
        assert_eq!(
            place(&shop, men, to).await,
            Err(vec![field("after", "unknown")])
        );
    }
    let both = json!({"position": "first", "after": other.to_string()});
    assert_eq!(
        place(&shop, shirts, both).await,
        Err(vec![field("after", "invalid")])
    );
    let long = json!({"name": "x".repeat(201), "description": "x".repeat(10_001), "parent": "999", "after": "1"});
    assert_eq!(
        problems(shop.run::<AddCategory>(long).await),
        [
            field("name", "too_long"),
            field("description", "too_long"),
            field("parent", "unknown"),
            field("after", "unknown"),
        ]
    );
    let same = json!({"name": " MEN", "parent": clothing.to_string()});
    assert_eq!(
        problems(shop.run::<AddCategory>(same).await),
        [field("name", "taken")]
    );
    let same = json!({"id": other.to_string(), "version": "1", "name": "clothing"});
    assert_eq!(
        problems(shop.run::<EditCategory>(same).await),
        [field("name", "taken")]
    );
    assert_eq!(shop.get("/categories").await, before);
    for error in [
        shop.run::<MoveCategory>(json!({"id": "999"}))
            .await
            .map(|_| ()),
        shop.run::<DeleteCategory>(json!({"id": "999"}))
            .await
            .map(|_| ()),
        shop.run::<PlaceProducts>(json!({"id": "999"}))
            .await
            .map(|_| ()),
        shop.run::<EditCategory>(json!({"id": "999", "version": "1"}))
            .await
            .map(|_| ()),
    ] {
        assert_eq!(error.unwrap_err().kind(), "not_found");
    }
}

#[sqlx::test]
async fn the_tree_has_at_most_10_levels(db: PgPool) {
    let shop = shop(&db).await;
    let mut ids = vec![add(&shop, "1", None).await];
    for level in 2..=10 {
        ids.push(add(&shop, &level.to_string(), ids.last().copied()).await);
    }
    let deep = json!({"name": "11", "parent": ids[9].to_string()});
    assert_eq!(
        problems(shop.run::<AddCategory>(deep).await),
        [field("parent", "too_deep")]
    );
    // A branch with 2 levels fits on level 9, but not on level 10.
    let top = add(&shop, "Top", None).await;
    add(&shop, "Inside", Some(top)).await;
    let refused = place(&shop, top, json!({"parent": ids[8].to_string()})).await;
    assert_eq!(refused, Err(vec![field("parent", "too_deep")]));
    place(&shop, top, json!({"parent": ids[7].to_string()}))
        .await
        .unwrap();
}

#[sqlx::test]
async fn a_shop_has_at_most_5000_categories(db: PgPool) {
    let shop = shop(&db).await;
    sqlx::raw_sql(
        "INSERT INTO catalog.category (place, name, description, visible)
         SELECT n, 'C' || n, '', true FROM generate_series(1, 4999) n",
    )
    .execute(&db)
    .await
    .unwrap();
    add(&shop, "Last", None).await;
    let more = shop.run::<AddCategory>(json!({"name": "More"})).await;
    assert_eq!(more.unwrap_err().kind(), "conflict");
}

#[sqlx::test]
async fn hidden_above_means_not_shown(db: PgPool) {
    let shop = shop(&db).await;
    let christmas = add(&shop, "Christmas", None).await;
    let gifts = json!({"name": "Gifts", "parent": christmas.to_string(), "visible": true});
    let gifts = shop.run::<AddCategory>(gifts).await.unwrap().id;
    let seen = async || {
        let gifts = shop.get(&format!("/categories/{gifts}")).await;
        (gifts["visible"].clone(), gifts["shown"].clone())
    };
    assert_eq!(seen().await, (json!(true), json!(false)));
    let show = json!({"id": christmas.to_string(), "version": "1", "visible": true});
    shop.run::<EditCategory>(show).await.unwrap();
    assert_eq!(seen().await, (json!(true), json!(true)));
}

#[sqlx::test]
async fn an_empty_category_is_deleted(db: PgPool) {
    let shop = shop(&db).await;
    let old = add(&shop, "Old", None).await;
    let inside = [
        add(&shop, "A", Some(old)).await,
        add(&shop, "B", Some(old)).await,
    ];
    let product = shop.create(book("B")).await.unwrap().id;
    let put = json!({"id": inside[0].to_string(), "put": [product.to_string()]});
    shop.run::<PlaceProducts>(put).await.unwrap();
    let delete = async |id: i64| {
        shop.run::<DeleteCategory>(json!({"id": id.to_string()}))
            .await
    };
    let refused = delete(old).await;
    let message = format!("{refused:?}");
    assert!(message.contains("must go first: 2"), "{message}");
    assert_eq!(problems(refused), [field("id", "in_use")]);
    for id in inside {
        delete(id).await.unwrap();
    }
    delete(old).await.unwrap();
    assert_eq!(shop.get("/categories").await, json!({"items": []}));
    assert_eq!(shop.read(product).await["name"], "Book");
    let left = shop.get(&format!("/products/{product}/categories")).await;
    assert_eq!(left, json!({"items": []}));
    assert_eq!(
        changes(&shop, inside[0]).await,
        ["created", "products_changed", "deleted"]
    );
}

#[sqlx::test]
async fn a_full_space_between_categories_is_made_free_again(db: PgPool) {
    let shop = shop(&db).await;
    let mut ids = Vec::new();
    for name in ["A", "B", "C"] {
        ids.push(add(&shop, name, None).await);
    }
    let full = "UPDATE catalog.category c SET place = n.n FROM (
                    SELECT id, row_number() OVER (ORDER BY place) n FROM catalog.category) n
                WHERE n.id = c.id";
    sqlx::raw_sql(full).execute(&db).await.unwrap();
    let after = json!({"after": ids[0].to_string()});
    place(&shop, ids[2], after.clone()).await.unwrap();
    assert_eq!(names(&shop, None).await, ["A", "C", "B"]);
    sqlx::raw_sql(full).execute(&db).await.unwrap();
    let mut new = after;
    new["name"] = json!("D");
    shop.run::<AddCategory>(new).await.unwrap();
    assert_eq!(names(&shop, None).await, ["A", "D", "C", "B"]);
}
