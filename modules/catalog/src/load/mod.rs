//! Turns a line of a file into the changes of a product. No database here.

pub(crate) mod image_store;
pub(crate) mod images;
pub(crate) mod places;
pub(crate) mod store;

use std::collections::{BTreeMap, HashMap};

use ecomminux_kernel::command::{CommandError, Problems};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::commands::{EditOption, EditValue, EditVariant, LoadProduct, NewOption};
use crate::product::{Changes, Product, ProductOption, State, key};

/// A load cannot archive a product, because archived products do not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LoadState {
    Draft,
    Active,
}

/// A variant is found by its SKU. Only what is given is changed.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
pub struct LoadVariant {
    pub sku: String,
    /// An empty text removes it.
    pub barcode: Option<String>,
    pub delivery: Option<String>,
    pub archived: Option<bool>,
    /// A value for each option, such as `Size` and `M`.
    pub values: Option<BTreeMap<String, String>>,
    /// Values by the code of their attribute. `None` removes one.
    pub attributes: Option<BTreeMap<String, Option<Value>>>,
}

pub(crate) fn is_source(name: &str) -> bool {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_".contains(c);
    (1..=40).contains(&name.len()) && name.chars().all(allowed)
}

/// The changes, and where in the file their options are.
pub(crate) struct Plan {
    pub(crate) changes: Changes,
    options: Vec<OptionPlace>,
}

/// An option in the new list of the product.
#[derive(Default)]
struct OptionPlace {
    /// Its place in the file, if it is there.
    file: Option<usize>,
    /// The place in the file of each of its values.
    values: Vec<Option<usize>>,
}

impl Plan {
    /// `before` is empty for a new product.
    pub(crate) fn new(line: &LoadProduct, before: &Product) -> Self {
        let (options, places) = match &line.options {
            Some(options) => {
                let (options, places) = with_new_options(&before.options, options);
                (Some(options), places)
            }
            None => (None, Vec::new()),
        };
        let known: HashMap<_, _> = before
            .variants
            .iter()
            .map(|variant| (key(&variant.sku), variant.id))
            .collect();
        let variant = |variant: &LoadVariant| {
            let id = known.get(&key(&variant.sku)).copied();
            let values = variant.values.as_ref().map(|values| {
                let values = values.iter();
                let some = |(name, value): (&String, &String)| (name.clone(), Some(value.clone()));
                values.map(some).collect()
            });
            EditVariant {
                id,
                // A known one keeps its SKU as the shop writes it.
                sku: id.is_none().then(|| variant.sku.clone()),
                barcode: variant.barcode.clone(),
                delivery: variant.delivery.clone(),
                archived: variant.archived,
                values,
                attributes: variant.attributes.clone(),
            }
        };
        let is_new = before.id == 0;
        let changes = Changes {
            product_type: line.product_type,
            state: line.state.map(|state| match state {
                LoadState::Draft => State::Draft,
                LoadState::Active => State::Active,
            }),
            // An empty name of a new product is refused as missing.
            name: line.name.clone().or(is_new.then(String::new)),
            description: line.description.clone(),
            attributes: line.attributes.clone(),
            options,
            variants: line.variants.iter().flatten().map(variant).collect(),
            value_field: "",
        };
        Self {
            changes,
            options: places,
        }
    }

    /// Names the fields as they are in the file.
    pub(crate) fn name_fields(&self, error: CommandError) -> CommandError {
        let CommandError::Invalid(problems) = error else {
            return error;
        };
        let mut named = Problems::default();
        for problem in problems.iter() {
            let field = self.field(&problem.field);
            named.add(field, problem.code, problem.message.clone());
        }
        CommandError::Invalid(named)
    }

    fn field(&self, field: &str) -> String {
        // Variants are in the order of the file, but it has no IDs.
        if field.starts_with("variants[")
            && let Some(variant) = field.strip_suffix("].id")
        {
            return format!("{variant}].sku");
        }
        let in_file = || {
            let (place, rest) = field.strip_prefix("options[")?.split_once(']')?;
            let option = self.options.get(place.parse::<usize>().ok()?)?;
            let own = format!("options[{}]", option.file?);
            let Some(value) = rest.strip_prefix(".values[") else {
                return Some(own + rest);
            };
            let (place, rest) = value.split_once(']')?;
            let value = (*option.values.get(place.parse::<usize>().ok()?)?)?;
            Some(format!("{own}.values[{value}]{rest}"))
        };
        in_file().unwrap_or_else(|| field.to_owned())
    }
}

/// The options that a product has, and then the new ones of the file. The same for values. Nothing is
/// taken away or renamed.
fn with_new_options(
    before: &[ProductOption],
    file: &[NewOption],
) -> (Vec<EditOption>, Vec<OptionPlace>) {
    let old = |option: &ProductOption| EditOption {
        id: Some(option.id),
        name: option.name.clone(),
        values: option
            .values
            .iter()
            .map(|value| EditValue {
                id: Some(value.id),
                value: value.value.clone(),
            })
            .collect(),
    };
    let mut options: Vec<EditOption> = before.iter().map(old).collect();
    let mut places: Vec<OptionPlace> = before
        .iter()
        .map(|option| OptionPlace {
            file: None,
            values: vec![None; option.values.len()],
        })
        .collect();
    for (file_place, new) in file.iter().enumerate() {
        let mut known = before.iter();
        // Only among the old ones, so that an option that is twice in the file is noticed.
        let place = known.position(|old| key(&old.name) == key(&new.name));
        let place = place.unwrap_or_else(|| {
            options.push(EditOption {
                id: None,
                name: new.name.clone(),
                values: Vec::new(),
            });
            places.push(OptionPlace::default());
            options.len() - 1
        });
        places[place].file = Some(file_place);
        let old_values = before.get(place).map_or(&[][..], |old| &old.values);
        for (value_place, value) in new.values.iter().enumerate() {
            if old_values.iter().any(|old| key(&old.value) == key(value)) {
                continue;
            }
            options[place].values.push(EditValue {
                id: None,
                value: value.clone(),
            });
            places[place].values.push(Some(value_place));
        }
    }
    (options, places)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::product::OptionValue;

    #[test]
    fn options_are_only_added() {
        let value = |(id, value): (i64, &str)| OptionValue {
            id,
            value: value.to_owned(),
        };
        let option = |id, name: &str, values: &[(i64, &str)]| ProductOption {
            id,
            name: name.to_owned(),
            values: values.iter().copied().map(value).collect(),
        };
        let before = [
            option(1, "Size", &[(2, "S"), (3, "M")]),
            option(4, "Colour", &[(5, "Red")]),
        ];
        let new = |name: &str, values: &[&str]| NewOption {
            name: name.to_owned(),
            values: values.iter().map(|value| (*value).to_owned()).collect(),
        };
        let file = [
            new("Fit", &["Slim"]),
            new("colour ", &["Blue", "red", "Pink"]),
        ];
        let (options, places) = with_new_options(&before, &file);
        let show = |option: &EditOption| {
            let values = option.values.iter();
            let values: Vec<_> = values.map(|v| (v.id, v.value.clone())).collect();
            (option.id, option.name.clone(), values)
        };
        let old = |id, value: &str| (Some(id), value.to_owned());
        let added = |value: &str| (None, value.to_owned());
        let expected = [
            (Some(1), "Size".to_owned(), vec![old(2, "S"), old(3, "M")]),
            (
                Some(4),
                "Colour".to_owned(),
                vec![old(5, "Red"), added("Blue"), added("Pink")],
            ),
            (None, "Fit".to_owned(), vec![added("Slim")]),
        ];
        assert_eq!(options.iter().map(show).collect::<Vec<_>>(), expected);

        let plan = Plan {
            changes: Changes::default(),
            options: places,
        };
        for (field, in_file) in [
            ("options[1].values[2]", "options[1].values[2]"),
            ("options[1].values[1]", "options[1].values[0]"),
            ("options[1].values", "options[1].values"),
            ("options[2].name", "options[0].name"),
            ("options[2].values[0]", "options[0].values[0]"),
            ("options[0].name", "options[0].name"),
            ("options", "options"),
            ("variants[2].id", "variants[2].sku"),
            ("variants[2].values.id", "variants[2].values.id"),
        ] {
            assert_eq!(plan.field(field), in_file, "{field}");
        }
    }
}
