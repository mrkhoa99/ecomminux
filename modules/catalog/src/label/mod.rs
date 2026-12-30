//! Translations of the texts around a product: categories, attributes with their choices, and the
//! words of options. The database is only in `store` and `word`.

pub(crate) mod store;
pub(crate) mod word;

use std::collections::{BTreeMap, HashMap, HashSet};

use ecomminux_kernel::command::Version;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::attribute::{Attribute, AttributeValue, AttributeValues, Attributes};

/// A translation with its version.
#[derive(Clone, Debug)]
pub(crate) struct Saved<T> {
    pub(crate) version: Version,
    pub(crate) label: T,
}

/// Without a translation, a text is `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct CategoryLabel {
    pub(crate) name: Option<String>,
    pub(crate) description: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct AttributeLabel {
    pub(crate) name: Option<String>,
    /// The translated names, by the code of their choice.
    pub(crate) choices: BTreeMap<String, String>,
}

impl AttributeLabel {
    /// Puts the translations in the place of the names. The others stay.
    pub(crate) fn apply(&self, attribute: &mut Attribute) {
        if let Some(name) = &self.name {
            attribute.name.clone_from(name);
        }
        for choice in &mut attribute.choices {
            if let Some(name) = self.choices.get(&choice.code) {
                choice.name.clone_from(name);
            }
        }
    }
}

/// How to show an attribute of a product.
#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct ShownLabel {
    name: String,
    /// Only the choices that the product or one of its variants has.
    choices: BTreeMap<String, String>,
}

/// The labels that a reader needs for these values, by the code of the attribute.
pub(crate) fn of_values<'a>(
    values: impl Iterator<Item = (&'a String, &'a AttributeValue)>,
    attributes: &Attributes,
) -> BTreeMap<String, ShownLabel> {
    let mut used: HashMap<&String, HashSet<&String>> = HashMap::new();
    for (code, value) in values {
        let used = used.entry(code).or_default();
        match value {
            AttributeValue::Text(choice) => {
                used.insert(choice);
            }
            AttributeValue::Choices(choices) => used.extend(choices),
            AttributeValue::YesNo(_) => {}
        }
    }
    let label = |(code, used): (&String, HashSet<&String>)| {
        let attribute = attributes.get(code)?;
        // Other attributes have no choices, so their texts are not found here.
        let choices = attribute.choices.iter();
        let choices = choices.filter(|choice| used.contains(&choice.code));
        let label = ShownLabel {
            name: attribute.name.clone(),
            choices: choices.map(|c| (c.code.clone(), c.name.clone())).collect(),
        };
        Some((code.clone(), label))
    };
    used.into_iter().filter_map(label).collect()
}

/// All codes in some lists of values, each once.
pub(crate) fn codes<'a>(values: impl Iterator<Item = &'a AttributeValues>) -> Vec<&'a str> {
    let codes: HashSet<_> = values
        .flat_map(|values| values.keys().map(String::as_str))
        .collect();
    codes.into_iter().collect()
}
