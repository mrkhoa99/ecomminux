use std::collections::BTreeMap;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{SavedProduct, changed, finish, keep_attributes};
use crate::api::EDIT;
use crate::product::{Changes, State};
use crate::store;

/// Changes only what is given.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditProduct {
    pub id: i64,
    /// The version that the caller read.
    pub version: Version,
    /// The new type. It can be changed, but not taken away.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub product_type: Option<i64>,
    pub name: Option<String>,
    /// An empty text removes it.
    pub description: Option<String>,
    /// Values by the code of their attribute. `None` removes one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attributes: Option<BTreeMap<String, Option<Value>>>,
    /// The complete new list, in the new order. What is left out is removed.
    pub options: Option<Vec<EditOption>>,
    /// Only the variants that change, and new ones.
    pub variants: Option<Vec<EditVariant>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditOption {
    /// `None` for a new option.
    pub id: Option<i64>,
    pub name: String,
    pub values: Vec<EditValue>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditValue {
    /// `None` for a new value.
    pub id: Option<i64>,
    pub value: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct EditVariant {
    /// `None` for a new variant.
    pub id: Option<i64>,
    /// A new variant needs one.
    pub sku: Option<String>,
    /// An empty text removes it.
    pub barcode: Option<String>,
    pub delivery: Option<String>,
    pub archived: Option<bool>,
    /// Only the options that change, with the names after this edit. `None` as a value takes away the
    /// value of an option that this edit removes.
    pub values: Option<BTreeMap<String, Option<String>>>,
    /// Values by the code of their attribute. `None` removes one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attributes: Option<BTreeMap<String, Option<Value>>>,
}

impl Command for EditProduct {
    const NAME: &'static str = "catalog.edit_product";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedProduct;

    async fn run(&self, tx: &mut Tx) -> Result<SavedProduct, CommandError> {
        let changes = Changes {
            product_type: self.product_type,
            state: None,
            name: self.name.clone(),
            description: self.description.clone(),
            attributes: self.attributes.clone(),
            options: self.options.clone(),
            variants: self.variants.clone().unwrap_or_default(),
            value_field: ".value",
        };
        store::lock(tx.db(), self.id).await?;
        keep_attributes(tx, &changes).await?;
        let before = store::load(tx.db(), self.id).await?;
        let next = self.version.check(before.version)?;
        if before.state == State::Archived {
            let message = "an archived product cannot be edited, so restore it first";
            return Err(CommandError::Conflict(message));
        }
        let mut after = changed(tx, &before, &changes).await?;
        if after == before {
            tx.nothing_to_record();
            return Ok(SavedProduct::of(&before));
        }
        after.version = next;
        store::update(tx.db(), &before, &after).await?;
        finish(tx, &before, after, "edited").await
    }
}
