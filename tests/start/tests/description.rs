//! The description of the API of a shop with all modules.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod all_modules;

use std::collections::BTreeSet;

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
