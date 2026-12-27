//! Filters: their text in a request, and the short texts in the index that they look for.

use std::collections::{HashMap, HashSet};

use catalog::api::{AttributeKind, AttributeOwner, AttributeValue, PublicAttribute};
use ecomminux_kernel::command::Problems;
use ecomminux_kernel::money::{Currency, UnitPrice};

const MOST_FILTERS: usize = 10;
const MOST_VALUES: usize = 50;

/// Between a name and its value. No name can have a control character.
pub(crate) const BETWEEN: char = '\u{1F}';

/// What the index has for an attribute, to find a product or variant by it.
pub(crate) fn of_attribute(code: &str, value: &AttributeValue) -> Vec<String> {
    let key = |value: &str| format!("a{code}{BETWEEN}{value}");
    match value {
        AttributeValue::YesNo(value) => vec![key(&value.to_string())],
        AttributeValue::Text(value) => vec![key(value)],
        AttributeValue::Choices(values) => values.iter().map(|value| key(value)).collect(),
    }
}

/// The same for an option. Capital letters make no difference, but accents do, because two colours can
/// differ by one.
pub(crate) fn of_option(name: &str, value: &str) -> String {
    format!("o{}{BETWEEN}{}", small(name), small(value))
}

fn small(text: &str) -> String {
    text.trim().to_lowercase()
}

/// Are the values of this kind in the lists of short texts? Numbers and dates are compared instead.
pub(crate) fn has_short_texts(kind: AttributeKind) -> bool {
    use AttributeKind::{Choice, Choices, YesNo};
    matches!(kind, Choice | Choices | YesNo)
}

/// One thing that a product or variant must have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Filter {
    /// One of these short texts.
    OneOf(Vec<String>),
    /// The value of the attribute is in one of these ranges.
    Within {
        code: String,
        is_date: bool,
        ranges: Vec<Range>,
    },
    /// The variant has a price in this range now, in millionths. Both ends belong to it.
    Price { from: Option<i64>, to: Option<i64> },
}

/// What the numbers of the filters have for prices. Attributes begin with `a`, and options with `o`.
pub(crate) const PRICE: &str = "p";

impl Filter {
    pub(crate) fn is_price(&self) -> bool {
        matches!(self, Self::Price { .. })
    }

    /// How the short texts for the same attribute or option begin.
    pub(crate) fn own(&self) -> String {
        match self {
            Self::OneOf(texts) => {
                let text = texts.first().map_or("", String::as_str);
                let name = text.split(BETWEEN).next().unwrap_or_default();
                format!("{name}{BETWEEN}")
            }
            Self::Within { code, .. } => format!("a{code}{BETWEEN}"),
            Self::Price { .. } => format!("{PRICE}{BETWEEN}"),
        }
    }
}

/// Both ends belong to it. `None` has no end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Range {
    pub(crate) from: Option<String>,
    pub(crate) to: Option<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Filters {
    pub(crate) for_product: Vec<Filter>,
    /// One variant must have all of them.
    pub(crate) for_variant: Vec<Filter>,
}

impl Filters {
    pub(crate) fn add_attributes(
        &mut self,
        text: &str,
        known: &HashMap<String, PublicAttribute>,
        problems: &mut Problems,
    ) {
        for (code, values) in read("attributes", text, problems) {
            let field = format!("attributes.{code}");
            let Some(attribute) = known.get(&code) else {
                let message = "Shoppers cannot see an attribute with this code";
                problems.add(field, "unknown", message);
                continue;
            };
            let kind = attribute.kind;
            let filter = match kind {
                AttributeKind::Text => Err("An attribute with free texts cannot be a filter"),
                AttributeKind::Number | AttributeKind::Date => values
                    .iter()
                    .map(|value| Range::read(kind, value))
                    .collect::<Option<_>>()
                    .map(|ranges| Filter::Within {
                        is_date: kind == AttributeKind::Date,
                        code,
                        ranges,
                    })
                    .ok_or("Enter values such as 10, 10..20, 10.. or ..20, and dates such as 2026-12-25"),
                AttributeKind::YesNo | AttributeKind::Choice | AttributeKind::Choices => {
                    let values = values.into_iter().map(|value| {
                        let value = kind.usual_value(&value)?;
                        Some(format!("a{code}{BETWEEN}{value}"))
                    });
                    let message = match kind {
                        AttributeKind::YesNo => "Enter true or false",
                        _ => "Enter the codes of choices",
                    };
                    let values: Option<_> = values.collect();
                    values.map(Filter::OneOf).ok_or(message)
                }
            };
            match (filter, attribute.owner) {
                (Ok(filter), AttributeOwner::Product) => self.for_product.push(filter),
                (Ok(filter), AttributeOwner::Variant) => self.for_variant.push(filter),
                (Err(message), _) => problems.add(field, "invalid", message),
            }
        }
    }

    pub(crate) fn add_options(&mut self, text: &str, problems: &mut Problems) {
        for (name, values) in read("options", text, problems) {
            if values.iter().any(|value| value.trim().is_empty()) {
                let message = "Enter one or more values";
                problems.add(format!("options.{name}"), "invalid", message);
                continue;
            }
            let values = values.iter().map(|value| of_option(&name, value));
            self.for_variant.push(Filter::OneOf(values.collect()));
        }
    }
}

impl Filters {
    /// Such as `10..20`, in the currency of the market.
    pub(crate) fn add_price(&mut self, text: &str, currency: Currency, problems: &mut Problems) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let end = |text: &str| match text {
            "" => Ok(None),
            text => UnitPrice::parse(text, currency).map(|price| Some(price.micros())),
        };
        let ends = match text.split_once("..") {
            Some((from, to)) => end(from).and_then(|from| Ok((from, end(to)?))),
            None => end(text).map(|price| (price, price)),
        };
        match ends {
            Ok((from, to)) => self.for_variant.push(Filter::Price { from, to }),
            Err(_) => {
                let message = "Enter a price such as 10, 10..20, 10.. or ..20";
                problems.add("price", "invalid", message);
            }
        }
    }

    pub(crate) fn has_price(&self) -> bool {
        self.for_variant.iter().any(Filter::is_price)
    }

    /// Is there a filter for an attribute or option?
    pub(crate) fn has_others(&self) -> bool {
        !self.for_product.is_empty() || !self.for_variant.iter().all(Filter::is_price)
    }
}

impl Range {
    fn read(kind: AttributeKind, text: &str) -> Option<Self> {
        let end = |text: &str| match text {
            "" => Some(None),
            text => kind.usual_value(text).map(Some),
        };
        if let Some((from, to)) = text.split_once("..") {
            return Some(Self {
                from: end(from)?,
                to: end(to)?,
            });
        }
        let value = kind.usual_value(text)?;
        Some(Self {
            from: Some(value.clone()),
            to: Some(value),
        })
    }
}

type Named = (String, Vec<String>);

/// Reads `name:value,value;name:value`. Notes everything that is wrong in `field`.
fn read(field: &str, text: &str, problems: &mut Problems) -> Vec<Named> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let Some(filters) = split(text) else {
        let message = "Enter filters such as name:value,value;name:value";
        problems.add(field, "invalid", message);
        return Vec::new();
    };
    if filters.len() > MOST_FILTERS {
        problems.add(field, "too_many", "Send at most 10 filters");
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let mut good = Vec::new();
    for (name, values) in filters {
        let field = format!("{field}.{name}");
        if values.len() > MOST_VALUES {
            problems.add(field, "too_many", "Send at most 50 values");
        } else if !seen.insert(small(&name)) {
            let message = "Send all values together, separated by commas";
            problems.add(field, "repeated", message);
        } else {
            good.push((name, values));
        }
    }
    good
}

/// `None` if a name is missing, or something after `\`.
fn split(text: &str) -> Option<Vec<Named>> {
    let mut filters = Vec::new();
    let mut name: Option<String> = None;
    let (mut values, mut part) = (Vec::new(), String::new());
    let mut letters = text.chars();
    loop {
        let letter = letters.next();
        match (letter, &name) {
            (Some('\\'), _) => part.push(letters.next()?),
            (Some(':'), None) => {
                name = Some(std::mem::take(&mut part)).filter(|name| !name.trim().is_empty());
                name.as_ref()?;
            }
            (Some(','), Some(_)) => values.push(std::mem::take(&mut part)),
            (None | Some(';'), _) => {
                values.push(std::mem::take(&mut part));
                filters.push((name.take()?, std::mem::take(&mut values)));
                if letter.is_none() {
                    return Some(filters);
                }
            }
            (Some(letter), _) => part.push(letter),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_split() {
        for (text, expected) in [
            ("a:1", Some(vec![("a", vec!["1"])])),
            (
                "a:1,2;b:3",
                Some(vec![("a", vec!["1", "2"]), ("b", vec!["3"])]),
            ),
            ("a:1,,2", Some(vec![("a", vec!["1", "", "2"])])),
            ("a:", Some(vec![("a", vec![""])])),
            ("a:b:c", Some(vec![("a", vec!["b:c"])])),
            (r"a\:b:\,\;\\", Some(vec![("a:b", vec![r",;\"])])),
            (r"\a:\b", Some(vec![("a", vec!["b"])])),
            ("a,b:1", Some(vec![("a,b", vec!["1"])])),
            ("é:ü", Some(vec![("é", vec!["ü"])])),
            ("a", None),
            ("a:1;", None),
            (";a:1", None),
            (":1", None),
            (" :1", None),
            (r"a:1\", None),
        ] {
            let found = split(text);
            let found = found.as_ref().map(|filters| {
                let filter = |(name, values): &'_ Named| (name.clone(), values.clone());
                filters.iter().map(filter).collect::<Vec<_>>()
            });
            let expected = expected.map(|filters| {
                let text = |text: &str| text.to_owned();
                let filter = |(name, values): (&str, Vec<&str>)| {
                    (text(name), values.into_iter().map(text).collect())
                };
                filters.into_iter().map(filter).collect::<Vec<Named>>()
            });
            assert_eq!(found, expected, "{text}");
        }
    }
}
