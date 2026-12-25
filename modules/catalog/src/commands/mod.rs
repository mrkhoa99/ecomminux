mod attribute;
mod category;
mod create;
mod edit;
mod market;
mod offer;
mod placement;
mod state;

use std::collections::{HashMap, HashSet};

use ecomminux_kernel::command::{CommandError, Tx, Version};
use serde::{Deserialize, Serialize};

use crate::api::BEFORE_SAVE_PRODUCT;
use crate::attribute as attributes;
use crate::delivery::delivery_kinds;
use crate::product::{Changes, Found, Product, State, key};
use crate::store;

pub use attribute::{AddAttribute, EditAttribute, SavedAttribute};
pub use category::{
    AddCategory, ChangedCategory, DeleteCategory, EditCategory, MoveCategory, SavedCategory,
};
pub use create::{CreateProduct, NewOption, NewVariant};
pub use edit::{EditOption, EditProduct, EditValue, EditVariant};
pub use market::{AddChannel, AddMarket, EditChannel, EditMarket, SavedPlace};
pub use offer::{ChangedOffers, OfferSetting, SetOffers};
pub use placement::PlaceProducts;
pub use state::SetProductState;

/// The kind of the entries for products in the change log.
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

/// Must run before the product is loaded, so that no attribute changes until it is saved. A request
/// without attributes does not need it.
async fn keep_attributes(tx: &mut Tx, changes: &Changes) -> Result<(), CommandError> {
    if codes(changes).next().is_some() {
        attributes::store::keep(tx.db()).await?;
    }
    Ok(())
}

/// The codes of all attributes that the request names.
fn codes(changes: &Changes) -> impl Iterator<Item = &str> {
    let of_variants = changes.variants.iter().map(|variant| &variant.attributes);
    let all = std::iter::once(&changes.attributes).chain(of_variants);
    all.flatten()
        .flat_map(|values| values.keys().map(String::as_str))
}

/// Notes the required attributes that a product on sale does not have.
async fn check_required(
    tx: &mut Tx,
    before: &Product,
    after: &Product,
    places: &HashMap<i64, usize>,
    found: &mut Found,
) -> Result<(), CommandError> {
    if after.state == State::Active {
        let required = attributes::store::required(tx.db()).await?;
        after.check_required(before, &required, places, found);
    }
    Ok(())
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
    let names: HashSet<_> = codes(changes).collect();
    let mut named = HashMap::new();
    if !names.is_empty() {
        let names: Vec<_> = names.into_iter().collect();
        named = attributes::store::named(tx.db(), &names).await?;
    }
    let places = after.apply(changes, &kinds, &named, &mut found);
    check_required(tx, before, &after, &places, &mut found).await?;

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
    store::keep_skus(tx.db(), &list).await?;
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
