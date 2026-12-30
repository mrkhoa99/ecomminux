use std::collections::BTreeMap;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    EditOption, EditValue, EditVariant, SavedProduct, changed, finish, keep_attributes,
    options_of_type,
};
use crate::api::EDIT;
use crate::product::{Changes, Product};
use crate::store;

/// Adds a product with all its variants. It starts as a draft.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CreateProduct {
    pub name: String,
    /// A kind of product that staff have defined.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub product_type: Option<i64>,
    pub description: Option<String>,
    /// Values by the code of their attribute. `None` removes one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attributes: Option<BTreeMap<String, Option<Value>>>,
    /// Without them, the product gets those of its type.
    pub options: Option<Vec<NewOption>>,
    /// At least one, also for a product without options.
    pub variants: Vec<NewVariant>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NewOption {
    pub name: String,
    pub values: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NewVariant {
    pub sku: String,
    pub barcode: Option<String>,
    /// The name of a delivery kind. Without it, `shipped`.
    pub delivery: Option<String>,
    /// A value for each option, such as `Size` and `M`.
    pub values: Option<BTreeMap<String, String>>,
    /// Values by the code of their attribute. `None` removes one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attributes: Option<BTreeMap<String, Option<Value>>>,
}

impl From<&NewOption> for EditOption {
    fn from(option: &NewOption) -> Self {
        let value = |value: &String| EditValue {
            id: None,
            value: value.clone(),
        };
        Self {
            id: None,
            name: option.name.clone(),
            values: option.values.iter().map(value).collect(),
        }
    }
}

impl CreateProduct {
    fn changes(&self) -> Changes {
        let variant = |variant: &NewVariant| EditVariant {
            id: None,
            sku: Some(variant.sku.clone()),
            barcode: variant.barcode.clone(),
            delivery: variant.delivery.clone(),
            archived: None,
            attributes: variant.attributes.clone(),
            values: variant.values.clone().map(|values| {
                let some = |(name, value)| (name, Some(value));
                values.into_iter().map(some).collect()
            }),
        };
        Changes {
            product_type: self.product_type,
            state: None,
            name: Some(self.name.clone()),
            description: self.description.clone(),
            attributes: self.attributes.clone(),
            options: Some(
                self.options
                    .iter()
                    .flatten()
                    .map(EditOption::from)
                    .collect(),
            ),
            variants: self.variants.iter().map(variant).collect(),
            value_field: "",
        }
    }
}

impl Command for CreateProduct {
    const NAME: &'static str = "catalog.create_product";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedProduct;

    // The input is checked here and not in `validate`, so that a taken SKU is named together with
    // all other problems.
    async fn run(&self, tx: &mut Tx) -> Result<SavedProduct, CommandError> {
        let before = Product::empty();
        let mut changes = self.changes();
        keep_attributes(tx, &changes).await?;
        if self.options.is_none() {
            changes.options = options_of_type(tx, self.product_type).await?;
        }
        let mut product = changed(tx, &before, &changes).await?;
        product.id = store::insert(tx.db(), &product).await?;
        finish(tx, &before, product, "created").await
    }
}
