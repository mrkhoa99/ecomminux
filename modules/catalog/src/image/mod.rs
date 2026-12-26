//! The images of a product, and which of them a variant gets. The database is only in `store`.

pub(crate) mod copies;
pub(crate) mod store;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use ecomminux_kernel::command::Version;
use serde::Deserialize;

use crate::commands::ImageChange;
use crate::language::Languages;
use crate::product::{Found, ProductOption};

pub(crate) const MOST_IMAGES: usize = 100;
const LONGEST_TEXT: usize = 500;

/// All images of a product, in their order. The first is the main image.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Images {
    pub(crate) version: Version,
    pub(crate) items: Vec<Image>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Image {
    /// 0 for a new one, until it is saved.
    pub(crate) id: i64,
    pub(crate) file: i64,
    /// The IDs of option values. Without any, the image is for all variants.
    pub(crate) linked_to: BTreeSet<i64>,
    /// In the main language.
    pub(crate) text: Option<String>,
    /// By the code of the language.
    pub(crate) translations: BTreeMap<String, String>,
}

impl Images {
    /// The images after the changes. Notes everything that is wrong, but not whether the new files
    /// exist. `values` are the IDs of all option values of the product.
    pub(crate) fn changed(
        &self,
        changes: &[ImageChange],
        values: &HashSet<i64>,
        languages: &Languages,
        found: &mut Found,
    ) -> Vec<Image> {
        if changes.len() > MOST_IMAGES {
            let message = "A product can have at most 100 images";
            found.add("images", "too_many", message);
            return Vec::new();
        }
        let old: HashMap<_, _> = self.items.iter().map(|image| (image.id, image)).collect();
        let mut files = HashSet::new();
        let mut items = Vec::new();
        for (place, change) in changes.iter().enumerate() {
            let field = format!("images[{place}]");
            let mut image = match (change.id, change.file) {
                (Some(id), None) => match old.get(&id) {
                    Some(image) => Image::clone(image),
                    None => {
                        let message = "The product does not have this image";
                        found.add(format!("{field}.id"), "unknown", message);
                        continue;
                    }
                },
                (None, Some(file)) => Image {
                    id: 0,
                    file,
                    linked_to: BTreeSet::new(),
                    text: None,
                    translations: BTreeMap::new(),
                },
                _ => {
                    let message = "Send either the ID of an image or a new file";
                    found.add(field, "invalid", message);
                    continue;
                }
            };
            if !files.insert(image.file) {
                let name = if image.id == 0 { "file" } else { "id" };
                let message = "This image is already in the list";
                found.add(format!("{field}.{name}"), "repeated", message);
                continue;
            }
            image.change(change, &field, values, languages, found);
            items.push(image);
        }
        items
    }
}

impl Image {
    fn change(
        &mut self,
        change: &ImageChange,
        field: &str,
        values: &HashSet<i64>,
        languages: &Languages,
        found: &mut Found,
    ) {
        if let Some(linked_to) = &change.linked_to {
            for (place, value) in linked_to.iter().enumerate() {
                if !values.contains(value) {
                    let field = format!("{field}.linked_to[{place}]");
                    let message = "The product does not have this option value";
                    found.add(field, "unknown", message);
                }
            }
            self.linked_to = linked_to.iter().copied().collect();
        }
        if let Some(text) = &change.text {
            self.text = check_text(&format!("{field}.text"), text, found);
        }
        let mut seen = HashSet::new();
        for (code, text) in change.translations.iter().flatten() {
            let field = format!("{field}.translations.{code}");
            let Some(language) = languages.to_translate(code, &field, found) else {
                continue;
            };
            if !seen.insert(language.id) {
                found.add(field, "repeated", "Send each language once");
                continue;
            }
            let text = text.as_deref().unwrap_or_default();
            match check_text(&field, text, found) {
                Some(text) => self.translations.insert(language.code.clone(), text),
                None => self.translations.remove(&language.code),
            };
        }
    }
}

/// An empty text removes it.
fn check_text(field: &str, text: &str, found: &mut Found) -> Option<String> {
    let text = found.optional_text(field, text, LONGEST_TEXT);
    Some(text).filter(|text| !text.is_empty())
}

/// Finds the images of the variants of one product.
pub(crate) struct ImagesByValue {
    /// Each image with its values, together for each option.
    linked: Vec<(i64, Vec<HashSet<i64>>)>,
    for_all: Vec<i64>,
}

impl ImagesByValue {
    /// `images` has the ID and the linked values of each image, in their order.
    pub(crate) fn new<'a>(
        images: impl Iterator<Item = (i64, &'a [i64])>,
        options: &[ProductOption],
    ) -> Self {
        let mut option_of = HashMap::new();
        for option in options {
            option_of.extend(option.values.iter().map(|value| (value.id, option.id)));
        }
        let (mut linked, mut for_all) = (Vec::new(), Vec::new());
        for (id, values) in images {
            if values.is_empty() {
                for_all.push(id);
                continue;
            }
            let mut by_option: HashMap<_, HashSet<_>> = HashMap::new();
            for value in values {
                // An unknown value, if the product was edited while it was read, is in no variant.
                let option = option_of.get(value);
                by_option.entry(option).or_default().insert(*value);
            }
            linked.push((id, by_option.into_values().collect()));
        }
        Self { linked, for_all }
    }

    /// First the images that are linked to these values, and then those for all variants.
    pub(crate) fn of_variant(&self, values: &[i64]) -> Vec<i64> {
        let has_one = |wanted: &HashSet<i64>| values.iter().any(|value| wanted.contains(value));
        let linked = self
            .linked
            .iter()
            .filter(|(_, options)| options.iter().all(has_one));
        let linked = linked.map(|(id, _)| *id);
        linked.chain(self.for_all.iter().copied()).collect()
    }
}
