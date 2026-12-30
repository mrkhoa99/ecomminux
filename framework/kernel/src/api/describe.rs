//! Says which form the input and the answer of an endpoint have, as JSON Schema. It comes from the Rust types, so it cannot be forgotten.

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

use schemars::generate::{SchemaGenerator, SchemaSettings};
use schemars::{JsonSchema, Schema};
use serde_json::{Map, Value, json};

use super::Endpoint;

const DEFINITIONS: &str = "/components/schemas";

type Make = fn(&mut SchemaGenerator) -> Schema;

/// The types of an endpoint.
#[derive(Clone)]
pub(super) struct Shape {
    input: Make,
    output: Make,
    pub(super) is_list: bool,
    /// Made at the first use.
    own: Arc<OnceLock<Own>>,
}

/// The descriptions of one endpoint, for comparing it with what really comes and goes.
struct Own {
    input: Value,
    output: Value,
    definitions: [Map<String, Value>; 2],
}

/// For an endpoint whose input or answer is not JSON.
pub(super) type NoShape = ();

impl Shape {
    pub(super) fn of<I: JsonSchema, O: JsonSchema>() -> Self {
        Self {
            input: I::json_schema,
            output: O::json_schema,
            is_list: false,
            own: Arc::default(),
        }
    }
}

/// The input and the answer of one endpoint.
pub struct Described {
    /// An object with all fields, also those of the address.
    pub input: Value,
    pub output: Value,
    /// It also has the fields `limit` and `after`.
    pub is_list: bool,
}

/// Describes the endpoints of one module. Types with the same name in two modules stay apart.
pub struct Describer {
    prefix: String,
    input: SchemaGenerator,
    output: SchemaGenerator,
}

impl Describer {
    pub fn new(module: &str) -> Self {
        let words = module.split('_').map(|word| {
            let (first, rest) = word.split_at(word.len().min(1));
            first.to_uppercase() + rest
        });
        let settings = || {
            let mut settings = SchemaSettings::draft2020_12();
            settings.definitions_path = DEFINITIONS.into();
            settings.meta_schema = None;
            settings
        };
        Self {
            prefix: words.collect(),
            input: settings().for_deserialize().into_generator(),
            output: settings().for_serialize().into_generator(),
        }
    }

    pub fn endpoint(&mut self, endpoint: &Endpoint) -> Described {
        self.shape(&endpoint.shape)
    }

    fn shape(&mut self, shape: &Shape) -> Described {
        let mut input = (shape.input)(&mut self.input).to_value();
        let mut output = (shape.output)(&mut self.output).to_value();
        finish(&mut input, &self.prefix, "Input");
        finish(&mut output, &self.prefix, "");
        Described {
            input,
            output,
            is_list: shape.is_list,
        }
    }

    /// The types that the descriptions name, by their name.
    pub fn definitions(mut self) -> Map<String, Value> {
        let input = self.input.take_definitions(true);
        let output = self.output.take_definitions(true);
        let mut all = Map::new();
        for (definitions, end) in [(input, "Input"), (output, "")] {
            for (name, mut definition) in definitions {
                finish(&mut definition, &self.prefix, end);
                all.insert(full_name(&self.prefix, &name, end), definition);
            }
        }
        all
    }
}

fn full_name(prefix: &str, name: &str, end: &str) -> String {
    match name.starts_with(prefix) {
        true => format!("{name}{end}"),
        false => format!("{prefix}{name}{end}"),
    }
}

/// Brings a description into the form that the API really uses.
fn finish(schema: &mut Value, prefix: &str, end: &str) {
    match schema {
        Value::Object(schema) => {
            large_as_text(schema);
            if let Some(Value::String(link)) = schema.get_mut("$ref")
                && let Some((path, name)) = link.rsplit_once('/')
            {
                *link = format!("{path}/{}", full_name(prefix, name, end));
            }
            if let Some(Value::String(text)) = schema.get_mut("description") {
                *text = for_clients(text);
            }
            schema
                .values_mut()
                .for_each(|value| finish(value, prefix, end));
        }
        Value::Array(all) => all.iter_mut().for_each(|value| finish(value, prefix, end)),
        _ => {}
    }
}

/// A 64-bit number is text in the API, see `output` and `input`.
fn large_as_text(schema: &mut Map<String, Value>) {
    let Some(Value::String(format)) = schema.get("format") else {
        return;
    };
    let is_signed = match &**format {
        "int64" | "int128" | "int" => true,
        "uint64" | "uint128" | "uint" => false,
        _ => return,
    };
    match schema.get_mut("type") {
        Some(Value::String(kind)) if kind == "integer" => *kind = "string".to_owned(),
        Some(Value::Array(kinds)) => {
            for kind in kinds.iter_mut().filter(|kind| *kind == "integer") {
                *kind = json!("string");
            }
        }
        _ => return,
    }
    schema.remove("minimum");
    schema.remove("maximum");
    let pattern = if is_signed { "^-?[0-9]+$" } else { "^[0-9]+$" };
    schema.insert("pattern".to_owned(), json!(pattern));
}

/// Comments have links for Rust, such as [`Order`](crate::Order). Only the words are useful for a client, and `None` is `null` there.
fn for_clients(text: &str) -> String {
    let text = text.replace("`None`", "`null`");
    let mut clean = String::new();
    let mut rest = &*text;
    while let Some(begin) = rest.find("[`") {
        clean.push_str(&rest[..begin]);
        rest = &rest[begin + 1..];
        let Some(end) = rest.find(']') else { break };
        clean.push_str(&rest[..end]);
        rest = &rest[end + 1..];
        if let Some(address) = rest.strip_prefix('(')
            && let Some(end) = address.find(')')
        {
            rest = &address[end + 1..];
        }
    }
    clean + rest
}

impl Shape {
    fn own(&self) -> &Own {
        self.own.get_or_init(|| {
            let mut describer = Describer::new("");
            let Described { input, output, .. } = describer.shape(self);
            let mut definitions = describer.definitions();
            let inputs = definitions.keys().filter(|name| name.ends_with("Input"));
            let inputs: BTreeSet<_> = inputs.cloned().collect();
            let input_definitions = definitions.clone();
            definitions.retain(|name, _| !inputs.contains(name));
            Own {
                input,
                output,
                definitions: [input_definitions, definitions],
            }
        })
    }

    /// Compares an accepted body with the description. The text says what is different.
    pub(super) fn compare_input(&self, body: &Map<String, Value>) -> Result<(), String> {
        let own = self.own();
        // The fields of the address are not in the body.
        let part = |(name, value): (&String, &Value)| {
            let schema = own.input.get("properties").and_then(|all| all.get(name));
            match schema {
                Some(schema) => compare(schema, value, &own.definitions[0], name),
                // It is in one of the forms of an input with several.
                None if has_forms(&own.input) => Ok(()),
                None => Err(format!("{name} is not described")),
            }
        };
        body.iter().try_for_each(part)
    }

    /// Compares an answer with the description. The text says what is different.
    pub(super) fn compare_output(&self, answer: &Value) -> Result<(), String> {
        let own = self.own();
        let all = own.definitions[1].clone();
        compare(&own.output, answer, &all, "answer")
    }
}

fn has_forms(schema: &Value) -> bool {
    ["oneOf", "anyOf", "allOf", "$ref"]
        .iter()
        .any(|word| schema.get(word).is_some())
}

/// Knows the words of JSON Schema that `schemars` writes for our types.
fn compare(
    schema: &Value,
    value: &Value,
    definitions: &Map<String, Value>,
    path: &str,
) -> Result<(), String> {
    let wrong = |what: &str| Err(format!("{path} {what}"));
    // `true` allows everything.
    let Some(words) = schema.as_object() else {
        return Ok(());
    };
    if let Some(name) = words.get("$ref").and_then(Value::as_str) {
        let name = name.rsplit('/').next().unwrap_or_default();
        let Some(schema) = definitions.get(name) else {
            return wrong(&format!("has the unknown type {name}"));
        };
        compare(schema, value, definitions, path)?;
    }
    for word in ["oneOf", "anyOf"] {
        if let Some(forms) = words.get(word).and_then(Value::as_array) {
            // The common fields are beside the forms.
            let results = forms
                .iter()
                .map(|form| compare(&with_fields_of(form, words), value, definitions, path));
            let results: Vec<_> = results.collect();
            if results.iter().all(Result::is_err) {
                let first = results
                    .into_iter()
                    .find_map(Result::err)
                    .unwrap_or_default();
                return wrong(&format!("has no known form. The first one: {first}"));
            }
            if words.contains_key("properties") {
                return Ok(());
            }
        }
    }
    if let Some(parts) = words.get("allOf").and_then(Value::as_array) {
        for part in parts {
            compare(part, value, definitions, path)?;
        }
    }
    if words.get("const").is_some_and(|only| only != value) {
        return wrong("is another word");
    }
    let known = words.get("enum").and_then(Value::as_array);
    if known.is_some_and(|known| !known.contains(value)) {
        return wrong("is an unknown word");
    }
    let is = |kind: &Value| match kind.as_str().unwrap_or_default() {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "string" => value.is_string(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        _ => false,
    };
    match words.get("type") {
        Some(Value::Array(kinds)) if !kinds.iter().any(is) => return wrong("has another type"),
        Some(kind @ Value::String(_)) if !is(kind) => return wrong("has another type"),
        _ => {}
    }
    if let (Some(schema), Some(items)) = (words.get("items"), value.as_array()) {
        for (place, item) in items.iter().enumerate() {
            compare(schema, item, definitions, &format!("{path}[{place}]"))?;
        }
    }
    let Some(fields) = value.as_object() else {
        return Ok(());
    };
    let required = words.get("required").and_then(Value::as_array);
    for name in required.into_iter().flatten().filter_map(Value::as_str) {
        if !fields.contains_key(name) {
            return wrong(&format!("has no field {name}"));
        }
    }
    let described = words.get("properties").and_then(Value::as_object);
    let others = words.get("additionalProperties");
    for (name, value) in fields {
        let path = format!("{path}.{name}");
        match (described.and_then(|all| all.get(name)), others) {
            (Some(schema), _) | (None, Some(schema @ Value::Object(_))) => {
                compare(schema, value, definitions, &path)?;
            }
            (None, Some(Value::Bool(true))) => {}
            (None, _) if described.is_none() => {}
            (None, _) => return Err(format!("{path} is not described")),
        }
    }
    Ok(())
}

/// One form of a type, together with the fields that all forms have.
fn with_fields_of(form: &Value, words: &Map<String, Value>) -> Value {
    let Some(common) = words.get("properties").and_then(Value::as_object) else {
        return form.clone();
    };
    let mut form = form.clone();
    if let Some(own) = form.get_mut("properties").and_then(Value::as_object_mut) {
        for (name, schema) in common {
            own.entry(name.clone()).or_insert_with(|| schema.clone());
        }
    }
    form
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]
    #![allow(dead_code, reason = "only their form is used")]

    use serde::{Deserialize, Serialize};

    use super::*;

    #[derive(Serialize, Deserialize, JsonSchema)]
    struct Thing {
        id: i64,
        /// See [`Thing`](crate::Thing) and [`Kind`]. `None` is good.
        kind: Kind,
        count: u32,
        much: Option<u64>,
        #[serde(flatten)]
        more: More,
    }

    #[derive(Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "snake_case")]
    enum Kind {
        Big,
        VerySmall,
    }

    #[derive(Serialize, Deserialize, JsonSchema)]
    struct More {
        parts: Vec<Thing>,
    }

    fn described() -> (Value, Value, Map<String, Value>) {
        let mut describer = Describer::new("big_shop");
        let shape = Shape::of::<Thing, Thing>();
        let mut one = [
            (shape.input)(&mut describer.input).to_value(),
            (shape.output)(&mut describer.output).to_value(),
        ];
        finish(&mut one[0], "BigShop", "Input");
        finish(&mut one[1], "BigShop", "");
        let [input, output] = one;
        (input, output, describer.definitions())
    }

    #[test]
    fn it_has_the_form_of_the_api() {
        let (input, output, all) = described();
        for (one, much) in [(&input, false), (&output, true)] {
            assert_eq!(one["properties"]["id"]["type"], "string");
            assert_eq!(one["properties"]["id"]["pattern"], "^-?[0-9]+$");
            assert_eq!(one["properties"]["much"]["type"], json!(["string", "null"]));
            assert_eq!(one["properties"]["much"]["pattern"], "^[0-9]+$");
            assert_eq!(one["properties"]["count"]["type"], "integer");
            let text = &one["properties"]["kind"]["description"];
            assert_eq!(text, "See `Thing` and `Kind`. `null` is good.");
            // In an answer it is always there, and in an input it can be left out.
            let required = one["required"].as_array().unwrap();
            assert_eq!(required.contains(&json!("much")), much);
        }
        let names: Vec<_> = all.keys().collect();
        let expected = [
            "BigShopKind",
            "BigShopKindInput",
            "BigShopThing",
            "BigShopThingInput",
        ];
        assert_eq!(names, expected);
        let link = "#/components/schemas/BigShopThingInput";
        assert_eq!(input["properties"]["parts"]["items"]["$ref"], link);
    }

    #[test]
    fn a_difference_is_found() {
        let (_, schema, all) = described();
        let inner = json!({"id": "2", "kind": "big", "count": 1, "much": null, "parts": []});
        let good =
            json!({"id": "1", "kind": "very_small", "count": 1, "much": "5", "parts": [inner]});
        assert_eq!(compare(&schema, &good, &all, "answer"), Ok(()));
        for (place, value, expected) in [
            ("/id", json!(1), "answer.id has another type"),
            ("/kind", json!("small"), "answer.kind is an unknown word"),
            ("/count", json!("1"), "answer.count has another type"),
            (
                "/parts/0/much",
                json!(false),
                "answer.parts[0].much has another type",
            ),
            (
                "/parts/0",
                json!({"id": "1"}),
                "answer.parts[0] has no field kind",
            ),
        ] {
            let mut bad = good.clone();
            *bad.pointer_mut(place).unwrap() = value;
            assert_eq!(
                compare(&schema, &bad, &all, "answer"),
                Err(expected.to_owned())
            );
        }
        let mut more = good;
        more["parts"][0]["new"] = json!(1);
        let expected = "answer.parts[0].new is not described";
        assert_eq!(
            compare(&schema, &more, &all, "answer"),
            Err(expected.to_owned())
        );
    }
}
