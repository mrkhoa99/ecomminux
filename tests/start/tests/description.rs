//! The description of the API of a shop with all modules.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod all_modules;

use std::collections::{BTreeMap, BTreeSet};

use all_modules::shop;
use ecomminux_http::{Api, Audience};
use serde_json::{Map, Value};

fn describe(audience: Audience) -> Value {
    Api::new(&shop()).unwrap().describe(audience)
}

/// Such as `GET /v1/admin/sales/orders`, and what is said about it.
fn operations(all: &Value) -> Vec<(String, &Value)> {
    let paths = all["paths"].as_object().unwrap().iter();
    let operations = paths.flat_map(|(address, path)| {
        let path = path.as_object().unwrap().iter();
        path.map(move |(method, one)| (format!("{} {address}", method.to_uppercase()), one))
    });
    operations.collect()
}

/// Every object inside.
fn each<'a>(value: &'a Value, see: &mut impl FnMut(&'a Map<String, Value>)) {
    match value {
        Value::Object(object) => {
            see(object);
            object.values().for_each(|value| each(value, see));
        }
        Value::Array(all) => all.iter().for_each(|value| each(value, see)),
        _ => {}
    }
}

#[test]
fn every_request_is_described() {
    let known = Api::new(&shop()).unwrap().requests();
    let known = known
        .into_iter()
        .map(|(method, address, _)| format!("{} {address}", format!("{method:?}").to_uppercase()));
    let all = describe(Audience::Everybody);
    let described = operations(&all).into_iter().map(|(name, _)| name);
    assert_eq!(
        described.collect::<BTreeSet<_>>(),
        known.collect::<BTreeSet<_>>()
    );
    assert_eq!(all, describe(Audience::Everybody), "it is always the same");
}

#[test]
fn the_public_one_says_nothing_about_staff() {
    let all = describe(Audience::Public);
    assert!(operations(&all).len() > 30);
    let text = all.to_string();
    assert!(!text.contains("/admin/") && !text.contains("x-permission"));
}

/// Tools make functions and types from them.
#[test]
fn names_are_good_for_a_client() {
    let all = describe(Audience::Everybody);
    let operations = operations(&all);
    let names: BTreeSet<_> = operations
        .iter()
        .map(|(_, one)| one["operationId"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), operations.len(), "a name comes twice");
    let types = all["components"]["schemas"].as_object().unwrap();
    // `schemars` adds a digit if a module has two types with one name, and then a new type can change the names of others.
    // Give one of them `#[schemars(rename = "...")]`.
    let twice: Vec<_> = types
        .keys()
        .filter(|name| {
            let name = name.strip_suffix("Input").unwrap_or(name);
            name.ends_with(|end: char| end.is_ascii_digit())
        })
        .collect();
    assert!(twice.is_empty(), "{twice:?}");
    each(&all, &mut |object| {
        if let Some(link) = object.get("$ref").and_then(Value::as_str) {
            let place = link.strip_prefix('#').unwrap();
            assert!(all.pointer(place).is_some(), "{link}");
        }
    });
}

#[test]
fn nothing_is_a_large_number_or_has_no_type() {
    let all = describe(Audience::Everybody);
    each(&all, &mut |object| {
        if object.get("type").is_some_and(|kind| kind == "integer") {
            let format = object
                .get("format")
                .and_then(Value::as_str)
                .unwrap_or_default();
            assert!(!format.ends_with("64"), "{object:?}");
        }
    });
    for (name, one) in operations(&all) {
        for field in one["parameters"].as_array().unwrap() {
            let schema = &field["schema"];
            let words = ["type", "$ref", "anyOf", "oneOf", "enum", "allOf"];
            assert!(
                words.iter().any(|word| schema.get(word).is_some()),
                "{name}: {field}"
            );
        }
        if name.starts_with("GET") {
            // Every field of an address is known, so none of them is hidden in a form of the input.
            assert!(one.get("requestBody").is_none(), "{name}");
        }
    }
}

/// (request, name, the whole field) for each field after the `?` of an address.
fn questions(all: &Value) -> Vec<(String, String, Value)> {
    let mut found = Vec::new();
    for (request, one) in operations(all) {
        for field in one["parameters"].as_array().unwrap() {
            if field["in"] == "query" {
                let name = field["name"].as_str().unwrap();
                found.push((request.clone(), name.to_owned(), field.clone()));
            }
        }
    }
    assert!(found.len() > 150, "{}", found.len());
    found
}

/// The schema behind a link.
fn open<'a>(all: &'a Value, schema: &'a Value) -> &'a Value {
    match schema.get("$ref").and_then(Value::as_str) {
        Some(link) => open(all, all.pointer(&link[1..]).unwrap()),
        None => schema,
    }
}

#[test]
fn every_request_says_what_it_does() {
    let all = describe(Audience::Everybody);
    let mut wrong = Vec::new();
    let mut known = BTreeMap::new();
    for (request, one) in operations(&all) {
        let does = one["summary"].as_str().unwrap_or_default();
        let is_sentence = does.starts_with(|first: char| first.is_ascii_uppercase())
            && does.contains(' ')
            && !does.ends_with('.')
            && (10..=160).contains(&does.len());
        if !is_sentence {
            wrong.push(format!("{request}: {does}"));
        }
        // Somebody who chooses by the sentence must see a difference. Staff and customers sign in in the same way.
        let side = request.contains("/admin/");
        if let Some(other) = known.insert((side, does.to_owned()), request.clone()) {
            wrong.push(format!("{request} and {other}: {does}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn every_field_of_an_address_is_explained() {
    let all = describe(Audience::Everybody);
    let mut wrong = Vec::new();
    for (request, one) in operations(&all) {
        for field in one["parameters"].as_array().unwrap() {
            let schema = &field["schema"];
            let said = field.get("description").or(schema.get("description"));
            let is_read = request.starts_with("GET");
            if is_read && said.and_then(Value::as_str).is_none_or(str::is_empty) {
                wrong.push(format!("{request}: {}", field["name"]));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Who knows one list can guess the others.
#[test]
fn one_idea_has_one_name_and_one_type() {
    const OTHERS: [(&str, &[&str]); 9] = [
        (
            "find",
            &["q", "query", "search", "words", "text", "term", "filter"],
        ),
        (
            "from or from_time",
            &["since", "start", "begin", "starting", "date", "day"],
        ),
        ("until or until_time", &["to", "end", "ending", "before"]),
        ("at", &["time", "when", "moment"]),
        ("state", &["status"]),
        ("by", &["group_by", "groups", "grouped"]),
        ("sort", &["order", "order_by", "sort_by", "direction"]),
        (
            "limit",
            &["size", "count", "per_page", "page_size", "first", "max"],
        ),
        ("after", &["page", "offset", "skip", "cursor", "next"]),
    ];
    let all = describe(Audience::Everybody);
    let mut wrong = Vec::new();
    let mut types = BTreeMap::<String, (String, String)>::new();
    for (request, name, field) in questions(&all) {
        for (right, others) in OTHERS {
            if others.contains(&&*name) {
                wrong.push(format!("{request}: say {right} and not {name}"));
            }
        }
        let schema = open(&all, &field["schema"]);
        // An enum of words with comments has a form for each word.
        let kind = match schema.get("type") {
            Some(kind) => kind.as_str().unwrap().to_owned(),
            None => "string".to_owned(),
        };
        // The number of bits does not matter to a client.
        let format = schema.get("format").and_then(Value::as_str);
        let format = format.filter(|_| kind == "string").unwrap_or("text");
        let expected = match &*name {
            "from" | "until" => "date",
            "from_time" | "until_time" | "at" => "date-time",
            _ => format,
        };
        if format != expected {
            wrong.push(format!("{request}: {name} must be a {expected}"));
        }
        let kind = format!("{kind} {format}");
        let (first, other) = types
            .entry(name.clone())
            .or_insert_with(|| (kind.clone(), request.clone()));
        if *first != kind {
            wrong.push(format!(
                "{name} is {kind} in {request}, and {first} in {other}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// An AI model must not get them, and a program knows them only by this mark.
#[test]
fn what_is_about_a_person_is_marked() {
    const ABOUT: [&str; 13] = [
        "email",
        "phone",
        "street",
        "city",
        "postcode",
        "region",
        "company",
        "birthday",
        "caller_name",
        "staff_name",
        "started_by_name",
        "runs_as_name",
        "tracking_address",
    ];
    // The merchant, who must be on each invoice.
    const SELLER: [&str; 5] = ["city", "country", "name", "postcode", "tax_number"];
    const FORMS: [&str; 7] = ["type", "$ref", "anyOf", "oneOf", "enum", "allOf", "const"];
    let all = describe(Audience::Everybody);
    let (mut wrong, mut marked) = (BTreeSet::new(), 0);
    let mut see = |object: &Map<String, Value>| {
        let is_open = object.get("additionalProperties") == Some(&Value::Bool(true));
        if is_open && !object.contains_key("x-personal") {
            wrong.insert(format!("this can have anything: {object:?}"));
        }
        let Some(fields) = object.get("properties").and_then(Value::as_object) else {
            return;
        };
        if SELLER.iter().all(|name| fields.contains_key(*name)) {
            return;
        }
        let names: Vec<_> = fields.keys().collect();
        let is_person = ABOUT[..7].iter().any(|name| fields.contains_key(*name));
        // An order has the address of its buyer, and names of other things.
        for (name, schema) in fields {
            let mark = schema.get("x-personal").and_then(Value::as_bool);
            marked += usize::from(mark == Some(true));
            let must = ABOUT.contains(&&**name) || (name == "name" && is_person);
            // `false` is for the name of a shipping method beside a postcode.
            if must && mark.is_none() {
                wrong.insert(format!("{name} is about a person, in {names:?}"));
            }
            let is_known = FORMS.iter().any(|word| schema.get(word).is_some());
            if !is_known && mark.is_none() {
                wrong.insert(format!("{name} can have anything, in {names:?}"));
            }
        }
    };
    let types = all["components"]["schemas"].as_object().unwrap();
    let answers = types.iter().filter(|(name, _)| !name.ends_with("Input"));
    answers.for_each(|(_, schema)| each(schema, &mut see));
    for (_, one) in operations(&all) {
        each(&one["responses"], &mut see);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(marked > 20, "{marked}");
}
