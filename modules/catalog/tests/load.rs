//! Loading products from a file. Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use std::sync::Arc;

use catalog::api::{AddProductType, BEFORE_SAVE_PRODUCT, EditAttribute, Product};
use ecomminux_kernel::Module;
use ecomminux_kernel::command::{CommandError, Problems};
use ecomminux_kernel::hook::{Checking, Hook};
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use support::{Shop, book, line_problems, shop, shop_with, t_shirt, text};

fn with(mut product: Value, fields: Value) -> Value {
    let Value::Object(fields) = fields else {
        panic!("{fields}")
    };
    product.as_object_mut().unwrap().extend(fields);
    product
}

fn shirt(key: &str) -> Value {
    with(t_shirt(key), json!({ "key": key }))
}

fn mug(key: &str) -> Value {
    with(book(key), json!({ "key": key }))
}

/// How often something was changed in the shop.
async fn changes(db: &PgPool) -> (i64, i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT sum(version)::bigint FROM catalog.product),
             (SELECT count(*) FROM kernel.change), (SELECT count(*) FROM kernel.audit)",
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// The product without its IDs and versions.
fn content(product: &Value) -> Value {
    let mut product = product.clone();
    let fields = product.as_object_mut().unwrap();
    for field in ["id", "version", "images"] {
        fields.remove(field);
    }
    for option in product["options"].as_array_mut().unwrap() {
        let values = option["values"].as_array().unwrap().iter();
        let values: Vec<_> = values.map(|value| value["value"].clone()).collect();
        *option = json!({"name": option["name"], "values": values});
    }
    for variant in product["variants"].as_array_mut().unwrap() {
        variant.as_object_mut().unwrap().remove("id");
    }
    product
}

fn refused(line: &Value) -> (&str, Vec<(String, String)>) {
    assert_eq!(line["result"], "refused", "{line}");
    (line["code"].as_str().unwrap(), line_problems(line))
}

fn problem(field: &str, code: &str) -> (String, String) {
    (field.to_owned(), code.to_owned())
}

async fn material(shop: &Shop) -> i64 {
    let choices = json!([{"code": "cotton", "name": "Cotton"}, {"code": "wool", "name": "Wool"}]);
    let material = json!({
        "code": "material", "name": "Material", "owner": "product", "kind": "choice",
        "choices": choices,
    });
    shop.add_attribute(material).await.unwrap().id
}

#[sqlx::test]
async fn a_file_fills_an_empty_shop(db: PgPool) {
    let shop = shop(&db).await;
    material(&shop).await;
    let weight = json!({"code": "weight", "name": "Weight", "owner": "variant", "kind": "text"});
    shop.add_attribute(weight).await.unwrap();
    let mut file = Vec::new();
    for n in 0..1000 {
        let mut product = shirt(&format!("P-{n}"));
        product["name"] = json!(format!("Shirt {n}"));
        product["attributes"] = json!({"material": "wool"});
        product["variants"][1]["attributes"] = json!({"weight": format!("{n} g")});
        product["variants"][2]["barcode"] = json!("123");
        product["variants"][3]["archived"] = json!(true);
        product["variants"][3]["delivery"] = json!("virtual");
        if n % 2 == 0 {
            product["state"] = json!("active");
        }
        file.push(product);
    }
    let (results, totals) = shop.load("erp", &file).await;
    assert_eq!(totals, [1000, 0, 0, 0]);
    let mut ids = Vec::new();
    for (n, result) in results.iter().enumerate() {
        let id: i64 = text(&result["id"]).parse().unwrap();
        let expected = json!({
            "line": n + 1, "key": format!("P-{n}"), "result": "added", "id": id.to_string(),
        });
        assert_eq!(*result, expected);
        ids.push(id);
    }
    for n in [0, 1, 99, 100, 101, 998, 999] {
        let is_active = n % 2 == 0;
        let variant = |size: &str, colour: &str| {
            json!({
                "sku": format!("p-{n}-{size}-{colour}").to_lowercase(), "barcode": null,
                "delivery": "shipped", "archived": false, "attributes": {}, "images": [],
                "values": {"Size": size, "Colour": colour}, "for_sale": is_active,
            })
        };
        let mut variants = [
            variant("S", "Blue"),
            variant("S", "Red"),
            variant("M", "Blue"),
            variant("M", "Red"),
        ];
        variants[1]["attributes"] = json!({"weight": format!("{n} g")});
        variants[2]["barcode"] = json!("123");
        variants[3]["archived"] = json!(true);
        variants[3]["for_sale"] = json!(false);
        variants[3]["delivery"] = json!("virtual");
        let expected = json!({
            "state": if is_active { "active" } else { "draft" }, "type": null,
            "name": format!("Shirt {n}"), "description": "Soft cotton",
            "attributes": {"material": "wool"},
            "options": [
                {"name": "Size", "values": ["S", "M"]}, {"name": "Colour", "values": ["Blue", "Red"]},
            ],
            "variants": variants, "keys": {"erp": format!("P-{n}")},
        });
        let product = shop.read(ids[n]).await;
        assert_eq!(content(&product), expected);
        assert_eq!(product["version"], "1");
        let created: &[&str] = if is_active {
            &["created", "activated"]
        } else {
            &["created"]
        };
        assert_eq!(shop.changes(ids[n]).await, created);
        // It can be found by its key.
        let found = shop.get(&format!("/products?source=erp&key=P-{n}")).await;
        assert_eq!(found["items"][0]["id"], ids[n].to_string());
        assert_eq!(found["items"].as_array().unwrap().len(), 1);
    }
    for query in [
        "source=erp&key=p-1",
        "source=shop&key=P-1",
        "source=erp&key=P-1&state=active",
    ] {
        assert_eq!(shop.list(query).await, Vec::<String>::new(), "{query}");
    }

    let before = changes(&db).await;
    let (_, totals) = shop.load("erp", &file).await;
    assert_eq!(totals, [0, 0, 1000, 0]);
    assert_eq!(changes(&db).await, before);

    for n in [3, 4, 5, 100, 500, 501, 502, 700, 800, 999] {
        file[n]["variants"][0]["barcode"] = json!(format!("new {n}"));
    }
    file.extend((0..5).map(|n| mug(&format!("M-{n}"))));
    let (results, totals) = shop.load("erp", &file).await;
    assert_eq!(totals, [5, 10, 990, 0]);
    let changed = results
        .iter()
        .filter(|result| result["result"] == "changed");
    let lines: Vec<_> = changed
        .map(|result| result["line"].as_i64().unwrap())
        .collect();
    assert_eq!(lines, [4, 5, 6, 101, 501, 502, 503, 701, 801, 1000]);
    let after = changes(&db).await;
    assert_eq!(
        (after.0 - before.0, after.1 - before.1, after.2 - before.2),
        (15, 15, 15)
    );
    let product = shop.read(ids[3]).await;
    assert_eq!(product["variants"][0]["barcode"], "new 3");
    assert_eq!(product["variants"][2]["barcode"], "123");
}

/// Each row of the first table in the spec.
#[sqlx::test]
async fn a_product_is_found_by_its_key_or_sku(db: PgPool) {
    let shop = shop(&db).await;
    let by_hand = shop.create(t_shirt("hand")).await.unwrap().id;
    let other = shop.create(book("other")).await.unwrap().id;

    // The key is new, and a SKU belongs to a product without a key.
    let line = json!({"key": "1", "description": "Loaded", "variants": [{"sku": "HAND-s-red "}]});
    assert_eq!(
        shop.load_one("erp", line.clone()).await,
        ("changed".to_owned(), by_hand)
    );
    let product = shop.read(by_hand).await;
    assert_eq!(product["description"], "Loaded");
    assert_eq!(product["name"], "T-shirt");
    assert_eq!(product["variants"].as_array().unwrap().len(), 4);
    assert_eq!(product["variants"][1]["sku"], "hand-s-red");
    assert_eq!(product["keys"], json!({"erp": "1"}));

    // The key is known, and the SKUs are new or of this product.
    let size = json!({"name": "Size", "values": ["L"]});
    let new = json!({"sku": "new", "values": {"Size": "L", "Colour": "Red"}});
    let line = json!({"key": "1", "options": [size], "variants": [new, {"sku": "hand-m-red"}]});
    assert_eq!(
        shop.load_one("erp", line).await,
        ("changed".to_owned(), by_hand)
    );
    assert_eq!(
        shop.read(by_hand).await["variants"]
            .as_array()
            .unwrap()
            .len(),
        5
    );

    // All other cases are refused, and nothing changes.
    let before = shop.read(by_hand).await;
    let taken = |place: usize| problem(&format!("variants[{place}].sku"), "taken");
    let options = json!([{"name": "No", "values": ["1", "2"]}]);
    let two = |key: &str, first: &str, second: &str| {
        json!({"key": key, "name": "X", "options": options, "variants": [
            {"sku": first, "values": {"No": "1"}}, {"sku": second, "values": {"No": "2"}},
        ]})
    };
    let file = [
        json!({"key": "1", "variants": [{"sku": "hand-s-red"}, {"sku": "OTHER"}]}),
        two("2", "free", "new"),
        two("3", "other", "new"),
    ];
    let (results, totals) = shop.load("erp", &file).await;
    assert_eq!(totals, [0, 0, 0, 3]);
    assert_eq!(
        refused(&results[0]),
        (
            "invalid_input",
            vec![
                problem("variants[1].values.Size", "required"),
                problem("variants[1].values.Colour", "required"),
                taken(1),
            ]
        )
    );
    let message = format!("Product {other} has this SKU");
    let messages = results[0]["problems"].as_array().unwrap().iter();
    assert!(
        messages
            .map(|p| text(&p["message"]))
            .any(|text| text == message)
    );
    assert_eq!(refused(&results[1]), ("invalid_input", vec![taken(1)]));
    assert!(text(&results[1]["problems"][0]["message"]).contains(&format!("Product {by_hand} ")));
    assert_eq!(
        refused(&results[2]),
        ("invalid_input", vec![taken(0), taken(1)])
    );
    assert_eq!(shop.read(by_hand).await, before);
    assert_eq!(shop.read(other).await["keys"], json!({}));

    // Two products without a key do not become one.
    shop.create(book("third")).await.unwrap();
    let (results, _) = shop.load("erp", &[two("4", "third", "other")]).await;
    assert_eq!(
        refused(&results[0]),
        ("invalid_input", vec![taken(0), taken(1)])
    );

    // Another source has its own keys. Nothing else is different, so the product stays the same.
    let line = json!({"key": "1", "variants": [{"sku": "new"}]});
    shop.load_one("erp", line.clone()).await;
    assert_eq!(shop.load_one("same-key", line).await.1, by_hand);
    let line = json!({"key": "A", "variants": [{"sku": "new"}]});
    assert_eq!(
        shop.load_one("old-shop", line).await,
        ("unchanged".to_owned(), by_hand)
    );
    let after = shop.read(by_hand).await;
    assert_eq!(
        after["keys"],
        json!({"erp": "1", "old-shop": "A", "same-key": "1"})
    );
    assert_eq!(after["version"], before["version"]);
}

#[sqlx::test]
async fn a_load_changes_only_what_it_contains(db: PgPool) {
    let shop = shop(&db).await;
    material(&shop).await;
    let first = with(
        shirt("a"),
        json!({"attributes": {"material": "wool"}, "state": "active"}),
    );
    let (_, id) = shop.load_one("erp", first).await;
    shop.edit(id, json!({"description": "By hand"}))
        .await
        .unwrap();
    let before = shop.read(id).await;

    // A file without most values. The capital letters of the shop stay.
    let line = json!({
        "key": "a", "options": [{"name": "COLOUR", "values": ["red", "Green"]}, {"name": "size", "values": ["s"]}],
        "variants": [{"sku": "A-S-RED", "values": {"size": "s", "colour": "RED"}},
            {"sku": "a-s-green", "values": {"size": "S", "colour": "green"}}],
    });
    assert_eq!(shop.load_one("erp", line).await, ("changed".to_owned(), id));
    let after = shop.read(id).await;
    for field in ["name", "description", "attributes", "state"] {
        assert_eq!(after[field], before[field], "{field}");
    }
    assert_eq!(after["options"][0], before["options"][0]);
    let colours = after["options"][1]["values"].as_array().unwrap().iter();
    let colours: Vec<_> = colours.map(|value| text(&value["value"])).collect();
    assert_eq!(colours, ["Blue", "Red", "Green"]);
    assert_eq!(
        after["variants"].as_array().unwrap()[..4],
        before["variants"].as_array().unwrap()[..]
    );
    assert_eq!(
        after["variants"][4]["values"],
        json!({"Size": "S", "Colour": "Green"})
    );

    // The file wins over staff, also when the file itself has not changed.
    let line = json!({"key": "a", "description": "From the file"});
    shop.load_one("erp", line.clone()).await;
    shop.edit(id, json!({"description": "By hand", "name": "By hand"}))
        .await
        .unwrap();
    assert_eq!(
        shop.load_one("erp", line.clone()).await,
        ("changed".to_owned(), id)
    );
    let product = shop.read(id).await;
    assert_eq!(
        (&product["description"], &product["name"]),
        (&json!("From the file"), &json!("By hand"))
    );
    // An edit of something else does not lead to a new version.
    shop.edit(id, json!({"name": "Again"})).await.unwrap();
    let before = shop.version(id).await;
    assert_eq!(
        shop.load_one("erp", line).await,
        ("unchanged".to_owned(), id)
    );
    assert_eq!(shop.version(id).await, before);

    // It can empty what it names.
    let line = json!({"key": "a", "description": "", "attributes": {"material": null},
        "variants": [{"sku": "a-s-red", "archived": true, "barcode": ""}]});
    shop.load_one("erp", line).await;
    let product = shop.read(id).await;
    assert_eq!(
        (&product["description"], &product["attributes"]),
        (&json!(""), &json!({}))
    );
    assert_eq!(product["variants"][1]["archived"], true);
}

#[sqlx::test]
async fn every_mistake_is_named_with_its_line(db: PgPool) {
    let shop = shop(&db).await;
    material(&shop).await;
    let (_, known) = shop.load_one("erp", shirt("known")).await;
    let before = shop.read(known).await;
    let values = |name: &str| json!({ "name": name, "values": ["1"] });
    let many: Vec<_> = (0..199).map(|n| n.to_string()).collect();
    let cases = [
        (
            json!({"key": "", "name": "A"}),
            vec![problem("key", "invalid")],
        ),
        (json!({"name": "A"}), vec![problem("key", "required")]),
        (
            json!({"key": "a", "source": "x"}),
            vec![problem("source", "unknown_field")],
        ),
        (
            json!({"key": "b"}),
            vec![problem("name", "required"), problem("variants", "required")],
        ),
        (
            json!({"key": "c", "name": "C", "variants": [{"sku": "c", "values": {"Size": "S"}}, {}]}),
            vec![problem("variants[1].sku", "required")],
        ),
        (
            json!({"key": "d", "name": " ", "attributes": {"material": "silk", "brand": "x"},
                "variants": [{"sku": "d", "delivery": "pigeon"}]}),
            vec![
                problem("name", "required"),
                problem("attributes.brand", "unknown"),
                problem("attributes.material", "unknown"),
                problem("variants[0].delivery", "unknown"),
            ],
        ),
        (
            json!({"key": "e", "name": "E", "state": "archived"}),
            vec![problem("state", "invalid")],
        ),
        (
            json!({"key": "f", "name": "F", "state": "active", "variants": [{"sku": "f", "archived": true}]}),
            vec![problem("variants", "required")],
        ),
        // The fields have the places of the file, and not those in the product.
        (
            json!({"key": "known", "options": [values("Fit"), {"name": "Colour", "values": ["Red", "Pink", "pink"]}],
                "variants": [{"sku": "known-s-red"}, {"sku": "KNOWN-S-RED"}]}),
            vec![
                problem("options[1].values[2]", "repeated"),
                problem("variants[1].sku", "repeated"),
                problem("variants[1].values.Fit", "required"),
                problem("variants", "required"),
            ],
        ),
        (
            json!({"key": "known", "options": [{"name": "Colour", "values": many}]}),
            vec![problem("options[0].values", "too_many")],
        ),
        (
            json!({"key": "known", "options": [values("1"), values("2"), values("3"), values("4")]}),
            vec![problem("options", "too_many")],
        ),
        // The other program has renamed a SKU, so the values are there twice.
        (
            json!({"key": "known", "variants": [{"sku": "renamed", "values": {"Size": "S", "Colour": "Red"}}]}),
            vec![problem("variants[0].values", "repeated")],
        ),
    ];
    for (line, expected) in cases {
        let (results, totals) = shop.load("erp", std::slice::from_ref(&line)).await;
        assert_eq!(totals, [0, 0, 0, 1], "{line}");
        assert_eq!(refused(&results[0]), ("invalid_input", expected), "{line}");
    }
    assert_eq!(shop.read(known).await, before);

    // The others are saved. The first one with a SKU gets it.
    let mut file: Vec<_> = (0..250).map(|n| mug(&format!("G-{n}"))).collect();
    file[7]["attributes"] = json!({"material": "silk"});
    file[120]["variants"][0]["sku"] = json!("g-119");
    file[249] = mug("G-3");
    let (results, totals) = shop.load("erp", &file).await;
    assert_eq!(totals, [247, 0, 0, 3]);
    assert_eq!(
        refused(&results[7]).1,
        [problem("attributes.material", "unknown")]
    );
    assert_eq!(
        refused(&results[120]).1,
        [problem("variants[0].sku", "taken")]
    );
    assert_eq!(results[249]["code"], "repeated_key");
    assert_eq!(results[249]["detail"], "line 4 has the same key");
}

#[sqlx::test]
async fn an_archived_product_stays_as_it_is(db: PgPool) {
    let shop = shop(&db).await;
    let (_, id) = shop.load_one("erp", shirt("a")).await;
    shop.set_state(id, "archived").await.unwrap();
    let version = shop.version(id).await;
    let same = shirt("a");
    let new = json!({"key": "a", "state": "active"});
    let by_sku = json!({"key": "b", "name": "B", "variants": [{"sku": "a-s-red"}]});
    for (source, line) in [("erp", same.clone()), ("erp", new), ("other", by_sku)] {
        let (results, _) = shop.load(source, &[line]).await;
        assert_eq!(results[0]["code"], "conflict", "{results:?}");
    }
    assert_eq!(shop.version(id).await, version);
    let found = shop.get("/products?source=erp&key=a").await;
    assert_eq!(found["items"][0]["state"], "archived");
    // Staff bring it back, and the next load works again.
    shop.set_state(id, "draft").await.unwrap();
    assert_eq!(
        shop.load_one("erp", same).await,
        ("unchanged".to_owned(), id)
    );
}

#[sqlx::test]
async fn the_state_can_come_from_the_file(db: PgPool) {
    let shop = shop(&db).await;
    let state = |state: &str| json!({"key": "a", "state": state});
    let (_, id) = shop.load_one("erp", mug("a")).await;
    for (line, result, change) in [
        (state("active"), "changed", Some("activated")),
        (state("active"), "unchanged", None),
        (
            with(mug("a"), json!({"state": "active"})),
            "unchanged",
            None,
        ),
        (state("draft"), "changed", Some("made_draft")),
    ] {
        let before = shop.changes(id).await.len();
        assert_eq!(shop.load_one("erp", line.clone()).await.0, result, "{line}");
        let new = shop.changes(id).await.split_off(before);
        assert_eq!(new, change.into_iter().collect::<Vec<_>>());
    }
    let both = json!({"key": "a", "state": "active", "name": "New"});
    shop.load_one("erp", both).await;
    assert_eq!(shop.changes(id).await[3..], ["edited", "activated"]);
    // An active product needs its required attributes, here too.
    let material = material(&shop).await;
    shop.run::<EditAttribute>(
        json!({"id": material.to_string(), "version": "1", "required": true}),
    )
    .await
    .unwrap();
    let (results, _) = shop
        .load("erp", &[with(mug("b"), json!({"state": "active"}))])
        .await;
    assert_eq!(
        refused(&results[0]).1,
        [problem("attributes.material", "required")]
    );
}

#[sqlx::test]
async fn a_type_gives_its_options(db: PgPool) {
    let shop = shop(&db).await;
    let options = json!([{"name": "Size", "values": ["40", "41"]}]);
    let shoes = json!({"name": "Shoes", "options": options, "delivery": "virtual"});
    let shoes = shop.run::<AddProductType>(shoes).await.unwrap().id;
    let line = json!({"key": "a", "name": "Boot", "type": shoes.to_string(),
        "variants": [{"sku": "a", "values": {"Size": "41"}}]});
    let (_, id) = shop.load_one("erp", line.clone()).await;
    let product = shop.read(id).await;
    assert_eq!(product["type"], shoes.to_string());
    assert_eq!(product["options"][0]["values"][1]["value"], "41");
    assert_eq!(product["variants"][0]["delivery"], "virtual");
    assert_eq!(shop.load_one("erp", line).await.0, "unchanged");
    let (results, _) = shop
        .load("erp", &[with(mug("b"), json!({"type": "99"}))])
        .await;
    assert_eq!(refused(&results[0]).1, [problem("type", "unknown")]);
}

/// The first line gets the SKU, also when it has more to do than the second one.
#[sqlx::test]
async fn the_first_line_with_a_sku_gets_it(db: PgPool) {
    let shop = shop(&db).await;
    let pair = |n: usize| {
        let mut second = mug(&format!("second-{n}"));
        second["variants"][0]["sku"] = json!(format!("FIRST-{n}-m-red"));
        [shirt(&format!("first-{n}")), second]
    };
    let file: Vec<_> = (0..40).flat_map(pair).collect();
    let (results, totals) = shop.load("erp", &file).await;
    assert_eq!(totals, [40, 0, 0, 40]);
    assert!(
        results
            .iter()
            .step_by(2)
            .all(|line| line["result"] == "added")
    );
}

/// Several callers load the same new product at the same moment. One adds it, and nobody is refused.
#[sqlx::test]
async fn the_same_new_product_is_added_once(db: PgPool) {
    let shop = Arc::new(shop(&db).await);
    for n in 0..30 {
        let load = |_| {
            let shop = Arc::clone(&shop);
            tokio::spawn(async move { shop.load("erp", &[shirt(&format!("P-{n}"))]).await })
        };
        let loads: Vec<_> = (0..4).map(load).collect();
        let mut sum = [0; 4];
        for load in loads {
            let (results, totals) = load.await.unwrap();
            assert_eq!(totals[3], 0, "{results:?}");
            for (sum, own) in sum.iter_mut().zip(totals) {
                *sum += own;
            }
        }
        assert_eq!(sum, [1, 0, 3, 0]);
    }
}

struct NoJokes;

impl Module for NoJokes {
    fn name(&self) -> &'static str {
        "no_jokes"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["catalog"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::check(&BEFORE_SAVE_PRODUCT, is_serious)]
    }
}

async fn is_serious(checking: Checking<'_, Product>) -> Result<(), CommandError> {
    let mut problems = Problems::default();
    let is_serious = !checking.input.name.contains("joke");
    problems.check(is_serious, "name", "joke", "No jokes");
    problems.into_result()
}

#[sqlx::test]
async fn other_modules_can_refuse_a_product(db: PgPool) {
    let shop = shop_with(&db, vec![Box::new(NoJokes)]).await;
    let file = [
        mug("a"),
        with(mug("b"), json!({"name": "A joke"})),
        mug("c"),
    ];
    let (results, totals) = shop.load("erp", &file).await;
    assert_eq!(totals, [2, 0, 0, 1]);
    assert_eq!(
        refused(&results[1]),
        ("invalid_input", vec![problem("name", "joke")])
    );
    let line = json!({"key": "a", "name": "Also a joke"});
    assert_eq!(shop.load("erp", &[line]).await.1, [0, 0, 0, 1]);
}
