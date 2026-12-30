use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::MANAGE_MARKETS;
use crate::image::store as images;
use crate::label;
use crate::language::{store, usual_code};
use crate::product::Found;
use crate::tags;

/// The kind of these entries in the change log.
const LANGUAGE: &str = "catalog.language";

const MOST_LANGUAGES: usize = 50;

/// The answer of a change of a language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedLanguage {
    pub id: i64,
    /// Send it with the next edit.
    pub version: Version,
}

/// Adds a language. The first one is the main language, in which the normal values are.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddLanguage {
    /// Such as `fr` or `pt-BR`. It never changes.
    pub code: String,
    pub name: String,
}

impl Command for AddLanguage {
    const NAME: &'static str = "catalog.add_language";
    const ACCESS: Access = Access::Needs(&MANAGE_MARKETS);
    type Output = SavedLanguage;

    async fn run(&self, tx: &mut Tx) -> Result<SavedLanguage, CommandError> {
        store::lock(tx.db()).await?;
        let languages = store::all(tx.db()).await?;
        if languages.0.len() >= MOST_LANGUAGES {
            let message = "a shop can have at most 50 languages";
            return Err(CommandError::Conflict(message));
        }
        let mut found = Found::default();
        let code = usual_code(&self.code).unwrap_or_default();
        if code.is_empty() {
            let message = "Enter the code of a language, such as fr, ja or pt-BR";
            found.add("code", "invalid", message);
        } else if languages.0.iter().any(|language| language.code == code) {
            found.add("code", "taken", "The shop already has this language");
        }
        let name = found.text("name", &self.name, 100);
        found.into_problems().into_result()?;
        let is_first = languages.0.is_empty();
        let id = store::insert(tx.db(), &code, &name, is_first).await?;
        tx.record(LANGUAGE, id, "created");
        tx.clear(tags::LANGUAGES);
        let version = Version::new(1);
        Ok(SavedLanguage { id, version })
    }
}

/// Changes only what is given.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditLanguage {
    pub id: i64,
    /// The version that the caller read.
    pub version: Version,
    pub name: Option<String>,
    /// Says that the normal values are in this language and not in the main one until now. No text
    /// moves.
    pub main: Option<bool>,
}

impl Command for EditLanguage {
    const NAME: &'static str = "catalog.edit_language";
    const ACCESS: Access = Access::Needs(&MANAGE_MARKETS);
    type Output = SavedLanguage;

    async fn run(&self, tx: &mut Tx) -> Result<SavedLanguage, CommandError> {
        store::lock(tx.db()).await?;
        let id = self.id;
        let languages = store::all(tx.db()).await?;
        let before = languages.0.iter().find(|language| language.id == id);
        let before = before.ok_or(CommandError::NotFound("language"))?;
        let next = self.version.check(before.version)?;
        let mut after = before.clone();
        let mut found = Found::default();
        if let Some(name) = &self.name {
            after.name = found.text("name", name, 100);
        }
        after.main = self.main.unwrap_or(before.main);
        if before.main && !after.main {
            let message = "A shop needs a main language, so make another one the main language";
            found.add("main", "required", message);
        }
        let becomes_main = after.main && !before.main;
        if becomes_main {
            let count = store::count_products(tx.db(), None).await?;
            if count > 0 {
                let message = format!("Products with a value in another language: {count}");
                found.add("main", "in_use", &message);
            }
            let count = images::count_texts(tx.db(), None).await?;
            if count > 0 {
                let message = format!("Images with a text in another language: {count}");
                found.add("main", "in_use", &message);
            }
            let count = label::store::count(tx.db(), None).await?;
            if count > 0 {
                let message = format!("Labels with a translation: {count}");
                found.add("main", "in_use", &message);
            }
        }
        found.into_problems().into_result()?;
        if after == *before {
            tx.nothing_to_record();
            let version = before.version;
            return Ok(SavedLanguage { id, version });
        }
        if becomes_main && let Some(old) = languages.main() {
            let mut old = old.clone();
            old.main = false;
            let version = Version::new(old.version.number() + 1);
            store::update(tx.db(), &old, version).await?;
            tx.record(LANGUAGE, old.id, "edited");
        }
        store::update(tx.db(), &after, next).await?;
        tx.record(LANGUAGE, id, "edited");
        tx.clear(tags::LANGUAGES);
        Ok(SavedLanguage { id, version: next })
    }
}

/// Removes a language in which no product has a value, no image a text, and no label a translation.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RemoveLanguage {
    pub id: i64,
}

/// The answer if there is no version to send next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RemovedLanguage {
    pub id: i64,
}

impl Command for RemoveLanguage {
    const NAME: &'static str = "catalog.remove_language";
    const ACCESS: Access = Access::Needs(&MANAGE_MARKETS);
    type Output = RemovedLanguage;

    async fn run(&self, tx: &mut Tx) -> Result<RemovedLanguage, CommandError> {
        store::lock(tx.db()).await?;
        let id = self.id;
        let languages = store::all(tx.db()).await?;
        let language = languages.0.iter().find(|language| language.id == id);
        let language = language.ok_or(CommandError::NotFound("language"))?;
        let mut found = Found::default();
        if language.main && languages.0.len() > 1 {
            let message = "This is the main language, so remove the others first";
            found.add("id", "in_use", message);
        }
        let count = store::count_products(tx.db(), Some(id)).await?;
        if count > 0 {
            let message = format!("Products with a value in this language: {count}");
            found.add("id", "in_use", &message);
        }
        let count = images::count_texts(tx.db(), Some(id)).await?;
        if count > 0 {
            let message = format!("Images with a text in this language: {count}");
            found.add("id", "in_use", &message);
        }
        let count = label::store::count(tx.db(), Some(id)).await?;
        if count > 0 {
            let message = format!("Labels with a translation into this language: {count}");
            found.add("id", "in_use", &message);
        }
        found.into_problems().into_result()?;
        store::delete(tx.db(), id).await?;
        tx.record(LANGUAGE, id, "removed");
        tx.clear(tags::LANGUAGES);
        Ok(RemovedLanguage { id })
    }
}
