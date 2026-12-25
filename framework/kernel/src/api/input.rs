//! Reads the input of an endpoint. serde stops at the first wrong field, but a client needs to know
//! all of them. So this reader notes a mistake, and starts again with the wrong fields at the end,
//! until it finds no new one.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::time::{Duration, Instant};

use serde::de::value::StringDeserializer;
use serde::de::{
    DeserializeOwned, DeserializeSeed, Deserializer, Error as _, IntoDeserializer, MapAccess,
    SeqAccess, Visitor,
};
use serde::forward_to_deserialize_any;
use serde_json::{Map, Value};

use crate::command::Problems;

/// More would not help anyone, and finding them takes time.
const MOST_PROBLEMS: usize = 20;

/// After this time, the mistakes that were found are enough. Only very large input needs it.
const SEARCH_WITHIN: Duration = Duration::from_millis(50);

/// The fields of a request.
#[derive(Clone, Debug, Default)]
pub struct Input {
    /// From the address. Everything is text there.
    pub address: BTreeMap<String, String>,
    pub body: Map<String, Value>,
}

impl Input {
    /// Reads a struct, or returns every wrong field.
    pub fn read<T: DeserializeOwned>(&self) -> Result<T, Problems> {
        let notes = Notes::default();
        let begin = Instant::now();
        loop {
            let before = notes.progress();
            let root = Part {
                source: Source::Root(self),
                path: String::new(),
                notes: &notes,
            };
            let result = T::deserialize(root.clone()).map_err(|mistake| root.explain(&mistake));
            let found = notes.wrong.borrow().len();
            if notes.progress() > before && found < MOST_PROBLEMS && begin.elapsed() < SEARCH_WITHIN
            {
                continue;
            }
            return match result {
                Ok(input) if found == 0 => Ok(input),
                _ => Err(notes.into_problems()),
            };
        }
    }
}

#[derive(Debug)]
enum Mistake {
    Required,
    Invalid,
}

impl fmt::Display for Mistake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Required => "required",
            Self::Invalid => "invalid",
        })
    }
}

impl std::error::Error for Mistake {}

impl serde::de::Error for Mistake {
    /// The text is dropped, because it can repeat the value.
    fn custom<T: fmt::Display>(_: T) -> Self {
        Self::Invalid
    }
}

#[derive(Default)]
struct Notes {
    /// The wrong fields, with a code for each.
    wrong: RefCell<Vec<(String, &'static str)>>,
    /// Those that stopped the reader again. Everything beside them has been read.
    finished: RefCell<Vec<String>>,
}

impl Notes {
    fn add(&self, path: &str, code: &'static str) {
        let mut wrong = self.wrong.borrow_mut();
        if wrong.len() < MOST_PROBLEMS && !wrong.iter().any(|(known, _)| known == path) {
            wrong.push((path.to_owned(), code));
        }
    }

    /// Grows with everything new that the reader learns.
    fn progress(&self) -> usize {
        self.wrong.borrow().len() + self.finished.borrow().len()
    }

    /// Where to read a part: first what may still have unknown mistakes.
    fn place(&self, path: &str) -> u8 {
        let is_in = |known: &str| {
            known
                .strip_prefix(path)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
        };
        let wrong = self.wrong.borrow();
        let finished = self.finished.borrow();
        // The reader never stops at an unknown field.
        let mut inside = wrong
            .iter()
            .filter(|(known, code)| *code != "unknown_field" && is_in(known))
            .peekable();
        if inside.peek().is_none() {
            0
        } else if inside.all(|(known, _)| finished.contains(known)) {
            2
        } else {
            1
        }
    }

    fn into_problems(self) -> Problems {
        let mut problems = Problems::default();
        for (path, code) in self.wrong.into_inner() {
            let message = match code {
                "required" => "This field is required",
                "unknown_field" => "This endpoint does not know this field",
                _ => "This value is not valid",
            };
            problems.add(path, code, message);
        }
        problems
    }
}

#[derive(Clone, Copy)]
enum Source<'a> {
    Root(&'a Input),
    Json(&'a Value),
    Text(&'a str),
    Missing,
}

/// One value of the input, and where it is.
#[derive(Clone)]
struct Part<'a> {
    source: Source<'a>,
    path: String,
    notes: &'a Notes,
}

impl<'a> Part<'a> {
    fn field(&self, name: &str, source: Source<'a>) -> Self {
        let path = match self.path.as_str() {
            "" => name.to_owned(),
            path => format!("{path}.{name}"),
        };
        Self {
            source,
            path,
            notes: self.notes,
        }
    }

    /// Notes a mistake, unless it belongs to something inside.
    fn explain(&self, mistake: &Mistake) {
        let known = self
            .notes
            .wrong
            .borrow()
            .iter()
            .any(|(known, _)| *known == self.path);
        let mut finished = self.notes.finished.borrow_mut();
        if known {
            if !finished.contains(&self.path) {
                finished.push(self.path.clone());
            }
            return;
        }
        drop(finished);
        let has_wrong_parts = match self.path.as_str() {
            "" => !self.notes.wrong.borrow().is_empty(),
            path => self.notes.place(path) > 0,
        };
        if !has_wrong_parts {
            self.notes.add(
                &self.path,
                match mistake {
                    Mistake::Required => "required",
                    Mistake::Invalid => "invalid",
                },
            );
        }
    }

    fn wrong<T>(&self) -> Result<T, Mistake> {
        Err(match self.source {
            Source::Missing => Mistake::Required,
            _ => Mistake::Invalid,
        })
    }

    /// A small number or a yes or no: JSON in the body, and text in the address.
    fn plain<T: std::str::FromStr + DeserializeOwned>(&self) -> Result<T, Mistake> {
        match self.source {
            Source::Json(value) => T::deserialize(value).or_else(|_| self.wrong()),
            Source::Text(text) => text.parse().or_else(|_| self.wrong()),
            _ => self.wrong(),
        }
    }

    /// A 64-bit number is text everywhere, because JavaScript rounds large numbers.
    fn large<T: std::str::FromStr>(&self) -> Result<T, Mistake> {
        self.text()?.parse().or_else(|_| self.wrong())
    }

    fn text(&self) -> Result<&'a str, Mistake> {
        match self.source {
            // PostgreSQL cannot save this character.
            Source::Json(Value::String(text)) if !text.contains('\0') => Ok(text),
            Source::Text(text) if !text.contains('\0') => Ok(text),
            _ => self.wrong(),
        }
    }

    fn items(&self) -> Result<Vec<Self>, Mistake> {
        let Source::Json(Value::Array(values)) = self.source else {
            return self.wrong();
        };
        let item = |(place, value)| Self {
            source: Source::Json(value),
            path: format!("{}[{place}]", self.path),
            notes: self.notes,
        };
        Ok(values.iter().enumerate().map(item).collect())
    }

    fn fields(&self, mut parts: Vec<(String, Self)>) -> Fields<'a> {
        parts.sort_by_key(|(_, part)| self.notes.place(&part.path));
        Fields {
            parts: parts.into_iter(),
            value: None,
        }
    }
}

macro_rules! read_as {
    ($($function:ident $visit:ident $read:ident)*) => {$(
        fn $function<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Mistake> {
            visitor.$visit(self.$read()?)
        }
    )*};
}

impl<'de> Deserializer<'de> for Part<'_> {
    type Error = Mistake;

    read_as! {
        deserialize_bool visit_bool plain
        deserialize_i8 visit_i8 plain
        deserialize_i16 visit_i16 plain
        deserialize_i32 visit_i32 plain
        deserialize_u8 visit_u8 plain
        deserialize_u16 visit_u16 plain
        deserialize_u32 visit_u32 plain
        deserialize_f32 visit_f32 plain
        deserialize_f64 visit_f64 plain
        deserialize_i64 visit_i64 large
        deserialize_u64 visit_u64 large
        deserialize_i128 visit_i128 large
        deserialize_u128 visit_u128 large
        deserialize_str visit_str text
        deserialize_string visit_str text
        deserialize_char visit_str text
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Mistake> {
        match self.source {
            Source::Missing | Source::Json(Value::Null) => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Mistake> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        names: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Mistake> {
        let empty = BTreeMap::new();
        let (address, body) = match self.source {
            Source::Root(input) => (&input.address, &input.body),
            Source::Json(Value::Object(body)) => (&empty, body),
            _ => return self.wrong(),
        };
        // A field of the address cannot be in the body too.
        let is_known = |name: &str| names.contains(&name);
        let in_address = address.keys().filter(|name| !is_known(name));
        let in_body = body
            .keys()
            .filter(|name| !is_known(name) || address.contains_key(*name));
        for name in in_address.chain(in_body).take(MOST_PROBLEMS) {
            let unknown = self.field(name, Source::Missing);
            self.notes.add(&unknown.path, "unknown_field");
        }
        let parts = names.iter().map(|&name| {
            // The root's address lives as long as the input, so look it up there.
            let source = match self.source {
                Source::Root(input) if input.address.contains_key(name) => {
                    Source::Text(&input.address[name])
                }
                Source::Root(input) => input.body.get(name).map_or(Source::Missing, Source::Json),
                Source::Json(value) => value.get(name).map_or(Source::Missing, Source::Json),
                _ => Source::Missing,
            };
            (name.to_owned(), self.field(name, source))
        });
        visitor.visit_map(self.fields(parts.collect()))
    }

    /// Any names are allowed in a map.
    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Mistake> {
        let Source::Json(Value::Object(body)) = self.source else {
            return self.wrong();
        };
        if body.keys().any(|name| name.contains('\0')) {
            return self.wrong();
        }
        let parts = body
            .iter()
            .map(|(name, value)| (name.clone(), self.field(name, Source::Json(value))));
        visitor.visit_map(self.fields(parts.collect()))
    }

    /// A command without any input.
    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Mistake> {
        self.deserialize_struct(name, &[], NoFields)?;
        visitor.visit_unit()
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Mistake> {
        let mut items = self.items()?;
        // After a mistake, nobody uses the result, so the order does not matter.
        if self.notes.progress() > 0 {
            items.sort_by_key(|part| self.notes.place(&part.path));
        }
        visitor.visit_seq(Items(items.into_iter()))
    }

    /// Each place has its own type, so the order must stay.
    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        length: usize,
        visitor: V,
    ) -> Result<V::Value, Mistake> {
        let items = self.items()?;
        if items.len() != length {
            return self.wrong();
        }
        visitor.visit_seq(Items(items.into_iter()))
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        length: usize,
        visitor: V,
    ) -> Result<V::Value, Mistake> {
        self.deserialize_tuple(length, visitor)
    }

    /// Only a choice between words.
    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Mistake> {
        let word: StringDeserializer<Mistake> = self.text()?.to_owned().into_deserializer();
        visitor.visit_enum(word)
    }

    /// For a field that keeps the JSON as it is.
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Mistake> {
        match self.source {
            Source::Json(value) if is_clean(value) => value
                .clone()
                .deserialize_any(visitor)
                .map_err(Mistake::custom),
            Source::Text(text) => visitor.visit_str(text),
            _ => self.wrong(),
        }
    }

    forward_to_deserialize_any! { bytes byte_buf unit identifier ignored_any }
}

/// PostgreSQL cannot save the character with the number 0, also not inside JSON.
fn is_clean(value: &Value) -> bool {
    match value {
        Value::String(text) => !text.contains('\0'),
        Value::Array(values) => values.iter().all(is_clean),
        Value::Object(fields) => fields
            .iter()
            .all(|(name, value)| !name.contains('\0') && is_clean(value)),
        _ => true,
    }
}

struct NoFields;

impl<'de> Visitor<'de> for NoFields {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("no fields")
    }

    fn visit_map<A: MapAccess<'de>>(self, _: A) -> Result<(), A::Error> {
        Ok(())
    }
}

struct Items<'a>(std::vec::IntoIter<Part<'a>>);

impl<'de> SeqAccess<'de> for Items<'_> {
    type Error = Mistake;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Mistake> {
        self.0.next().map(|part| read_part(part, seed)).transpose()
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.0.len())
    }
}

struct Fields<'a> {
    parts: std::vec::IntoIter<(String, Part<'a>)>,
    value: Option<Part<'a>>,
}

impl<'de> MapAccess<'de> for Fields<'_> {
    type Error = Mistake;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Mistake> {
        let Some((name, part)) = self.parts.next() else {
            return Ok(None);
        };
        self.value = Some(part);
        let name: StringDeserializer<Mistake> = name.into_deserializer();
        seed.deserialize(name).map(Some)
    }

    fn next_value_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<T::Value, Mistake> {
        let part = self.value.take().ok_or(Mistake::Invalid)?;
        read_part(part, seed)
    }
}

fn read_part<'de, T: DeserializeSeed<'de>>(part: Part<'_>, seed: T) -> Result<T::Value, Mistake> {
    let place = part.clone();
    seed.deserialize(part)
        .inspect_err(|mistake| place.explain(mistake))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use serde::{Deserialize, Serialize};
    use serde_json::json;

    use super::*;
    use crate::api::{Time, output};
    use crate::command::Version;
    use crate::money::{Amount, Currency};

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Size {
        Big,
        Small,
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    struct Line {
        variant: i64,
        quantity: u32,
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    struct Order {
        id: i64,
        version: Version,
        name: String,
        note: Option<String>,
        parent: Option<i64>,
        size: Size,
        gift: bool,
        total: Amount,
        at: Time,
        stock: HashMap<String, i64>,
        pair: (u8, i64),
        lines: Vec<Line>,
    }

    fn order() -> Order {
        Order {
            id: 9_007_199_254_740_993,
            version: Version::new(2),
            name: "Anna".into(),
            note: None,
            parent: Some(i64::MIN),
            size: Size::Big,
            gift: true,
            total: Amount::parse("12.50", "EUR".parse::<Currency>().unwrap()).unwrap(),
            at: Time(
                std::time::UNIX_EPOCH + std::time::Duration::from_micros(1_797_948_309_000_001),
            ),
            stock: HashMap::from([("hall".into(), 7)]),
            pair: (1, 2),
            lines: vec![Line {
                variant: 7,
                quantity: 3,
            }],
        }
    }

    fn body(value: Value) -> Input {
        let Value::Object(body) = value else {
            panic!("not an object")
        };
        Input {
            body,
            ..Input::default()
        }
    }

    fn mistakes<T: DeserializeOwned>(input: &Input) -> Vec<(String, &'static str)> {
        let problems = input.read::<T>().err().unwrap_or_default();
        let mut list: Vec<_> = problems.iter().map(|p| (p.field.clone(), p.code)).collect();
        list.sort();
        list
    }

    fn list(expected: &[(&str, &'static str)]) -> Vec<(String, &'static str)> {
        let mut list: Vec<_> = expected
            .iter()
            .map(|&(field, code)| (field.to_owned(), code))
            .collect();
        list.sort();
        list
    }

    #[test]
    fn values_stay_the_same_in_both_directions() {
        let text = output::write(&order()).unwrap();
        let value: Value = serde_json::from_slice(&text).unwrap();
        assert_eq!(value["id"], "9007199254740993");
        assert_eq!(value["version"], "2");
        assert_eq!(value["parent"], i64::MIN.to_string());
        assert_eq!(value["stock"]["hall"], "7");
        assert_eq!(value["pair"], json!([1, "2"]));
        assert_eq!(value["lines"][0]["quantity"], 3);
        assert_eq!(
            value["total"],
            json!({"amount": "12.50", "currency": "EUR"})
        );
        assert_eq!(value["at"], "2026-12-22T14:05:09.000001Z");
        assert_eq!(body(value).read::<Order>().unwrap(), order());
    }

    #[test]
    fn every_wrong_field_is_reported() {
        let mut value: Value = serde_json::from_slice(&output::write(&order()).unwrap()).unwrap();
        for (field, wrong) in [
            ("id", json!(5)), // a number, and not text
            ("version", json!("x")),
            ("size", json!("huge")),
            ("gift", json!("true")), // text, and not yes or no
            ("total", json!({"amount": "1.234", "currency": "EUR"})),
            ("at", json!("yesterday")),
            ("stock", json!({"hall": "1", "yard": 2})),
            ("pair", json!([1])),
            ("nmae", json!("Anna")),
            (
                "lines",
                json!([{"variant": "1", "quantity": -1, "x": 1}, {"quantity": "2"}]),
            ),
        ] {
            value[field] = wrong;
        }
        value.as_object_mut().unwrap().remove("name");
        assert_eq!(
            mistakes::<Order>(&body(value.clone())),
            list(&[
                ("id", "invalid"),
                ("version", "invalid"),
                ("name", "required"),
                ("size", "invalid"),
                ("gift", "invalid"),
                ("total", "invalid"),
                ("at", "invalid"),
                ("stock.yard", "invalid"),
                ("pair", "invalid"),
                ("nmae", "unknown_field"),
                ("lines[0].x", "unknown_field"),
                ("lines[0].quantity", "invalid"),
                ("lines[1].variant", "required"),
                ("lines[1].quantity", "invalid"),
            ])
        );
        // Several mistakes in several items.
        let lines = json!([{"variant": "1", "quantity": 1}, {"variant": 1}, {"variant": 1}, {}]);
        value["lines"] = lines;
        let found = mistakes::<Order>(&body(value));
        let lines: Vec<_> = found
            .iter()
            .filter(|(field, _)| field.starts_with("lines"))
            .collect();
        assert_eq!(lines.len(), 6, "{lines:?}");
        // Everything is missing, except what may be.
        let missing = mistakes::<Order>(&Input::default());
        assert_eq!(missing.len(), 10, "{missing:?}");
        assert!(missing.iter().all(|(_, code)| *code == "required"));
    }

    #[test]
    fn the_address_gives_text_and_wins_over_the_body() {
        #[derive(Debug, PartialEq, Deserialize)]
        struct Find {
            id: i64,
            count: Option<u32>,
            all: Option<bool>,
            size: Option<Size>,
        }
        let address = |parts: &[(&str, &str)]| Input {
            address: parts
                .iter()
                .map(|&(name, value)| (name.to_owned(), value.to_owned()))
                .collect(),
            ..Input::default()
        };
        let good = address(&[
            ("id", "5"),
            ("count", "3"),
            ("all", "true"),
            ("size", "small"),
        ]);
        let expected = Find {
            id: 5,
            count: Some(3),
            all: Some(true),
            size: Some(Size::Small),
        };
        assert_eq!(good.read::<Find>().unwrap(), expected);
        let bad = address(&[("id", "x"), ("count", "-3"), ("all", "yes"), ("other", "1")]);
        assert_eq!(
            mistakes::<Find>(&bad),
            list(&[
                ("id", "invalid"),
                ("count", "invalid"),
                ("all", "invalid"),
                ("other", "unknown_field"),
            ])
        );
        let mut both = good;
        both.body.insert("id".into(), json!("6"));
        assert_eq!(mistakes::<Find>(&both), list(&[("id", "unknown_field")]));
    }

    #[test]
    fn unusual_input_is_refused_and_not_slow() {
        #[derive(Debug, Deserialize)]
        struct Nothing;
        body(json!({})).read::<Nothing>().unwrap();
        let one = body(json!({"x": 1}));
        assert_eq!(mistakes::<Nothing>(&one), list(&[("x", "unknown_field")]));

        #[derive(Deserialize)]
        #[expect(dead_code, reason = "only the mistakes matter")]
        struct Names {
            names: Vec<String>,
        }
        let zero = body(json!({"names": ["a\0b"]}));
        assert_eq!(mistakes::<Names>(&zero), list(&[("names[0]", "invalid")]));

        #[derive(Debug, Deserialize)]
        struct Free {
            extra: Value,
        }
        let free = body(json!({"extra": {"a": [1, "x"]}}));
        assert_eq!(free.read::<Free>().unwrap().extra, json!({"a": [1, "x"]}));
        let zero = body(json!({"extra": {"a": [1, "\0"]}}));
        assert_eq!(mistakes::<Free>(&zero), list(&[("extra", "invalid")]));

        let begin = std::time::Instant::now();
        let many = body(json!({"names": vec![1; 100_000]}));
        assert!((1..=MOST_PROBLEMS).contains(&mistakes::<Names>(&many).len()));
        let unknown: Map<String, Value> = (0..100_000).map(|n| (n.to_string(), json!(1))).collect();
        assert_eq!(
            mistakes::<Names>(&body(Value::Object(unknown))).len(),
            MOST_PROBLEMS
        );
        assert!(begin.elapsed().as_secs() < 2, "{:?}", begin.elapsed());
    }
}
