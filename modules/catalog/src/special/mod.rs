//! Values that a product has only in some places or languages, and which one a reader gets. The
//! database is only in `store`.

pub(crate) mod store;

use std::collections::BTreeMap;

use ecomminux_kernel::command::Version;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::attribute::{AttributeValue, AttributeValues};
use crate::market::ChannelCode;
use crate::product::ProductOption;

/// What is different for a product in one place and language. Without a market and a channel, it
/// counts everywhere.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SpecialValues {
    pub product: i64,
    pub market: Option<i64>,
    pub channel: Option<i64>,
    /// `None` for the main language.
    pub language: Option<String>,
    /// `None` if it is not special here, as for the description.
    pub name: Option<String>,
    pub description: Option<String>,
    /// Only the special ones, by the code of their attribute.
    pub attributes: AttributeValues,
}

/// Special values as they are saved.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Saved {
    pub(crate) id: i64,
    pub(crate) version: Version,
    #[serde(flatten)]
    pub(crate) values: SpecialValues,
}

impl SpecialValues {
    /// The language counts before the place.
    fn step(&self) -> (bool, u8) {
        let place = match (self.channel, self.market) {
            (Some(_), _) => 0,
            (None, Some(_)) => 1,
            (None, None) => 2,
        };
        (self.language.is_none(), place)
    }
}

/// A product before the special values, and those that can count for one reader.
#[derive(Deserialize)]
pub(crate) struct ForReader {
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) attributes: AttributeValues,
    /// At most one for each place and language.
    pub(crate) special: Vec<SpecialValues>,
    /// With their names in the language of the reader, if there is a translation.
    pub(crate) options: Vec<ProductOption>,
    /// The attributes of the variants. Those that are the same are here once.
    pub(crate) variants: Vec<AttributeValues>,
}

/// A value, and where it comes from. Without a place, it counts everywhere.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "Sourced_{T}")]
pub(crate) struct Sourced<T> {
    value: T,
    market: Option<i64>,
    channel: Option<ChannelCode>,
    /// `None` for a value that is not a text, or if the shop has no languages.
    language: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct ValuesForReader {
    pub(crate) id: i64,
    name: Sourced<String>,
    description: Sourced<String>,
    attributes: BTreeMap<String, Sourced<AttributeValue>>,
}

impl ValuesForReader {
    /// The name and the attributes, without where they come from.
    pub(crate) fn into_values(self) -> (String, AttributeValues) {
        let attributes = self.attributes.into_iter();
        let attributes = attributes.map(|(code, sourced)| (code, sourced.value));
        (self.name.value, attributes.collect())
    }

    pub(crate) fn attributes(&self) -> impl Iterator<Item = (&String, &AttributeValue)> {
        self.attributes
            .iter()
            .map(|(code, sourced)| (code, &sourced.value))
    }
}

impl ForReader {
    /// The first value of each field, in the order of the spec. `main` is the code of the main
    /// language, and `is_text` says which attributes have a language. `reader` is the channel of the reader.
    pub(crate) fn choose(
        mut self,
        id: i64,
        reader: Option<&ChannelCode>,
        main: Option<&str>,
        is_text: impl Fn(&str) -> bool,
    ) -> ValuesForReader {
        self.special.sort_by_key(SpecialValues::step);
        // The normal values are the last step.
        self.special.push(SpecialValues {
            product: id,
            market: None,
            channel: None,
            language: None,
            name: None,
            description: None,
            attributes: self.attributes,
        });
        let mut name = None;
        let mut description = None;
        let mut attributes = BTreeMap::new();
        for special in self.special {
            let language = special.language.or_else(|| main.map(str::to_owned));
            let market = special.market;
            let channel = special.channel.and(reader);
            let text = |value| Sourced {
                value,
                market,
                channel: channel.cloned(),
                language: language.clone(),
            };
            name = name.or_else(|| special.name.map(text));
            description = description.or_else(|| special.description.map(text));
            for (code, value) in special.attributes {
                let language = language.clone().filter(|_| is_text(&code));
                attributes.entry(code).or_insert(Sourced {
                    value,
                    market,
                    channel: channel.cloned(),
                    language,
                });
            }
        }
        let normal = |value| Sourced {
            value,
            market: None,
            channel: None,
            language: main.map(str::to_owned),
        };
        ValuesForReader {
            id,
            name: name.unwrap_or_else(|| normal(self.name)),
            description: description.unwrap_or_else(|| normal(self.description)),
            attributes,
        }
    }
}
