//! An attribute in memory, and its rules. The database is only in `store`.

pub(crate) mod store;
mod value;

use std::collections::{BTreeMap, HashMap, HashSet};

use ecomminux_kernel::command::Version;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::delivery::is_name;
use crate::product::{Found, key};
use crate::product_type::ProductType;
use value::{DECIMALS, Number, check};

pub use value::AttributeValue;

const LONGEST_TEXT: u32 = 10_000;
const MOST_CHOICES: usize = 1000;

/// The values of a product or variant, by the code of their attribute.
pub type AttributeValues = BTreeMap<String, AttributeValue>;

/// Attributes by their code.
pub(crate) type Attributes = HashMap<String, Attribute>;

/// What an attribute describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AttributeOwner {
    Product,
    Variant,
}

impl AttributeOwner {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Product => "product",
            Self::Variant => "variant",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AttributeKind {
    Text,
    Number,
    YesNo,
    Date,
    /// One of the choices.
    Choice,
    /// Any of the choices.
    Choices,
}

impl AttributeKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "number",
            Self::YesNo => "yes_no",
            Self::Date => "date",
            Self::Choice => "choice",
            Self::Choices => "choices",
        }
    }

    fn has_choices(self) -> bool {
        matches!(self, Self::Choice | Self::Choices)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Choice {
    /// Never changes, because values are saved with it.
    pub code: String,
    pub name: String,
}

/// A field that staff have added.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct Attribute {
    pub(crate) id: i64,
    pub(crate) version: Version,
    pub(crate) code: String,
    pub(crate) name: String,
    pub(crate) owner: AttributeOwner,
    pub(crate) kind: AttributeKind,
    pub(crate) unit: Option<String>,
    pub(crate) max_length: Option<u32>,
    pub(crate) min: Option<String>,
    pub(crate) max: Option<String>,
    pub(crate) decimals: Option<u32>,
    pub(crate) choices: Vec<Choice>,
    pub(crate) required: bool,
    pub(crate) public: bool,
    pub(crate) archived: bool,
}

/// What to change in an attribute. A new one starts with its defaults.
#[derive(Default)]
pub(crate) struct Rules {
    pub(crate) name: Option<String>,
    pub(crate) unit: Option<String>,
    pub(crate) max_length: Option<u32>,
    pub(crate) min: Option<String>,
    pub(crate) max: Option<String>,
    pub(crate) decimals: Option<u32>,
    pub(crate) choices: Option<Vec<Choice>>,
    pub(crate) required: Option<bool>,
    pub(crate) public: Option<bool>,
}

impl Attribute {
    pub(crate) fn new(code: &str, owner: AttributeOwner, kind: AttributeKind) -> Self {
        Self {
            id: 0,
            version: Version::new(1),
            code: code.to_owned(),
            name: String::new(),
            owner,
            kind,
            unit: None,
            max_length: (kind == AttributeKind::Text).then_some(LONGEST_TEXT),
            min: None,
            max: None,
            decimals: (kind == AttributeKind::Number).then_some(DECIMALS),
            choices: Vec::new(),
            required: false,
            public: false,
            archived: false,
        }
    }

    pub(crate) fn has_choice(&self, code: &str) -> bool {
        self.choices.iter().any(|choice| choice.code == code)
    }

    pub(crate) fn apply(&mut self, rules: &Rules, found: &mut Found) {
        if let Some(name) = &rules.name {
            self.name = found.text("name", name, 100);
        }
        self.required = rules.required.unwrap_or(self.required);
        self.public = rules.public.unwrap_or(self.public);

        let is_number = self.kind == AttributeKind::Number;
        for (field, given, allowed) in [
            ("unit", rules.unit.is_some(), is_number),
            ("min", rules.min.is_some(), is_number),
            ("max", rules.max.is_some(), is_number),
            ("decimals", rules.decimals.is_some(), is_number),
            (
                "max_length",
                rules.max_length.is_some(),
                self.kind == AttributeKind::Text,
            ),
            ("choices", rules.choices.is_some(), self.kind.has_choices()),
        ] {
            if given && !allowed {
                let message = "An attribute of this kind does not have this rule";
                found.add(field, "invalid", message);
            }
        }
        if is_number {
            self.apply_number(rules, found);
        }
        if let Some(most) = rules.max_length {
            if !(1..=LONGEST_TEXT).contains(&most) {
                found.add("max_length", "invalid", "Enter 1 to 10000");
            }
            self.max_length = Some(most);
        }
        if self.kind.has_choices() {
            if let Some(choices) = &rules.choices {
                self.choices = check_choices(choices, found);
            }
            if self.choices.is_empty() {
                found.add("choices", "required", "Add at least one choice");
            }
        }
    }

    fn apply_number(&mut self, rules: &Rules, found: &mut Found) {
        if let Some(unit) = &rules.unit {
            let unit = found.optional_text("unit", unit, 20);
            self.unit = Some(unit).filter(|unit| !unit.is_empty());
        }
        if let Some(decimals) = rules.decimals {
            if decimals > DECIMALS {
                found.add("decimals", "invalid", "Enter 0 to 10");
            }
            self.decimals = Some(decimals);
        }
        let mut limits = [None, None];
        for (place, field, given, limit) in [
            (0, "min", &rules.min, &mut self.min),
            (1, "max", &rules.max, &mut self.max),
        ] {
            if let Some(text) = given {
                *limit = Some(text.trim().to_owned()).filter(|text| !text.is_empty());
            }
            let Some(text) = limit else { continue };
            if let Ok(number) = text.parse::<Number>() {
                limits[place] = Some(number);
                *text = number.to_string();
            } else {
                let message = "Enter a number with up to 18 digits, and up to 10 after the point";
                found.add(field, "invalid", message);
            }
        }
        if let [Some(min), Some(max)] = limits
            && min > max
        {
            let message = "The smallest number is above the largest";
            let field = if rules.min.is_some() { "min" } else { "max" };
            found.add(field, "invalid", message);
        }
    }

    /// The rules that are stricter than before. Saved values must be checked for them.
    pub(crate) fn stricter(&self, before: &Self) -> Vec<Stricter> {
        let number = |text: &Option<String>| -> Option<Number> { text.as_ref()?.parse().ok() };
        let mut list = Vec::new();
        if self.max_length < before.max_length {
            list.push(Stricter::MaxLength);
        }
        if self.decimals < before.decimals {
            list.push(Stricter::Decimals);
        }
        if let Some(min) = number(&self.min)
            && number(&before.min).is_none_or(|old| old < min)
        {
            list.push(Stricter::Min);
        }
        if let Some(max) = number(&self.max)
            && number(&before.max).is_none_or(|old| old > max)
        {
            list.push(Stricter::Max);
        }
        if before
            .choices
            .iter()
            .any(|choice| !self.has_choice(&choice.code))
        {
            list.push(Stricter::Choices);
        }
        list
    }
}

/// A rule that can become stricter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stricter {
    MaxLength,
    Decimals,
    Min,
    Max,
    Choices,
}

impl Stricter {
    pub(crate) fn field(self) -> &'static str {
        match self {
            Self::MaxLength => "max_length",
            Self::Decimals => "decimals",
            Self::Min => "min",
            Self::Max => "max",
            Self::Choices => "choices",
        }
    }
}

/// Is this the code of an attribute? It starts with a letter, unlike that of a choice.
pub(crate) fn is_code(text: &str) -> bool {
    is_name(text) && text.starts_with(|c: char| c.is_ascii_lowercase())
}

fn check_choices(choices: &[Choice], found: &mut Found) -> Vec<Choice> {
    if choices.len() > MOST_CHOICES {
        let message = "An attribute can have at most 1000 choices";
        found.add("choices", "too_many", message);
        return choices.to_vec();
    }
    let mut codes = HashSet::new();
    let mut names = HashSet::new();
    let mut checked = Vec::new();
    for (place, choice) in choices.iter().enumerate() {
        let field = format!("choices[{place}].code");
        if !is_name(&choice.code) {
            let message = "Enter 1 to 40 lowercase letters, digits or underscores";
            found.add(field, "invalid", message);
        } else if !codes.insert(&choice.code) {
            found.add(field, "repeated", "Another choice has this code");
        }
        let field = format!("choices[{place}].name");
        let name = found.text(&field, &choice.name, 100);
        if !names.insert(key(&name)) {
            found.add(field, "repeated", "Another choice has this name");
        }
        checked.push(Choice {
            code: choice.code.clone(),
            name,
        });
    }
    checked
}

/// The values in a request, by the code of their attribute. `None` removes one.
pub(crate) type NewValues = Option<BTreeMap<String, Option<Value>>>;

/// Sets the values that a request names. `field` is where they are, such as `variants[2].`. With a
/// type, a value for another attribute can only be removed.
pub(crate) fn set_values(
    values: &mut AttributeValues,
    changes: &NewValues,
    owner: AttributeOwner,
    attributes: &Attributes,
    product_type: Option<&ProductType>,
    field: &str,
    found: &mut Found,
) {
    for (code, value) in changes.iter().flatten() {
        let field = format!("{field}attributes.{code}");
        let attribute = attributes.get(code).filter(|a| !a.archived);
        let Some(attribute) = attribute else {
            found.add(field, "unknown", "The shop does not have this attribute");
            continue;
        };
        if attribute.owner != owner {
            let message = match owner {
                AttributeOwner::Product => "Only variants have this attribute",
                AttributeOwner::Variant => "Only products have this attribute",
            };
            found.add(field, "unknown", message);
            continue;
        }
        if value.is_some() && product_type.is_some_and(|own| !own.has(code)) {
            let message = "Products of this type do not have this attribute";
            found.add(field, "unknown", message);
            continue;
        }
        match value.as_ref().map(|value| check(attribute, value)) {
            Some(Ok(Some(value))) => {
                values.insert(code.clone(), value);
            }
            Some(Ok(None)) | None => {
                values.remove(code);
            }
            Some(Err((code, message))) => found.add(field, code, &message),
        }
    }
}

/// What to save: the codes that are gone, and the values that are new or different.
pub(crate) fn difference(
    before: &AttributeValues,
    after: &AttributeValues,
) -> (Vec<String>, AttributeValues) {
    let gone = before.keys().filter(|code| !after.contains_key(*code));
    let new = after
        .iter()
        .filter(|(code, value)| before.get(*code) != Some(value));
    (
        gone.cloned().collect(),
        new.map(|(code, value)| (code.clone(), value.clone()))
            .collect(),
    )
}
