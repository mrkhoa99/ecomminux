mod attribute;
mod category;
mod create;
mod edit;
mod image;
mod label;
mod language;
mod load;
mod market;
mod offer;
mod placement;
mod product_type;
mod special;
mod state;

use std::collections::{BTreeSet, HashMap, HashSet};

use ecomminux_kernel::command::{CommandError, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::BEFORE_SAVE_PRODUCT;
use crate::attribute as attributes;
use crate::delivery::delivery_kinds;
use crate::image::store as images;
use crate::product::{Changes, Found, Product, State, key};
use crate::product_type::{self as types, ProductType};
use crate::store;

pub use attribute::{AddAttribute, EditAttribute, SavedAttribute};
pub use category::{
    AddCategory, ChangedCategory, DeleteCategory, EditCategory, MoveCategory, SavedCategory,
};
pub use create::{CreateProduct, NewOption, NewVariant};
pub use edit::{EditOption, EditProduct, EditValue, EditVariant};
pub use image::{ImageChange, SavedImages, SetImages};
pub use label::{
    NewWord, SavedTranslation, SavedWord, SavedWords, TranslateAttribute, TranslateCategory,
    TranslateWords,
};
pub use language::{AddLanguage, EditLanguage, RemoveLanguage, RemovedLanguage, SavedLanguage};
pub use load::LoadProduct;
pub use market::{AddChannel, AddMarket, EditChannel, EditMarket, SavedPlace};
pub use offer::{ChangedOffers, OfferSetting, SetOffers};
pub use placement::PlaceProducts;
pub use product_type::{AddProductType, EditProductType, SavedProductType};
pub use special::{SavedSpecialValues, SetSpecialValues};
pub use state::SetProductState;

/// The kind of the entries for products in the change log.
pub(crate) const PRODUCT: &str = "catalog.product";

/// The answer of every change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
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

/// Must run before the product is loaded, so that no attribute and no type changes until it is saved. A
/// request without attributes and type does not need it.
async fn keep_attributes(tx: &mut Tx, changes: &Changes) -> Result<(), CommandError> {
    if changes.product_type.is_some() || codes(changes).next().is_some() {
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

/// The type with this ID, or `None` if there is no ID or no such type.
async fn type_of(tx: &mut Tx, id: Option<i64>) -> Result<Option<ProductType>, CommandError> {
    let Some(id) = id else { return Ok(None) };
    match types::store::load(tx.db(), id).await {
        Err(CommandError::NotFound(_)) => Ok(None),
        product_type => product_type.map(Some),
    }
}

/// The options that a new product gets from its type.
async fn options_of_type(
    tx: &mut Tx,
    id: Option<i64>,
) -> Result<Option<Vec<EditOption>>, CommandError> {
    let own = type_of(tx, id).await?;
    Ok(own.map(|own| own.options.iter().map(EditOption::from).collect()))
}

/// Notes the values that a product has, but its new type does not.
async fn check_new_type(
    tx: &mut Tx,
    product: &Product,
    new: &ProductType,
    found: &mut Found,
) -> Result<(), CommandError> {
    let of_variants = product.variants.iter().map(|variant| &variant.attributes);
    let all = std::iter::once(&product.attributes).chain(of_variants);
    let mut codes: BTreeSet<_> = all.flat_map(|values| values.keys().cloned()).collect();
    codes.extend(types::store::other_values(tx.db(), product.id).await?);
    codes.retain(|code| !new.has(code));
    if !codes.is_empty() {
        let codes = codes.into_iter().collect::<Vec<_>>().join(", ");
        let message = format!("The product has values that this type does not have: {codes}");
        found.add("type", "in_use", &message);
    }
    Ok(())
}

/// Notes the required attributes that a product on sale does not have.
async fn check_required(
    tx: &mut Tx,
    before: &Product,
    after: &Product,
    types: [Option<&ProductType>; 2],
    places: &HashMap<i64, usize>,
    found: &mut Found,
) -> Result<(), CommandError> {
    if after.state == State::Active {
        let required = attributes::store::required(tx.db()).await?;
        after.check_required(before, &required, types, places, found);
    }
    Ok(())
}

/// Notes the images that are linked to an option value which is gone.
async fn check_images(
    tx: &mut Tx,
    before: &Product,
    after: &Product,
    found: &mut Found,
) -> Result<(), CommandError> {
    let values = |product: &Product| -> HashSet<i64> {
        let values = product.options.iter().flat_map(|option| &option.values);
        values.map(|value| value.id).collect()
    };
    let gone: Vec<_> = values(before).difference(&values(after)).copied().collect();
    if gone.is_empty() {
        return Ok(());
    }
    let images = images::linked_to(tx.db(), &gone).await?;
    if !images.is_empty() {
        let images: Vec<_> = images.iter().map(i64::to_string).collect();
        let images = images.join(", ");
        let message = format!("Images are linked to a value that is left out: {images}");
        found.add("options", "in_use", &message);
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
    after.state = changes.state.unwrap_or(before.state);
    let mut found = Found::default();
    let names: HashSet<_> = codes(changes).collect();
    let mut named = HashMap::new();
    if !names.is_empty() {
        let names: Vec<_> = names.into_iter().collect();
        named = attributes::store::named(tx.db(), &names).await?;
    }
    let old_type = type_of(tx, before.product_type).await?;
    let mut new_type = old_type.clone();
    let is_new_type = changes.product_type.is_some() && changes.product_type != before.product_type;
    if is_new_type {
        new_type = type_of(tx, changes.product_type).await?;
        new_type = new_type.filter(|new| !new.archived);
        if new_type.is_none() {
            let message = "The shop does not have this type, or it is archived";
            found.add("type", "unknown", message);
        }
        after.product_type = changes.product_type;
    }
    let places = after.apply(changes, &kinds, &named, new_type.as_ref(), &mut found);
    if is_new_type && let Some(new) = &new_type {
        check_new_type(tx, &after, new, &mut found).await?;
    }
    let types = [old_type.as_ref(), new_type.as_ref()];
    check_required(tx, before, &after, types, &places, &mut found).await?;

    check_images(tx, before, &after, &mut found).await?;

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
    taken.sort_by_key(|(key, _)| keys[key]);
    for (key, owner) in taken {
        let field = format!("variants[{}].sku", keys[&key]);
        let message = format!("Product {owner} has this SKU");
        found.add(field, "taken", &message);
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
