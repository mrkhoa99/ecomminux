use std::collections::BTreeMap;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx};
use serde::{Deserialize, Serialize};

use super::{EditOption, EditValue, EditVariant, SavedProduct, changed, finish};
use crate::api::EDIT;
use crate::product::{Changes, Product};
use crate::store;

/// Adds a product with all its variants. It starts as a draft.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateProduct {
    pub name: String,
    pub description: Option<String>,
    pub options: Option<Vec<NewOption>>,
    /// At least one, also for a product without options.
    pub variants: Vec<NewVariant>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NewOption {
    pub name: String,
    pub values: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NewVariant {
    pub sku: String,
    pub barcode: Option<String>,
    /// The name of a delivery kind. Without it, `shipped`.
    pub delivery: Option<String>,
    /// A value for each option, such as `Size` and `M`.
    pub values: Option<BTreeMap<String, String>>,
}

impl CreateProduct {
    fn changes(&self) -> Changes {
        let value = |value: &String| EditValue {
            id: None,
            value: value.clone(),
        };
        let option = |option: &NewOption| EditOption {
            id: None,
            name: option.name.clone(),
            values: option.values.iter().map(value).collect(),
        };
        let variant = |variant: &NewVariant| EditVariant {
            id: None,
            sku: Some(variant.sku.clone()),
            barcode: variant.barcode.clone(),
            delivery: variant.delivery.clone(),
            archived: None,
            values: variant.values.clone().map(|values| {
                let some = |(name, value)| (name, Some(value));
                values.into_iter().map(some).collect()
            }),
        };
        Changes {
            name: Some(self.name.clone()),
            description: self.description.clone(),
            options: Some(self.options.iter().flatten().map(option).collect()),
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
        let mut product = changed(tx, &before, &self.changes()).await?;
        product.id = store::insert(tx.db(), &product).await?;
        finish(tx, &before, product, "created").await
    }
}
