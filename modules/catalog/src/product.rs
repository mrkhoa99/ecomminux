//! A product in memory, and its rules. No database here.

use std::collections::{BTreeMap, HashMap, HashSet};

use ecomminux_kernel::command::{Problems, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::attribute::{AttributeOwner, AttributeValues, Attributes, NewValues, set_values};
use crate::commands::{EditOption, EditValue, EditVariant, NewOption};
use crate::delivery::{DEFAULT, DeliveryKinds, is_name};
use crate::product_type::ProductType;

const MOST_OPTIONS: usize = 5;
const MOST_VALUES: usize = 200;
const MOST_VARIANTS: usize = 1000;

/// More would not help anyone. The input reader of the platform has the same limit.
const MOST_PROBLEMS: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Draft,
    Active,
    Archived,
}

impl State {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Active => "active",
            Self::Archived => "archived",
        }
    }
}

/// What a shopper looks at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Product {
    pub id: i64,
    pub version: Version,
    pub state: State,
    /// The kind of product that staff have defined, if any.
    #[serde(rename = "type")]
    pub product_type: Option<i64>,
    pub name: String,
    pub description: String,
    /// The values of the attributes that staff have added, by code.
    pub attributes: AttributeValues,
    pub options: Vec<ProductOption>,
    /// All of them, also archived ones.
    pub variants: Vec<Variant>,
}

/// A way in which the variants differ, such as size.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub struct ProductOption {
    pub id: i64,
    pub name: String,
    pub values: Vec<OptionValue>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub struct OptionValue {
    pub id: i64,
    pub value: String,
}

/// What is sold, counted and shipped.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub struct Variant {
    pub id: i64,
    pub sku: String,
    pub barcode: Option<String>,
    /// The name of a delivery kind. No module may offer it any more.
    pub delivery: String,
    pub archived: bool,
    pub attributes: AttributeValues,
    /// The value for each option, such as `Size` and `M`.
    #[serde(default)]
    pub values: BTreeMap<String, String>,
    /// The same as IDs, sorted.
    #[serde(skip_serializing)]
    pub(crate) value_ids: Vec<i64>,
}

/// What to change in a product. It is also used for a new one, which starts empty.
#[derive(Default)]
pub(crate) struct Changes {
    pub(crate) product_type: Option<i64>,
    /// Never archived.
    pub(crate) state: Option<State>,
    pub(crate) name: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) attributes: NewValues,
    pub(crate) options: Option<Vec<EditOption>>,
    pub(crate) variants: Vec<EditVariant>,
    /// The field of a value in the request: empty if the request has only a text for each value.
    pub(crate) value_field: &'static str,
}

/// Collects problems, up to a limit.
#[derive(Default)]
pub(crate) struct Found(Problems);

impl Found {
    pub(crate) fn add(&mut self, field: impl Into<String>, code: &'static str, message: &str) {
        if self.0.iter().count() < MOST_PROBLEMS {
            self.0.add(field, code, message);
        }
    }

    pub(crate) fn has_problems(&self) -> bool {
        self.0.iter().next().is_some()
    }

    pub(crate) fn into_problems(self) -> Problems {
        self.0
    }

    /// Checks a text, and gives it without the spaces around it.
    pub(crate) fn text(&mut self, field: &str, text: &str, most: usize) -> String {
        let text = text.trim();
        if text.is_empty() {
            self.add(field, "required", "This cannot be empty");
        }
        self.optional_text(field, text, most)
    }

    pub(crate) fn optional_text(&mut self, field: &str, text: &str, most: usize) -> String {
        let text = text.trim();
        if text.chars().count() > most {
            let message = format!("Enter at most {most} characters");
            self.add(field, "too_long", &message);
        }
        if text.contains(char::is_control) {
            self.add(field, "invalid", "Control characters are not allowed");
        }
        text.to_owned()
    }
}

/// Two texts with the same key count as the same.
pub(crate) fn key(text: &str) -> String {
    text.trim().to_lowercase()
}

pub(crate) fn check_name(name: &str, found: &mut Found) -> String {
    found.text("name", name, 255)
}

/// It can have more than one line, unlike other texts.
pub(crate) fn check_description(description: &str, found: &mut Found) -> String {
    let description = description.trim();
    if description.chars().count() > 50_000 {
        let message = "Enter at most 50000 characters";
        found.add("description", "too_long", message);
    }
    description.to_owned()
}

impl Product {
    pub(crate) fn empty() -> Self {
        Self {
            id: 0,
            version: Version::new(1),
            state: State::Draft,
            product_type: None,
            name: String::new(),
            description: String::new(),
            attributes: AttributeValues::new(),
            options: Vec::new(),
            variants: Vec::new(),
        }
    }

    pub(crate) fn has_open_variant(&self) -> bool {
        self.variants.iter().any(|variant| !variant.archived)
    }

    /// Fills `values` of each variant from the IDs.
    pub(crate) fn name_values(&mut self) {
        let mut names = HashMap::new();
        for option in &self.options {
            for value in &option.values {
                names.insert(value.id, (&option.name, &value.value));
            }
        }
        for variant in &mut self.variants {
            let values = variant.value_ids.iter().filter_map(|id| names.get(id));
            variant.values = values
                .map(|&(name, value)| (name.clone(), value.clone()))
                .collect();
        }
    }

    /// Makes the changes and notes everything that is wrong. New options, values and variants get the
    /// IDs -1, -2 and so on, until they are saved.
    ///
    /// Returns where in the request each changed variant is.
    pub(crate) fn apply(
        &mut self,
        changes: &Changes,
        kinds: &DeliveryKinds,
        attributes: &Attributes,
        product_type: Option<&ProductType>,
        found: &mut Found,
    ) -> HashMap<i64, usize> {
        if let Some(name) = &changes.name {
            self.name = check_name(name, found);
        }
        if let Some(description) = &changes.description {
            self.description = check_description(description, found);
        }
        set_values(
            &mut self.attributes,
            &changes.attributes,
            AttributeOwner::Product,
            attributes,
            product_type,
            "",
            found,
        );
        let mut new_id = NewId(0);
        let before = self.options.clone();
        if let Some(options) = &changes.options {
            self.options = edit_options(&before, options, changes.value_field, &mut new_id, found);
        }
        let options = Options::new(&before, &self.options);
        let mut places = HashMap::new();
        if self.count_with(&changes.variants) > MOST_VARIANTS {
            let message = "A product can have at most 1000 variants";
            found.add("variants", "too_many", message);
            return places;
        }
        // Where the values are wrong, so that one mistake is not named twice.
        let mut wrong = HashSet::new();
        for (place, change) in changes.variants.iter().enumerate() {
            let field = format!("variants[{place}]");
            let Some(variant) = self.find_or_add(change, &field, &mut new_id, found) else {
                continue;
            };
            if places.insert(variant.id, place).is_some() {
                found.add(format!("{field}.id"), "repeated", "Name each variant once");
                continue;
            }
            // Here and not in a new variant, so that an unknown kind is noticed.
            let delivery = product_type.filter(|_| change.id.is_none());
            let delivery = change
                .delivery
                .as_ref()
                .or(delivery.map(|own| &own.delivery));
            if let Some(delivery) = delivery {
                set_delivery(variant, delivery, &field, kinds, found);
            }
            edit_variant(variant, change, &field, found);
            set_values(
                &mut variant.attributes,
                &change.attributes,
                AttributeOwner::Variant,
                attributes,
                product_type,
                &format!("{field}."),
                found,
            );
            for (name, value) in change.values.iter().flatten() {
                if let Err((code, message)) = options.choose(variant, name, value.as_deref()) {
                    found.add(format!("{field}.values.{name}"), code, message);
                    wrong.insert(variant.id);
                }
            }
            variant.value_ids.sort_unstable();
        }
        self.check(&options, &places, &wrong, found);
        self.name_values();
        places
    }

    fn count_with(&self, changes: &[EditVariant]) -> usize {
        self.variants.len() + changes.iter().filter(|change| change.id.is_none()).count()
    }

    fn find_or_add(
        &mut self,
        change: &EditVariant,
        field: &str,
        new_id: &mut NewId,
        found: &mut Found,
    ) -> Option<&mut Variant> {
        if let Some(id) = change.id {
            let variant = self.variants.iter_mut().find(|variant| variant.id == id);
            if variant.is_none() {
                let message = "The product does not have this variant";
                found.add(format!("{field}.id"), "unknown", message);
            }
            return variant;
        }
        if change.sku.is_none() {
            found.add(format!("{field}.sku"), "required", "Enter a SKU");
        }
        self.variants.push(Variant {
            id: new_id.next(),
            sku: String::new(),
            barcode: None,
            delivery: DEFAULT.to_owned(),
            archived: false,
            attributes: AttributeValues::new(),
            values: BTreeMap::new(),
            value_ids: Vec::new(),
        });
        self.variants.last_mut()
    }

    /// Finds required attributes without a value, for a product on sale. If it was on sale before, only
    /// what this change breaks counts, because an attribute can become required later.
    ///
    /// An attribute counts only if the type has it. `types` are those before and after this change.
    ///
    /// `places` says where in the request a variant is.
    pub(crate) fn check_required(
        &self,
        before: &Self,
        required: &[(AttributeOwner, String)],
        types: [Option<&ProductType>; 2],
        places: &HashMap<i64, usize>,
        found: &mut Found,
    ) {
        let has = |own: Option<&ProductType>, code: &str| own.is_none_or(|own| own.has(code));
        let message = "A product on sale needs a value for this attribute";
        let lacks = |values: &AttributeValues, code: &str| !values.contains_key(code);
        let old: HashMap<_, _> = before.variants.iter().map(|v| (v.id, v)).collect();
        for (owner, code) in required {
            if !has(types[1], code) {
                continue;
            }
            // Did the product need this value before?
            let was_active = before.state == State::Active && has(types[0], code);
            if *owner == AttributeOwner::Product {
                if lacks(&self.attributes, code) && !(was_active && lacks(&before.attributes, code))
                {
                    found.add(format!("attributes.{code}"), "required", message);
                }
                continue;
            }
            for (place, variant) in self.variants.iter().enumerate() {
                let was_open = |old: &&&Variant| was_active && !old.archived;
                let old = old.get(&variant.id).filter(was_open);
                if !variant.archived
                    && lacks(&variant.attributes, code)
                    && !old.is_some_and(|old| lacks(&old.attributes, code))
                {
                    let place = places.get(&variant.id).unwrap_or(&place);
                    let field = format!("variants[{place}].attributes.{code}");
                    found.add(field, "required", message);
                }
            }
        }
    }

    /// The rules for the product as a whole.
    fn check(
        &self,
        options: &Options,
        places: &HashMap<i64, usize>,
        wrong: &HashSet<i64>,
        found: &mut Found,
    ) {
        if self.variants.is_empty() {
            let message = "A product needs at least one variant";
            found.add("variants", "required", message);
        } else if self.state == State::Active && !self.has_open_variant() {
            let message = "An active product needs a variant that is not archived";
            found.add("variants", "required", message);
        }
        let field = |variant: &Variant| places.get(&variant.id).map(|n| format!("variants[{n}]"));
        let mut skus: HashMap<String, &Variant> = HashMap::new();
        let mut choices: HashMap<&[i64], &Variant> = HashMap::new();
        let mut in_use = false;
        let mut incomplete = false;
        for variant in &self.variants {
            if let Some(other) = skus.insert(key(&variant.sku), variant)
                && !variant.sku.is_empty()
                && let Some(field) = field(variant).or_else(|| field(other))
            {
                let message = "Another variant of this product has this SKU";
                found.add(format!("{field}.sku"), "repeated", message);
            }
            if variant.value_ids.iter().any(|id| !options.is_live(*id)) {
                in_use = true;
                continue;
            }
            if wrong.contains(&variant.id) {
                continue;
            }
            let missing = options.missing(variant, &self.options);
            if !missing.is_empty() {
                match field(variant) {
                    Some(field) => {
                        for name in missing {
                            let message = "Choose a value for this option";
                            found.add(format!("{field}.values.{name}"), "required", message);
                        }
                    }
                    None => incomplete = true,
                }
                continue;
            }
            if let Some(other) = choices.insert(&variant.value_ids, variant) {
                let message = "Another variant of this product has the same values";
                let field = field(variant).or_else(|| field(other));
                let field = field.map_or("variants".to_owned(), |field| format!("{field}.values"));
                found.add(field, "repeated", message);
            }
        }
        if in_use {
            let message = "A variant still uses an option or value that is left out";
            found.add("options", "in_use", message);
        }
        if incomplete {
            let message = "Every variant needs a value for the new option, also archived ones";
            found.add("variants", "required", message);
        }
    }
}

struct NewId(i64);

impl NewId {
    fn next(&mut self) -> i64 {
        self.0 -= 1;
        self.0
    }
}

fn set_delivery(
    variant: &mut Variant,
    delivery: &String,
    field: &str,
    kinds: &DeliveryKinds,
    found: &mut Found,
) {
    if kinds.find(delivery).is_none() {
        let message = if is_name(delivery) {
            format!("No module offers the delivery kind {delivery}")
        } else {
            "This is not the name of a delivery kind".to_owned()
        };
        found.add(format!("{field}.delivery"), "unknown", &message);
    }
    variant.delivery.clone_from(delivery);
}

fn edit_variant(variant: &mut Variant, change: &EditVariant, field: &str, found: &mut Found) {
    if let Some(sku) = &change.sku {
        variant.sku = found.text(&format!("{field}.sku"), sku, 100);
    }
    if let Some(barcode) = &change.barcode {
        let barcode = found.optional_text(&format!("{field}.barcode"), barcode, 100);
        variant.barcode = Some(barcode).filter(|barcode| !barcode.is_empty());
    }
    if let Some(archived) = change.archived {
        variant.archived = archived;
    }
}

/// Checks options that are not those of a product yet, and gives them without spaces around the texts.
pub(crate) fn check_options(options: &[NewOption], found: &mut Found) -> Vec<NewOption> {
    let changes: Vec<_> = options.iter().map(EditOption::from).collect();
    let checked = edit_options(&[], &changes, "", &mut NewId(0), found);
    let option = |option: ProductOption| NewOption {
        name: option.name,
        values: option.values.into_iter().map(|value| value.value).collect(),
    };
    checked.into_iter().map(option).collect()
}

/// Makes the new list of options. What has an ID is kept, and may have a new name.
fn edit_options(
    before: &[ProductOption],
    changes: &[EditOption],
    value_field: &str,
    new_id: &mut NewId,
    found: &mut Found,
) -> Vec<ProductOption> {
    if changes.len() > MOST_OPTIONS {
        let message = "A product can have at most 5 options";
        found.add("options", "too_many", message);
        return before.to_vec();
    }
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    let mut options = Vec::new();
    for (place, change) in changes.iter().enumerate() {
        let field = format!("options[{place}]");
        let old = before.iter().find(|old| Some(old.id) == change.id);
        let id = keep_id(change.id, old.is_some(), &field, &mut ids, new_id, found);
        let name = found.text(&format!("{field}.name"), &change.name, 100);
        if !names.insert(key(&name)) {
            let message = "Another option has this name";
            found.add(format!("{field}.name"), "repeated", message);
        }
        let old = old.map_or(&[][..], |old| &old.values);
        let values = edit_values(old, &change.values, &field, value_field, new_id, found);
        options.push(ProductOption { id, name, values });
    }
    options
}

fn edit_values(
    before: &[OptionValue],
    changes: &[EditValue],
    option: &str,
    value_field: &str,
    new_id: &mut NewId,
    found: &mut Found,
) -> Vec<OptionValue> {
    let list = format!("{option}.values");
    if changes.is_empty() {
        found.add(&list, "required", "An option needs at least one value");
    }
    if changes.len() > MOST_VALUES {
        let message = "An option can have at most 200 values";
        found.add(&list, "too_many", message);
        return before.to_vec();
    }
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    let mut values = Vec::new();
    for (place, change) in changes.iter().enumerate() {
        let field = format!("{list}[{place}]");
        let known = before.iter().any(|old| Some(old.id) == change.id);
        let id = keep_id(change.id, known, &field, &mut ids, new_id, found);
        let field = format!("{field}{value_field}");
        let value = found.text(&field, &change.value, 100);
        if !names.insert(key(&value)) {
            found.add(field, "repeated", "This option already has this value");
        }
        values.push(OptionValue { id, value });
    }
    values
}

fn keep_id(
    id: Option<i64>,
    known: bool,
    field: &str,
    seen: &mut HashSet<i64>,
    new_id: &mut NewId,
    found: &mut Found,
) -> i64 {
    let Some(id) = id else {
        return new_id.next();
    };
    if !known {
        let message = "The product does not have this ID here";
        found.add(format!("{field}.id"), "unknown", message);
    } else if !seen.insert(id) {
        found.add(format!("{field}.id"), "repeated", "Use each ID once");
    }
    id
}

/// Finds options and values by name or ID, before and after a change.
struct Options {
    /// Of each value, also of those that were removed.
    option_of: HashMap<i64, i64>,
    live: HashSet<i64>,
    /// The ID of each option by name, and of its values.
    after: HashMap<String, (i64, HashMap<String, i64>)>,
    removed: HashMap<String, i64>,
}

impl Options {
    fn new(before: &[ProductOption], after: &[ProductOption]) -> Self {
        let mut option_of = HashMap::new();
        for option in before.iter().chain(after) {
            option_of.extend(option.values.iter().map(|value| (value.id, option.id)));
        }
        let ids = |option: &ProductOption| {
            let values = option.values.iter();
            values.map(|value| (key(&value.value), value.id)).collect()
        };
        let is_removed = |old: &&ProductOption| after.iter().all(|new| new.id != old.id);
        let live = after.iter().flat_map(|option| &option.values);
        Self {
            option_of,
            live: live.map(|value| value.id).collect(),
            after: after
                .iter()
                .map(|option| (key(&option.name), (option.id, ids(option))))
                .collect(),
            removed: before
                .iter()
                .filter(is_removed)
                .map(|option| (key(&option.name), option.id))
                .collect(),
        }
    }

    fn is_live(&self, value: i64) -> bool {
        self.live.contains(&value)
    }

    /// Gives a variant a value. `None` takes the value of a removed option away.
    fn choose(
        &self,
        variant: &mut Variant,
        name: &str,
        value: Option<&str>,
    ) -> Result<(), (&'static str, &'static str)> {
        let name = key(name);
        let (option, value) = match (self.after.get(&name), value) {
            (Some((option, values)), Some(value)) => {
                let message = "This option does not have this value";
                let value = values.get(&key(value)).ok_or(("unknown", message))?;
                (option, Some(*value))
            }
            (Some(_), None) => return Err(("required", "Choose a value for this option")),
            (None, None) if self.removed.contains_key(&name) => (&self.removed[&name], None),
            (None, _) => return Err(("unknown", "The product does not have this option")),
        };
        let ids = &mut variant.value_ids;
        ids.retain(|id| self.option_of.get(id) != Some(option));
        ids.extend(value);
        Ok(())
    }

    /// The names of the options for which a variant has no value.
    fn missing<'a>(&self, variant: &Variant, options: &'a [ProductOption]) -> Vec<&'a str> {
        let has = |option: &ProductOption| {
            let mut ids = variant.value_ids.iter();
            ids.any(|id| self.option_of.get(id) == Some(&option.id))
        };
        let missing = options.iter().filter(|option| !has(option));
        missing.map(|option| option.name.as_str()).collect()
    }
}
