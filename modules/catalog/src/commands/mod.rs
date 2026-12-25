mod create;
mod edit;
mod state;

use std::collections::HashMap;

use ecomminux_kernel::command::{CommandError, Tx, Version};
use serde::{Deserialize, Serialize};

use crate::api::BEFORE_SAVE_PRODUCT;
use crate::delivery::delivery_kinds;
use crate::product::{Changes, Found, Product, key};
use crate::store;

pub use create::{CreateProduct, NewOption, NewVariant};
pub use edit::{EditOption, EditProduct, EditValue, EditVariant};
pub use state::SetProductState;

/// The kind of all entries of this module in the change log.
const PRODUCT: &str = "catalog.product";

/// The answer of every change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedProduct {
    pub id: i64,
    /// Send it with the next edit.
    pub version: Version,
}

impl SavedProduct {
    fn of(product: &Product) -> Self {
        Self {
            id: product.id,
            version: product.version,
        }
    }
}

/// The product after the changes, if nothing is wrong. Nothing is saved yet.
async fn changed(
    tx: &mut Tx,
    before: &Product,
    changes: &Changes,
) -> Result<Product, CommandError> {
    let kinds = delivery_kinds(tx.hooks())?;
    let mut after = before.clone();
    let mut found = Found::default();
    let places = after.apply(changes, &kinds, &mut found);

    let old: HashMap<_, _> = before
        .variants
        .iter()
        .map(|v| (v.id, key(&v.sku)))
        .collect();
    let mut keys = HashMap::new();
    for variant in &after.variants {
        let key = key(&variant.sku);
        if let Some(place) = places.get(&variant.id)
            && old.get(&variant.id) != Some(&key)
        {
            keys.insert(key, *place);
        }
    }
    let list: Vec<_> = keys.keys().cloned().collect();
    let mut taken = store::taken(tx.db(), before.id, &list).await?;
    taken.sort_by_key(|key| keys[key]);
    for key in taken {
        let field = format!("variants[{}].sku", keys[&key]);
        found.add(field, "taken", "Another product has this SKU");
    }
    found.into_problems().into_result()?;
    Ok(after)
}

/// Saves the options and variants, and asks the other modules.
async fn finish(
    tx: &mut Tx,
    before: &Product,
    mut after: Product,
    action: &'static str,
) -> Result<SavedProduct, CommandError> {
    store::save_parts(tx.db(), before, &mut after).await?;
    BEFORE_SAVE_PRODUCT.run(tx, &after).await?;
    tx.record(PRODUCT, after.id, action);
    Ok(SavedProduct::of(&after))
}
