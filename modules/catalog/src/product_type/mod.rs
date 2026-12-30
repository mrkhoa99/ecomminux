//! Kinds of products that staff define, such as "Shoes". The database is only in `store`.

pub(crate) mod store;

use std::collections::HashSet;

use ecomminux_kernel::command::Version;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::attribute::Attributes;
use crate::commands::NewOption;
use crate::delivery::{DEFAULT, DeliveryKinds};
use crate::product::{Found, check_options};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct ProductType {
    pub(crate) id: i64,
    pub(crate) version: Version,
    pub(crate) name: String,
    /// The codes of the attributes that its products can have. Some may be archived.
    pub(crate) attributes: Vec<String>,
    /// A new product gets a copy of them.
    pub(crate) options: Vec<NewOption>,
    /// For new variants that do not name one.
    pub(crate) delivery: String,
    pub(crate) archived: bool,
}

/// What to change in a type. A new one starts empty.
pub(crate) struct Changes<'a> {
    pub(crate) name: Option<&'a String>,
    pub(crate) attributes: Option<&'a Vec<String>>,
    pub(crate) options: Option<&'a Vec<NewOption>>,
    pub(crate) delivery: Option<&'a String>,
}

impl ProductType {
    pub(crate) fn empty() -> Self {
        Self {
            id: 0,
            version: Version::new(1),
            name: String::new(),
            attributes: Vec::new(),
            options: Vec::new(),
            delivery: DEFAULT.to_owned(),
            archived: false,
        }
    }

    pub(crate) fn has(&self, code: &str) -> bool {
        self.attributes.iter().any(|own| own == code)
    }

    /// `known` has at least the attributes that the changes name.
    pub(crate) fn apply(
        &mut self,
        changes: &Changes<'_>,
        known: &Attributes,
        kinds: &DeliveryKinds,
        found: &mut Found,
    ) {
        if let Some(name) = changes.name {
            self.name = found.text("name", name, 100);
        }
        if let Some(attributes) = changes.attributes {
            let mut named = HashSet::new();
            for (place, code) in attributes.iter().enumerate() {
                let field = format!("attributes[{place}]");
                if !named.insert(code) {
                    found.add(field, "repeated", "Name each attribute once");
                } else if !self.has(code) && known.get(code).is_none_or(|a| a.archived) {
                    found.add(field, "unknown", "The shop does not have this attribute");
                }
            }
            self.attributes.clone_from(attributes);
        }
        if let Some(options) = changes.options {
            self.options = check_options(options, found);
        }
        if let Some(delivery) = changes.delivery {
            if kinds.find(delivery).is_none() {
                found.add("delivery", "unknown", "No module offers this delivery kind");
            }
            self.delivery.clone_from(delivery);
        }
    }
}
