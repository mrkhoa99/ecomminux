use std::collections::BTreeMap;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::attribute::ATTRIBUTE;
use super::category::{CATEGORY, LONGEST_NAME, check_description};
use crate::api::{EDIT, MANAGE_ATTRIBUTES, MANAGE_CATEGORIES};
use crate::label::{AttributeLabel, CategoryLabel, Saved, store, word};
use crate::product::Found;
use crate::{attribute, category, language, tags};

/// The kind of the entries for words in the change log.
const WORD: &str = "catalog.word";

const MOST_WORDS: usize = 500;

/// The answer of a translated category or attribute.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedTranslation {
    /// The category or attribute.
    pub id: i64,
    /// Send it with the next change of this translation. `None` if nothing is left.
    pub version: Option<Version>,
}

/// The ID of the language, if a label can be translated into it. It cannot be removed until the
/// transaction ends. Take all other locks before this one, so that callers cannot wait in a circle.
async fn into_language(
    tx: &mut Tx,
    code: &str,
    found: &mut Found,
) -> Result<Option<i64>, CommandError> {
    language::store::keep(tx.db()).await?;
    let languages = language::store::all(tx.db()).await?;
    let language = languages.to_translate(code, "language", found);
    Ok(language.map(|language| language.id))
}

/// Compares the version that a caller read with the saved one. Gives the old translation.
fn check_version<T: Default>(
    sent: Option<Version>,
    before: Option<Saved<T>>,
) -> Result<(Option<Version>, T), CommandError> {
    let (version, label) = match before {
        Some(before) => (Some(before.version), before.label),
        None => (None, T::default()),
    };
    if sent != version {
        return Err(CommandError::Conflict("the record has changed"));
    }
    Ok((version, label))
}

/// An empty text takes the translation back.
fn optional(field: &str, text: &str, most: usize, found: &mut Found) -> Option<String> {
    Some(found.optional_text(field, text, most)).filter(|text| !text.is_empty())
}

/// Translates a category. Changes only what is given. The category itself does not change, so staff can
/// edit it at the same time.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TranslateCategory {
    pub id: i64,
    /// The code of a language, but not of the main one.
    pub language: String,
    /// The version that the caller read, or `None` if there was no translation.
    pub version: Option<Version>,
    /// An empty text takes it back, as for the description.
    pub name: Option<String>,
    pub description: Option<String>,
}

impl Command for TranslateCategory {
    const NAME: &'static str = "catalog.translate_category";
    const ACCESS: Access = Access::Needs(&MANAGE_CATEGORIES);
    type Output = SavedTranslation;

    async fn run(&self, tx: &mut Tx) -> Result<SavedTranslation, CommandError> {
        let id = self.id;
        category::store::lock_products(tx.db(), id).await?;
        let mut found = Found::default();
        let language = into_language(tx, &self.language, &mut found).await?;
        // With a wrong language, there is nothing to compare.
        let (mut version, mut old) = (None, CategoryLabel::default());
        if let Some(language) = language {
            let before = store::of_category(tx.db(), id, language).await?;
            (version, old) = check_version(self.version, before)?;
        }
        let mut new = old.clone();
        if let Some(name) = &self.name {
            new.name = optional("name", name, LONGEST_NAME, &mut found);
        }
        if let Some(description) = &self.description {
            check_description(description, &mut found);
            let is_empty = description.trim().is_empty();
            new.description = (!is_empty).then(|| description.clone());
        }
        found.into_problems().into_result()?;
        let Some(language) = language.filter(|_| new != old) else {
            tx.nothing_to_record();
            return Ok(SavedTranslation { id, version });
        };
        let version = store::save_category(tx.db(), id, language, &new).await?;
        tx.record(CATEGORY, id, "translated");
        Ok(SavedTranslation { id, version })
    }
}

/// Translates an attribute and its choices. Changes only what is given. The attribute itself does not
/// change.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TranslateAttribute {
    pub id: i64,
    /// The code of a language, but not of the main one.
    pub language: String,
    /// The version that the caller read, or `None` if there was no translation.
    pub version: Option<Version>,
    /// An empty text takes it back.
    pub name: Option<String>,
    /// Names by the code of their choice. An empty text or `None` takes one back.
    pub choices: Option<BTreeMap<String, Option<String>>>,
}

impl Command for TranslateAttribute {
    const NAME: &'static str = "catalog.translate_attribute";
    const ACCESS: Access = Access::Needs(&MANAGE_ATTRIBUTES);
    type Output = SavedTranslation;

    async fn run(&self, tx: &mut Tx) -> Result<SavedTranslation, CommandError> {
        let id = self.id;
        store::lock_attribute(tx.db(), id).await?;
        let attribute = attribute::store::load(tx.db(), id).await?;
        if attribute.archived {
            let message = "an archived attribute cannot be translated, so restore it first";
            return Err(CommandError::Conflict(message));
        }
        let mut found = Found::default();
        let language = into_language(tx, &self.language, &mut found).await?;
        let (mut version, mut old) = (None, AttributeLabel::default());
        if let Some(language) = language {
            let before = store::of_attribute(tx.db(), id, language).await?;
            (version, old) = check_version(self.version, before)?;
        }
        let mut new = old.clone();
        if let Some(name) = &self.name {
            new.name = optional("name", name, 100, &mut found);
        }
        for (code, name) in self.choices.iter().flatten() {
            let field = format!("choices.{code}");
            if !attribute.has_choice(code) {
                found.add(field, "unknown", "The attribute does not have this choice");
                continue;
            }
            let name = name.as_deref().unwrap_or_default();
            match optional(&field, name, 100, &mut found) {
                Some(name) => new.choices.insert(code.clone(), name),
                None => new.choices.remove(code),
            };
        }
        found.into_problems().into_result()?;
        let Some(language) = language.filter(|_| new != old) else {
            tx.nothing_to_record();
            return Ok(SavedTranslation { id, version });
        };
        let version = store::save_attribute(tx.db(), id, language, &new).await?;
        tx.record(ATTRIBUTE, id, "translated");
        tx.clear(tags::ATTRIBUTES);
        Ok(SavedTranslation { id, version })
    }
}

/// The translation of the name of an option, or of one of its values, for all products that use it.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NewWord {
    /// The name of the option in the main language.
    pub option: String,
    /// A value of the option in the main language. Without it, the name of the option is translated.
    pub value: Option<String>,
    /// An empty text or `None` takes the translation back.
    pub text: Option<String>,
    /// The version that the caller read, or `None` if there was no translation.
    pub version: Option<Version>,
}

/// Translates up to 500 words. Either all are saved or none.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TranslateWords {
    /// The code of a language, but not of the main one.
    pub language: String,
    pub words: Vec<NewWord>,
}

/// A translated word. Both are `None` if it has no translation any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedWord {
    pub id: Option<i64>,
    /// Send it with the next change of this word.
    pub version: Option<Version>,
}

/// In the order of the request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedWords {
    pub words: Vec<SavedWord>,
}

/// The words of a request without the spaces around them.
#[derive(Default)]
struct Checked {
    options: Vec<String>,
    values: Vec<Option<String>>,
    texts: Vec<Option<String>>,
}

impl Checked {
    fn new(words: &[NewWord], found: &mut Found) -> Self {
        let mut checked = Self::default();
        for (place, word) in words.iter().enumerate() {
            let field = |name: &str| format!("words[{place}].{name}");
            let option = found.text(&field("option"), &word.option, 100);
            checked.options.push(option);
            let value = word.value.as_ref();
            let value = value.map(|value| found.text(&field("value"), value, 100));
            checked.values.push(value);
            let text = word.text.as_deref().unwrap_or_default();
            let text = optional(&field("text"), text, 100, found);
            checked.texts.push(text);
        }
        checked
    }
}

impl Command for TranslateWords {
    const NAME: &'static str = "catalog.translate_words";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedWords;

    async fn run(&self, tx: &mut Tx) -> Result<SavedWords, CommandError> {
        word::lock(tx.db()).await?;
        let mut found = Found::default();
        let language = into_language(tx, &self.language, &mut found).await?;
        if !(1..=MOST_WORDS).contains(&self.words.len()) {
            found.add("words", "invalid", "Send 1 to 500 words");
            return Err(CommandError::Invalid(found.into_problems()));
        }
        let words = Checked::new(&self.words, &mut found);
        let options: Vec<_> = words.options.iter().map(String::as_str).collect();
        let values: Vec<_> = words.values.iter().map(Option::as_deref).collect();
        let named = word::find(tx.db(), language, &options, &values).await?;
        for word in named.iter().filter(|word| word.first != word.place) {
            let field = format!("words[{}]", word.place);
            found.add(field, "repeated", "Name each word once");
        }
        found.into_problems().into_result()?;
        let language = language.ok_or_else(|| CommandError::internal("a language is missing"))?;

        let mut saved = Vec::new();
        let (mut gone, mut changed) = (Vec::new(), Vec::new());
        for (place, (word, before)) in self.words.iter().zip(&named).enumerate() {
            if word.version != before.version {
                return Err(CommandError::Conflict("a word has changed"));
            }
            let (id, version) = (before.id, before.version);
            saved.push(SavedWord { id, version });
            match (&words.texts[place], id) {
                (None, Some(id)) => {
                    gone.push(id);
                    let (id, version) = (None, None);
                    saved[place] = SavedWord { id, version };
                }
                (text, _) if *text != before.text => changed.push(place),
                _ => {}
            }
        }
        if gone.is_empty() && changed.is_empty() {
            tx.nothing_to_record();
            return Ok(SavedWords { words: saved });
        }
        word::delete(tx.db(), &gone).await?;
        let options: Vec<_> = changed.iter().map(|&place| options[place]).collect();
        let values: Vec<_> = changed.iter().map(|&place| values[place]).collect();
        let texts = changed
            .iter()
            .filter_map(|&place| words.texts[place].as_deref());
        let texts: Vec<_> = texts.collect();
        let new = word::save(tx.db(), language, &options, &values, &texts).await?;
        tx.clear(tags::WORDS);
        for id in gone {
            tx.record(WORD, id, "removed");
        }
        for (place, (id, version)) in changed.into_iter().zip(new) {
            tx.record(WORD, id, "translated");
            let (id, version) = (Some(id), Some(version));
            saved[place] = SavedWord { id, version };
        }
        Ok(SavedWords { words: saved })
    }
}
