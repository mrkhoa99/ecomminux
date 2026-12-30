//! Staff define kinds of products. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use catalog::api::{AddProductType, EditProductType, SavedProductType};
use ecomminux_kernel::command::CommandError;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, book, field, problems, shop, text};

type Saved = Result<SavedProductType, CommandError>;

async fn add(shop: &Shop, json: Value) -> Saved {
    shop.run::<AddProductType>(json).await
}

async fn read(shop: &Shop, id: i64) -> Value {
    shop.get(&format!("/product-types/{id}")).await
}

/// Edits the newest version.
async fn edit(shop: &Shop, id: i64, mut json: Value) -> Saved {
    json["id"] = json!(id.to_string());
    json["version"] = read(shop, id).await["version"].clone();
    shop.run::<EditProductType>(json).await
}

/// A shop with the attributes sole and material of products, width of variants, and alcohol, which is
/// required. The type Shoes has the first three.
async fn with_shoes(db: &PgPool) -> (Shop, i64) {
    let shop = shop(db).await;
    for (code, owner, required) in [
        ("sole", "product", false),
        ("material", "product", false),
        ("width", "variant", false),
        ("alcohol", "product", true),
    ] {
        let attribute = json!({"code": code, "name": code, "owner": owner, "kind": "text", "required": required});
        shop.add_attribute(attribute).await.unwrap();
    }
    let shoes = json!({
        "name": " Shoes ", "attributes": ["sole", "material", "width"],
        "options": [{"name": "Size", "values": ["36", " 37 "]}],
    });
    let shoes = add(&shop, shoes).await.unwrap().id;
    (shop, shoes)
}

/// The attributes have the IDs 1 to 4, in the order of `with_shoes`.
const SOLE: i64 = 1;

fn shoe(kind: i64, sku: &str) -> Value {
    json!({
        "name": "Boot", "type": kind.to_string(),
        "variants": [{"sku": sku, "values": {"Size": "36"}}],
    })
}

fn conflict<T: std::fmt::Debug>(result: Result<T, CommandError>) {
    assert!(
        matches!(result, Err(CommandError::Conflict(_))),
        "{result:?}"
    );
}

#[sqlx::test]
async fn a_type_is_made_and_listed(db: PgPool) {
    let (shop, shoes) = with_shoes(&db).await;
    let plain = add(&shop, json!({"name": "Plain"})).await.unwrap().id;
    let page = shop.get("/product-types").await;
    let items = page["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0], read(&shop, shoes).await);
    assert_eq!(items[1], read(&shop, plain).await);
    let mut shown = items[0].clone();
    shown.as_object_mut().unwrap().remove("id");
    let expected = json!({
        "version": "1", "name": "Shoes", "attributes": ["sole", "material", "width"],
        "options": [{"name": "Size", "values": ["36", "37"]}],
        "delivery": "shipped", "archived": false,
    });
    assert_eq!(shown, expected);
    assert_eq!(items[1]["attributes"], json!([]));
    assert_eq!(items[1]["options"], json!([]));
    assert_eq!(
        shop.changes_of("catalog.product_type", shoes).await,
        ["created"]
    );
}

#[sqlx::test]
async fn all_problems_of_a_type_are_named(db: PgPool) {
    let (shop, _) = with_shoes(&db).await;
    let wrong = json!({
        "name": "SHOES", "attributes": ["sole", "nothing", "sole"], "delivery": "pigeon",
        "options": [
            {"name": "Size", "values": ["36", "36"]}, {"name": "size", "values": []},
        ],
    });
    let mut found = problems(add(&shop, wrong).await);
    found.sort();
    let mut expected = vec![
        field("name", "taken"),
        field("attributes[1]", "unknown"),
        field("attributes[2]", "repeated"),
        field("delivery", "unknown"),
        field("options[0].values[1]", "repeated"),
        field("options[1].name", "repeated"),
        field("options[1].values", "required"),
    ];
    expected.sort();
    assert_eq!(found, expected);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM catalog.product_type")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(count, 1);

    // An archived attribute cannot be added.
    shop.edit_attribute(SOLE, json!({"archived": true}))
        .await
        .unwrap();
    let hats = json!({"name": "Hats", "attributes": ["sole"]});
    assert_eq!(
        problems(add(&shop, hats).await),
        [field("attributes[0]", "unknown")]
    );
}

#[sqlx::test]
async fn a_shop_has_at_most_500_types(db: PgPool) {
    let shop = shop(&db).await;
    sqlx::raw_sql(
        "INSERT INTO catalog.product_type (name, attributes, options, delivery)
         SELECT 'T' || n, '{}', '[]', 'shipped' FROM generate_series(1, 499) n",
    )
    .execute(&db)
    .await
    .unwrap();
    add(&shop, json!({"name": "The last"})).await.unwrap();
    conflict(add(&shop, json!({"name": "One more"})).await);
}

#[sqlx::test]
async fn a_new_product_gets_what_its_type_has(db: PgPool) {
    let (shop, shoes) = with_shoes(&db).await;
    edit(&shop, shoes, json!({"delivery": "virtual"}))
        .await
        .unwrap();
    let id = shop.create(shoe(shoes, "A")).await.unwrap().id;
    let boot = shop.read(id).await;
    assert_eq!(boot["type"], shoes.to_string());
    assert_eq!(boot["options"][0]["name"], "Size");
    assert_eq!(boot["options"][0]["values"].as_array().unwrap().len(), 2);
    assert_eq!(boot["variants"][0]["delivery"], "virtual");

    // Its own options and delivery win.
    let mut own = book("B");
    own["type"] = json!(shoes.to_string());
    own["options"] = json!([]);
    own["variants"][0]["delivery"] = json!("shipped");
    let own = shop.create(own).await.unwrap().id;
    let shown = shop.read(own).await;
    assert_eq!(shown["options"], json!([]));
    assert_eq!(shown["variants"][0]["delivery"], "shipped");

    // A later variant gets the delivery too, and the others keep theirs.
    let more = json!({"variants": [{"sku": "A2", "values": {"Size": "37"}}]});
    shop.edit(id, more).await.unwrap();
    assert_eq!(shop.read(id).await["variants"][1]["delivery"], "virtual");

    // Without a type, nothing changes.
    let plain = shop.create(book("C")).await.unwrap().id;
    let plain = shop.read(plain).await;
    assert_eq!(plain["type"], Value::Null);
    assert_eq!(plain["variants"][0]["delivery"], "shipped");
}

#[sqlx::test]
async fn a_product_has_only_values_of_its_type(db: PgPool) {
    let (shop, shoes) = with_shoes(&db).await;
    let mut boot = shoe(shoes, "A");
    boot["attributes"] = json!({"sole": "rubber", "alcohol": "5"});
    boot["variants"][0]["attributes"] = json!({"width": "wide"});
    let unknown = [field("attributes.alcohol", "unknown")];
    assert_eq!(problems(shop.create(boot.clone()).await), unknown);
    boot["attributes"] = json!({"sole": "rubber"});
    let id = shop.create(boot).await.unwrap().id;
    let alcohol = json!({"attributes": {"alcohol": "5"}});
    assert_eq!(problems(shop.edit(id, alcohol).await), unknown);
    let shown = shop.read(id).await;
    assert_eq!(shown["attributes"], json!({"sole": "rubber"}));
    assert_eq!(shown["variants"][0]["attributes"], json!({"width": "wide"}));

    // The same holds for variants.
    let bags = add(&shop, json!({"name": "Bags"})).await.unwrap().id;
    let mut bag = book("BAG");
    bag["type"] = json!(bags.to_string());
    bag["variants"][0]["attributes"] = json!({"width": "wide"});
    assert_eq!(
        problems(shop.create(bag).await),
        [field("variants[0].attributes.width", "unknown")]
    );
}

#[sqlx::test]
async fn only_required_attributes_of_the_type_count(db: PgPool) {
    let (shop, shoes) = with_shoes(&db).await;
    let boot = shop.create(shoe(shoes, "A")).await.unwrap().id;
    shop.set_state(boot, "active").await.unwrap();
    let wines = json!({"name": "Wines", "attributes": ["alcohol"]});
    let wines = add(&shop, wines).await.unwrap().id;
    let mut wine = book("W");
    wine["type"] = json!(wines.to_string());
    let missing = [field("attributes.alcohol", "required")];
    for product in [wine, book("PLAIN")] {
        let id = shop.create(product).await.unwrap().id;
        assert_eq!(problems(shop.set_state(id, "active").await), missing);
    }

    // The active boot becomes a wine.
    let wine = json!({"type": wines.to_string()});
    assert_eq!(problems(shop.edit(boot, wine.clone()).await), missing);
    let mut complete = wine;
    complete["attributes"] = json!({"alcohol": "12"});
    shop.edit(boot, complete).await.unwrap();
}

#[sqlx::test]
async fn a_type_that_gets_a_required_attribute_keeps_its_products_on_sale(db: PgPool) {
    let (shop, shoes) = with_shoes(&db).await;
    let id = shop.create(shoe(shoes, "A")).await.unwrap().id;
    shop.set_state(id, "active").await.unwrap();
    let all = json!({"attributes": ["sole", "material", "width", "alcohol"]});
    edit(&shop, shoes, all).await.unwrap();
    shop.edit(id, json!({"name": "New name"})).await.unwrap();
    assert_eq!(shop.read(id).await["state"], "active");
    let new = shop.create(shoe(shoes, "B")).await.unwrap().id;
    assert_eq!(
        problems(shop.set_state(new, "active").await),
        [field("attributes.alcohol", "required")]
    );
}

#[sqlx::test]
async fn a_product_gets_another_type(db: PgPool) {
    let (shop, shoes) = with_shoes(&db).await;
    let mut product = book("A");
    product["attributes"] = json!({"alcohol": "5", "sole": "rubber"});
    let id = shop.create(product).await.unwrap().id;
    let kind = shoes.to_string();
    match shop.edit(id, json!({"type": kind})).await {
        Err(CommandError::Invalid(problems)) => {
            let list: Vec<_> = problems.iter().collect();
            assert_eq!(list.len(), 1);
            assert_eq!((list[0].field.as_str(), list[0].code), ("type", "in_use"));
            assert!(
                list[0].message.ends_with(": alcohol"),
                "{}",
                list[0].message
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(shop.read(id).await["type"], Value::Null);
    let both = json!({"type": kind, "attributes": {"alcohol": null}});
    shop.edit(id, both).await.unwrap();
    let shown = shop.read(id).await;
    assert_eq!(shown["type"], json!(kind));
    assert_eq!(shown["attributes"], json!({"sole": "rubber"}));
    // The options come only with a new product.
    assert_eq!(shown["options"], json!([]));
    assert_eq!(shop.changes(id).await, ["created", "edited"]);

    // The same type again is no change.
    shop.edit(id, json!({"type": kind})).await.unwrap();
    assert_eq!(shown["version"], shop.read(id).await["version"]);
    let unknown = [field("type", "unknown")];
    assert_eq!(
        problems(shop.edit(id, json!({"type": "99"})).await),
        unknown
    );
    assert_eq!(problems(shop.create(shoe(99, "B")).await)[0], unknown[0]);
}

#[sqlx::test]
async fn a_hidden_value_does_not_come_back_in_another_type(db: PgPool) {
    let (shop, shoes) = with_shoes(&db).await;
    let bags = add(&shop, json!({"name": "Bags"})).await.unwrap().id;
    let bag = json!({"type": bags.to_string()});
    let mut on_product = shoe(shoes, "A");
    on_product["attributes"] = json!({"sole": "rubber"});
    let mut on_variant = shoe(shoes, "B");
    on_variant["variants"][0]["attributes"] = json!({"width": "wide"});
    for (attribute, product) in [(SOLE, on_product), (3, on_variant)] {
        let id = shop.create(product).await.unwrap().id;
        let archived = json!({"archived": true});
        shop.edit_attribute(attribute, archived).await.unwrap();
        let refused = [field("type", "in_use")];
        assert_eq!(problems(shop.edit(id, bag.clone()).await), refused);
    }
    let empty = shop.create(shoe(shoes, "C")).await.unwrap().id;
    shop.edit(empty, bag).await.unwrap();
}

#[sqlx::test]
async fn a_type_changes_with_its_products(db: PgPool) {
    let (shop, shoes) = with_shoes(&db).await;
    let mut boot = shoe(shoes, "A");
    boot["attributes"] = json!({"sole": "rubber"});
    let id = shop.create(boot).await.unwrap().id;
    let mut wide = shoe(shoes, "B");
    wide["variants"][0]["attributes"] = json!({"width": "wide"});
    shop.create(wide).await.unwrap();
    // This one has no type, so it does not count.
    let mut other = book("C");
    other["attributes"] = json!({"sole": "rubber"});
    shop.create(other).await.unwrap();

    // A new attribute can be used at once.
    let water = json!({"code": "waterproof", "name": "W", "owner": "product", "kind": "yes_no"});
    shop.add_attribute(water).await.unwrap();
    let more = json!({"attributes": ["sole", "material", "width", "waterproof"]});
    edit(&shop, shoes, more).await.unwrap();
    let dry = json!({"attributes": {"waterproof": true}});
    shop.edit(id, dry).await.unwrap();

    for (left, count) in [
        (json!(["material", "width", "waterproof"]), 1),
        (json!(["material", "waterproof"]), 2),
    ] {
        match edit(&shop, shoes, json!({"attributes": left})).await {
            Err(CommandError::Invalid(problems)) => {
                let list: Vec<_> = problems.iter().collect();
                assert_eq!(
                    (list[0].field.as_str(), list[0].code),
                    ("attributes", "in_use")
                );
                let end = format!(": {count}");
                assert!(list[0].message.ends_with(&end), "{}", list[0].message);
            }
            other => panic!("{other:?}"),
        }
    }
    // Nobody has a value for material.
    let without = json!({"attributes": ["sole", "width", "waterproof"]});
    edit(&shop, shoes, without).await.unwrap();

    // Options and delivery are only for new products.
    let before = shop.read(id).await;
    let new = json!({"name": "Footwear", "options": [{"name": "EU", "values": ["40"]}], "delivery": "virtual"});
    edit(&shop, shoes, new).await.unwrap();
    assert_eq!(shop.read(id).await, before);
    assert_eq!(read(&shop, shoes).await["name"], "Footwear");
}

#[sqlx::test]
async fn a_type_is_archived_and_restored(db: PgPool) {
    let (shop, shoes) = with_shoes(&db).await;
    let id = shop.create(shoe(shoes, "A")).await.unwrap().id;
    let old = json!({"id": shoes.to_string(), "version": "1", "archived": true});
    // Somebody else has changed it in the meantime.
    edit(&shop, shoes, json!({"name": "Boots"})).await.unwrap();
    conflict(shop.run::<EditProductType>(old).await);
    edit(&shop, shoes, json!({"name": "Shoes"})).await.unwrap();
    edit(&shop, shoes, json!({"archived": true})).await.unwrap();

    let names = |page: Value| -> Vec<String> {
        let items = page["items"].as_array().unwrap().iter();
        items.map(|item| text(&item["name"])).collect()
    };
    assert!(names(shop.get("/product-types").await).is_empty());
    let archived = shop.get("/product-types?archived=true").await;
    assert_eq!(names(archived), ["Shoes"]);

    assert_eq!(
        problems(shop.create(shoe(shoes, "B")).await)[0],
        field("type", "unknown")
    );
    // Its products still work.
    let sole = json!({"type": shoes.to_string(), "attributes": {"sole": "rubber"}});
    shop.edit(id, sole).await.unwrap();
    assert_eq!(
        problems(add(&shop, json!({"name": "shoes"})).await),
        [field("name", "taken")]
    );
    conflict(edit(&shop, shoes, json!({"name": "New"})).await);
    conflict(edit(&shop, shoes, json!({"archived": false, "name": "New"})).await);
    let restored = edit(&shop, shoes, json!({"archived": false}))
        .await
        .unwrap();
    // Nothing changes, so there is no new version.
    let same = edit(&shop, shoes, json!({"name": "Shoes"})).await.unwrap();
    assert_eq!(same, restored);
    assert_eq!(
        shop.changes_of("catalog.product_type", shoes).await,
        ["created", "edited", "edited", "archived", "restored"]
    );
    shop.create(shoe(shoes, "B")).await.unwrap();
}

#[sqlx::test]
async fn products_are_listed_by_type(db: PgPool) {
    let (shop, shoes) = with_shoes(&db).await;
    let mut ids = Vec::new();
    for n in 0..4 {
        let mut product = shoe(shoes, &format!("S{n}"));
        product["name"] = json!(format!("Boot {n}"));
        ids.push(shop.create(product).await.unwrap().id);
    }
    shop.create(book("BOOK")).await.unwrap();
    shop.set_state(ids[1], "active").await.unwrap();
    shop.set_state(ids[2], "archived").await.unwrap();
    let list = |query: &str| {
        let query = format!("type={shoes}{query}");
        let shop = &shop;
        async move { shop.list(&query).await }
    };
    assert_eq!(list("").await, ["Boot 0", "Boot 1", "Boot 3"]);
    assert_eq!(list("&state=active").await, ["Boot 1"]);
    assert_eq!(list("&state=archived").await, ["Boot 2"]);
    let page = shop.get(&format!("/products?type={shoes}&limit=2")).await;
    let after = format!("&limit=2&after={}", text(&page["next"]));
    assert_eq!(list(&after).await, ["Boot 3"]);
}

#[sqlx::test]
async fn products_are_found_by_their_name(db: PgPool) {
    let shop = shop(&db).await;
    let names = [
        "Crème Brûlée Set",
        "Blue T-Shirt",
        "Red t-shirt, large",
        "Straßen-Schild 5.5",
        "Shirt 'O''Neil' & (co):*",
        "Old shirt",
    ];
    let mut ids = Vec::new();
    for (n, name) in names.iter().enumerate() {
        let product = json!({"name": name, "variants": [{"sku": format!("N-{n}")}]});
        ids.push(shop.create(product).await.unwrap().id);
    }
    shop.set_state(ids[1], "active").await.unwrap();
    shop.set_state(ids[5], "archived").await.unwrap();
    for (find, found) in [
        ("shirt", vec![1, 2, 4]),
        ("SHI", vec![1, 2, 4]),
        ("shirt t", vec![1, 2]),
        ("shirt red", vec![2]),
        // The words may be in any order, but all of them must be there.
        ("shirt green", vec![]),
        ("hirt", vec![]),
        ("creme BRULEE", vec![0]),
        ("crème", vec![0]),
        ("strassen", vec![3]),
        ("5.5", vec![3]),
        // Signs with a meaning for the database are only signs.
        ("o'neil (co):*", vec![4]),
        ("shirt | blue", vec![1]),
        ("!shirt", vec![1, 2, 4]),
        ("\\", vec![]),
        ("", vec![]),
        ("shirt&state=active", vec![1]),
        ("shirt&state=archived", vec![5]),
        ("shirt&type=1", vec![]),
    ] {
        let expected: Vec<_> = found.iter().map(|&n| names[n]).collect();
        assert_eq!(shop.list(&format!("find={find}")).await, expected, "{find}");
    }
    let page = shop.get("/products?find=shirt&limit=2").await;
    let after = format!("find=shirt&limit=2&after={}", text(&page["next"]));
    assert_eq!(shop.list(&after).await, [names[4]]);

    let new_name = json!({"name": "Blue jacket"});
    shop.edit(ids[1], new_name).await.unwrap();
    assert_eq!(shop.list("find=blue shirt").await, [""; 0]);
    assert_eq!(shop.list("find=jacket").await, ["Blue jacket"]);
}
