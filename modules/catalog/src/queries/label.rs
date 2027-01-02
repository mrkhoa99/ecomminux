use std::fmt;
use std::str::FromStr;

use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::CommandError;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{OneRecord, other_language};
use crate::label::store::{self, ListedAttributeLabel, ListedCategoryLabel};
use crate::label::word::{self, Word};
use crate::{attribute, category};

pub(crate) async fn translations_of_category(
    read: Read<OneRecord>,
    page: PageRequest,
) -> Result<Page<ListedCategoryLabel>, CommandError> {
    let (id, db) = (read.input.id, read.database.read());
    let list = store::list_of_category(db, id, page.after()?, page.one_more()).await?;
    if list.is_empty() {
        category::store::check_exists(db, id).await?;
    }
    Ok(Page::new(list, &page, |label| label.language_id))
}

pub(crate) async fn translations_of_attribute(
    read: Read<OneRecord>,
    page: PageRequest,
) -> Result<Page<ListedAttributeLabel>, CommandError> {
    let (id, db) = (read.input.id, read.database.read());
    let list = store::list_of_attribute(db, id, page.after()?, page.one_more()).await?;
    if list.is_empty() {
        attribute::store::load(db, id).await?;
    }
    Ok(Page::new(list, &page, |label| label.language_id))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ListWords {
    /// The code of a language, such as `fr`.
    language: String,
    /// Only the name and the values of this option.
    option: Option<String>,
}

pub(crate) async fn list_words(
    read: Read<ListWords>,
    page: PageRequest,
) -> Result<Page<Word>, CommandError> {
    let (input, db) = (read.input, read.database);
    let language = other_language(&db, &input.language, "language").await?;
    let (after, limit) = (page.after()?, page.one_more());
    let list = word::list(db.read(), language, input.option.as_deref(), after, limit).await?;
    Ok(Page::new(list, &page, |word| word.id))
}

pub(crate) async fn one_word(read: Read<OneRecord>) -> Result<Word, CommandError> {
    word::load(read.database.read(), read.input.id).await
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ListUntranslated {
    /// The code of a language, such as `fr`.
    language: String,
}

/// A label without a translation, with what a request needs to translate it.
#[derive(Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Label {
    Category {
        id: i64,
        field: &'static str,
        text: String,
    },
    Attribute {
        id: i64,
        text: String,
    },
    Choice {
        id: i64,
        code: String,
        text: String,
    },
    Option {
        option: String,
        products: u32,
    },
    Value {
        option: String,
        value: String,
        products: u32,
    },
}

/// The place of a label in the list: categories, then attributes, then words. The ID is 0 for words.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Place(i32, i64, String, String);

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&serde_json::to_string(self).map_err(|_| fmt::Error)?)
    }
}

impl FromStr for Place {
    type Err = serde_json::Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        serde_json::from_str(text)
    }
}

const CATEGORIES: i32 = 1;
const WORDS: i32 = 3;

#[derive(Serialize, JsonSchema)]
pub(crate) struct Untranslated {
    #[serde(flatten)]
    label: Label,
    #[serde(skip)]
    place: Place,
}

impl From<store::Untranslated> for Untranslated {
    fn from(found: store::Untranslated) -> Self {
        let (id, text) = (found.id, found.text);
        let place = Place(found.part, id, found.key.clone(), String::new());
        let is_name = found.key.is_empty();
        let label = match (found.part, is_name) {
            (CATEGORIES, true) => Label::Category {
                id,
                field: "name",
                text,
            },
            (CATEGORIES, false) => Label::Category {
                id,
                field: "description",
                text,
            },
            (_, true) => Label::Attribute { id, text },
            (_, false) => Label::Choice {
                id,
                code: found.key,
                text,
            },
        };
        Self { label, place }
    }
}

impl From<word::Untranslated> for Untranslated {
    fn from(found: word::Untranslated) -> Self {
        let place = Place(WORDS, 0, found.option_key, found.value_key);
        let products = u32::try_from(found.products).unwrap_or(u32::MAX);
        let option = found.option;
        let label = match found.value {
            None => Label::Option { option, products },
            Some(value) => Label::Value {
                option,
                value,
                products,
            },
        };
        Self { label, place }
    }
}

/// Everything around the products that has no text in this language yet.
pub(crate) async fn list_untranslated_labels(
    read: Read<ListUntranslated>,
    page: PageRequest,
) -> Result<Page<Untranslated>, CommandError> {
    let db = read.database;
    let language = other_language(&db, &read.input.language, "language").await?;
    let Place(part, id, first, second) = page.after::<Place>()?.unwrap_or_default();
    let mut list: Vec<Untranslated> = Vec::new();
    if part < WORDS {
        let after = (part, id, first.as_str());
        let found = store::untranslated(db.read(), language, after, page.one_more()).await?;
        list.extend(found.into_iter().map(Untranslated::from));
    }
    let rest = page.one_more() - i64::try_from(list.len()).unwrap_or(0);
    if rest > 0 {
        let after = match part {
            WORDS => (first.as_str(), second.as_str()),
            _ => ("", ""),
        };
        let found = word::untranslated(db.read(), language, after, rest).await?;
        list.extend(found.into_iter().map(Untranslated::from));
    }
    Ok(Page::new(list, &page, |label| label.place.clone()))
}
