use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::NewOption;
use crate::api::MANAGE_ATTRIBUTES;
use crate::attribute;
use crate::delivery::delivery_kinds;
use crate::product::{Found, key};
use crate::product_type::{Changes, ProductType, store};

/// The kind of these entries in the change log.
const PRODUCT_TYPE: &str = "catalog.product_type";

const MOST_TYPES: usize = 500;

/// The answer of a change of a type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedProductType {
    pub id: i64,
    /// Send it with the next edit.
    pub version: Version,
}

/// The type after the changes, with everything that is wrong. `names` are those of all types.
async fn changed(
    tx: &mut Tx,
    before: &ProductType,
    changes: &Changes<'_>,
    names: &[(i64, String)],
    found: &mut Found,
) -> Result<ProductType, CommandError> {
    let codes = changes.attributes.into_iter().flatten();
    let codes: Vec<_> = codes.map(String::as_str).collect();
    let known = attribute::store::named(tx.db(), &codes).await?;
    let kinds = delivery_kinds(tx.hooks())?;
    let mut after = before.clone();
    after.apply(changes, &known, &kinds, found);
    let name = key(&after.name);
    if names
        .iter()
        .any(|(id, other)| *id != before.id && key(other) == name)
    {
        let message = "Another type has this name. It may be archived";
        found.add("name", "taken", message);
    }
    Ok(after)
}

/// Makes a kind of product, such as "Shoes".
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddProductType {
    pub name: String,
    /// The codes of the attributes that its products can have.
    pub attributes: Option<Vec<String>>,
    /// A new product gets them, unless it has its own.
    pub options: Option<Vec<NewOption>>,
    /// The delivery kind of new variants that do not name one. Without it, `shipped`.
    pub delivery: Option<String>,
}

impl Command for AddProductType {
    const NAME: &'static str = "catalog.add_product_type";
    const ACCESS: Access = Access::Needs(&MANAGE_ATTRIBUTES);
    type Output = SavedProductType;

    async fn run(&self, tx: &mut Tx) -> Result<SavedProductType, CommandError> {
        attribute::store::lock(tx.db()).await?;
        let names = store::names(tx.db()).await?;
        if names.len() >= MOST_TYPES {
            let message = "a shop can have at most 500 product types";
            return Err(CommandError::Conflict(message));
        }
        let changes = Changes {
            name: Some(&self.name),
            attributes: self.attributes.as_ref(),
            options: self.options.as_ref(),
            delivery: self.delivery.as_ref(),
        };
        let mut found = Found::default();
        let new = changed(tx, &ProductType::empty(), &changes, &names, &mut found).await?;
        found.into_problems().into_result()?;
        let id = store::insert(tx.db(), &new).await?;
        tx.record(PRODUCT_TYPE, id, "created");
        let version = new.version;
        Ok(SavedProductType { id, version })
    }
}

/// Changes only what is given. Products that exist keep their options and delivery.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditProductType {
    pub id: i64,
    /// The version that the caller read.
    pub version: Version,
    pub name: Option<String>,
    /// The complete new list.
    pub attributes: Option<Vec<String>>,
    /// The complete new list.
    pub options: Option<Vec<NewOption>>,
    pub delivery: Option<String>,
    pub archived: Option<bool>,
}

impl EditProductType {
    /// Restoring allows no other change, because an archived type cannot be edited.
    fn only_restores(&self) -> bool {
        self.archived == Some(false)
            && self.name.is_none()
            && self.attributes.is_none()
            && self.options.is_none()
            && self.delivery.is_none()
    }
}

impl Command for EditProductType {
    const NAME: &'static str = "catalog.edit_product_type";
    const ACCESS: Access = Access::Needs(&MANAGE_ATTRIBUTES);
    type Output = SavedProductType;

    async fn run(&self, tx: &mut Tx) -> Result<SavedProductType, CommandError> {
        attribute::store::lock(tx.db()).await?;
        let id = self.id;
        let before = store::load(tx.db(), id).await?;
        let next = self.version.check(before.version)?;
        if before.archived && !self.only_restores() {
            let message = "an archived type can only be restored, without another change";
            return Err(CommandError::Conflict(message));
        }
        let names = store::names(tx.db()).await?;
        let changes = Changes {
            name: self.name.as_ref(),
            attributes: self.attributes.as_ref(),
            options: self.options.as_ref(),
            delivery: self.delivery.as_ref(),
        };
        let mut found = Found::default();
        let mut after = changed(tx, &before, &changes, &names, &mut found).await?;
        after.archived = self.archived.unwrap_or(before.archived);
        let gone = before.attributes.iter().filter(|code| !after.has(code));
        let gone: Vec<_> = gone.collect();
        if !gone.is_empty() {
            let count = store::count_with(tx.db(), id, &gone).await?;
            if count > 0 {
                let message =
                    format!("Products with a value for an attribute that you take out: {count}");
                found.add("attributes", "in_use", &message);
            }
        }
        found.into_problems().into_result()?;
        if after == before {
            tx.nothing_to_record();
            let version = before.version;
            return Ok(SavedProductType { id, version });
        }
        after.version = next;
        store::update(tx.db(), &after).await?;
        let action = match (before.archived, after.archived) {
            (true, false) => "restored",
            (false, true) => "archived",
            _ => "edited",
        };
        tx.record(PRODUCT_TYPE, id, action);
        Ok(SavedProductType { id, version: next })
    }
}
