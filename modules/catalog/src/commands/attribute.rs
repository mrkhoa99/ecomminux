use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::MANAGE_ATTRIBUTES;
use crate::attribute::{Attribute, AttributeKind, AttributeOwner, Choice, Rules, is_code, store};
use crate::label;
use crate::product::Found;
use crate::tags;

/// The kind of these entries in the change log.
pub(super) const ATTRIBUTE: &str = "catalog.attribute";

const MOST_ATTRIBUTES: i64 = 500;

/// The answer of a change of an attribute.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedAttribute {
    pub id: i64,
    /// Send it with the next edit.
    pub version: Version,
}

/// Adds a field to all products or all variants.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddAttribute {
    /// 1 to 40 lowercase letters, digits or underscores. It never changes.
    pub code: String,
    pub name: String,
    pub owner: AttributeOwner,
    pub kind: AttributeKind,
    /// Only for numbers, like `min`, `max` and `decimals`.
    pub unit: Option<String>,
    /// Only for texts.
    pub max_length: Option<u32>,
    pub min: Option<String>,
    pub max: Option<String>,
    pub decimals: Option<u32>,
    pub choices: Option<Vec<Choice>>,
    pub required: Option<bool>,
    pub public: Option<bool>,
}

impl Command for AddAttribute {
    const NAME: &'static str = "catalog.add_attribute";
    const ACCESS: Access = Access::Needs(&MANAGE_ATTRIBUTES);
    type Output = SavedAttribute;

    async fn run(&self, tx: &mut Tx) -> Result<SavedAttribute, CommandError> {
        store::lock(tx.db()).await?;
        let mut found = Found::default();
        if !is_code(&self.code) {
            let message =
                "Enter 1 to 40 lowercase letters, digits or underscores, and start with a letter";
            found.add("code", "invalid", message);
        } else if !store::named(tx.db(), &[&self.code]).await?.is_empty() {
            let message = "Another attribute has this code. It may be archived";
            found.add("code", "taken", message);
        }
        let mut attribute = Attribute::new(&self.code, self.owner, self.kind);
        let rules = Rules {
            name: Some(self.name.clone()),
            unit: self.unit.clone(),
            max_length: self.max_length,
            min: self.min.clone(),
            max: self.max.clone(),
            decimals: self.decimals,
            choices: self.choices.clone(),
            required: self.required,
            public: self.public,
        };
        attribute.apply(&rules, &mut found);
        found.into_problems().into_result()?;
        check_count(tx).await?;
        let id = store::insert(tx.db(), &attribute).await?;
        tx.record(ATTRIBUTE, id, "created");
        Ok(SavedAttribute {
            id,
            version: attribute.version,
        })
    }
}

async fn check_count(tx: &mut Tx) -> Result<(), CommandError> {
    if store::count(tx.db()).await? < MOST_ATTRIBUTES {
        return Ok(());
    }
    let message = "a shop can have at most 500 attributes, so archive one first";
    Err(CommandError::Conflict(message))
}

/// Changes only what is given. The code, owner and kind never change.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditAttribute {
    pub id: i64,
    /// The version that the caller read.
    pub version: Version,
    pub name: Option<String>,
    /// An empty text removes it, as for `min` and `max`.
    pub unit: Option<String>,
    pub max_length: Option<u32>,
    pub min: Option<String>,
    pub max: Option<String>,
    pub decimals: Option<u32>,
    /// The complete new list, in the new order. What is left out is removed.
    pub choices: Option<Vec<Choice>>,
    pub required: Option<bool>,
    pub public: Option<bool>,
    pub archived: Option<bool>,
}

impl EditAttribute {
    /// Restoring allows no other change, because an archived attribute cannot be edited.
    fn only_restores(&self) -> bool {
        self.archived == Some(false)
            && self.name.is_none()
            && self.unit.is_none()
            && self.max_length.is_none()
            && self.min.is_none()
            && self.max.is_none()
            && self.decimals.is_none()
            && self.choices.is_none()
            && self.required.is_none()
            && self.public.is_none()
    }
}

impl Command for EditAttribute {
    const NAME: &'static str = "catalog.edit_attribute";
    const ACCESS: Access = Access::Needs(&MANAGE_ATTRIBUTES);
    type Output = SavedAttribute;

    async fn run(&self, tx: &mut Tx) -> Result<SavedAttribute, CommandError> {
        store::lock(tx.db()).await?;
        let before = store::load(tx.db(), self.id).await?;
        let next = self.version.check(before.version)?;
        if before.archived && !self.only_restores() {
            let message = "an archived attribute can only be restored, without another change";
            return Err(CommandError::Conflict(message));
        }
        let rules = Rules {
            name: self.name.clone(),
            unit: self.unit.clone(),
            max_length: self.max_length,
            min: self.min.clone(),
            max: self.max.clone(),
            decimals: self.decimals,
            choices: self.choices.clone(),
            required: self.required,
            public: self.public,
        };
        let mut after = before.clone();
        let mut found = Found::default();
        after.apply(&rules, &mut found);
        after.archived = self.archived.unwrap_or(before.archived);
        found.into_problems().into_result()?;

        let mut found = Found::default();
        for rule in after.stricter(&before) {
            let count = store::count_broken(tx.db(), &after, rule).await?;
            if count > 0 {
                let message = format!("Products with a value that this does not allow: {count}");
                found.add(rule.field(), "in_use", &message);
            }
        }
        found.into_problems().into_result()?;

        let id = before.id;
        if after == before {
            tx.nothing_to_record();
            let version = before.version;
            return Ok(SavedAttribute { id, version });
        }
        let action = match (before.archived, after.archived) {
            (true, false) => {
                check_count(tx).await?;
                "restored"
            }
            (false, true) => "archived",
            _ => "edited",
        };
        store::update(tx.db(), &after, next).await?;
        let removed = before.choices.iter().map(|choice| choice.code.as_str());
        let removed: Vec<_> = removed.filter(|code| !after.has_choice(code)).collect();
        if !removed.is_empty() {
            label::store::forget_choices(tx.db(), id, &removed).await?;
        }
        tx.record(ATTRIBUTE, id, action);
        tx.clear(tags::ATTRIBUTES);
        if after.public != before.public {
            tx.record(ATTRIBUTE, id, "visibility_changed");
        }
        Ok(SavedAttribute { id, version: next })
    }
}
