use std::collections::BTreeMap;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Load, LoadResult, Loaded};
use ecomminux_kernel::command::{Command, CommandError, Database, Problems, Temporary, Tx};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::{
    NewOption, OfferSetting, PRODUCT, SavedProduct, changed, finish, keep_attributes,
    options_of_type,
};
use crate::api::EDIT;
use crate::attribute::store as attributes;
use crate::load::images::{self, LoadImage};
use crate::load::places::{LoadSpecial, Places};
use crate::load::store::{self as keys, Owner};
use crate::load::{LoadState, LoadVariant, Plan, is_source};
use crate::product::{Changes, Found, Product, State, key};
use crate::store;

/// Adds or changes one product of another program. It changes only what is given, and never takes away
/// a variant, an option or a value.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
pub struct LoadProduct {
    /// The program that the product comes from, such as `erp`.
    pub source: String,
    /// The name of the product in the source.
    pub key: String,
    #[serde(rename = "type")]
    pub product_type: Option<i64>,
    /// Without it, a new product is a draft.
    pub state: Option<LoadState>,
    /// A new product needs one.
    pub name: Option<String>,
    /// An empty text removes it.
    pub description: Option<String>,
    /// Values by the code of their attribute. `None` removes one.
    pub attributes: Option<BTreeMap<String, Option<Value>>>,
    pub options: Option<Vec<NewOption>>,
    /// A new product needs at least one.
    pub variants: Option<Vec<LoadVariant>>,
    /// Paths of categories, such as `["Clothes", "T-shirts"]`. The product is added where it is not yet.
    pub categories: Option<Vec<Vec<String>>>,
    /// Paths of categories that the product is taken out of.
    pub not_in_categories: Option<Vec<Vec<String>>>,
    /// Settings by the code of the market.
    pub markets: Option<BTreeMap<String, OfferSetting>>,
    pub channels: Option<BTreeMap<String, OfferSetting>>,
    /// Values for markets, channels and languages.
    pub special: Option<Vec<LoadSpecial>>,
    /// All images of this source, in their order. A job fetches them after the load.
    pub images: Option<Vec<LoadImage>>,
    #[serde(skip)]
    pub(crate) fingerprint: [u8; 32],
}

impl LoadProduct {
    /// Does it say more than what belongs to the product itself?
    pub(crate) fn has_places(&self) -> bool {
        self.categories.is_some()
            || self.not_in_categories.is_some()
            || self.markets.is_some()
            || self.channels.is_some()
            || self.special.is_some()
    }

    /// Nobody can change an attribute until the line is saved. It comes before the locks of the SKUs, as
    /// in all commands.
    async fn keep_attributes(&self, tx: &mut Tx, changes: &Changes) -> Result<(), CommandError> {
        let special = self.special.iter().flatten();
        if special
            .filter_map(|one| one.attributes.as_ref())
            .any(|all| !all.is_empty())
        {
            return attributes::keep(tx.db()).await;
        }
        keep_attributes(tx, changes).await
    }

    /// In lower case, each once.
    fn skus(&self) -> Vec<String> {
        let variants = self.variants.iter().flatten();
        let mut skus: Vec<_> = variants.map(|variant| key(&variant.sku)).collect();
        skus.retain(|sku| !sku.is_empty());
        skus.sort_unstable();
        skus.dedup();
        skus
    }

    fn refuse_others(&self, others: &[(String, i64)]) -> CommandError {
        let mut found = Found::default();
        for (place, variant) in self.variants.iter().flatten().enumerate() {
            let sku = key(&variant.sku);
            if let Some((_, id)) = others.iter().find(|(other, _)| *other == sku) {
                let message = format!("Product {id} has this SKU, and this line is not for it");
                found.add(format!("variants[{place}].sku"), "taken", &message);
            }
        }
        CommandError::Invalid(found.into_problems())
    }
}

impl Command for LoadProduct {
    const NAME: &'static str = "catalog.load_product";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = Loaded;

    fn validate(&self, problems: &mut Problems) {
        let length = self.key.chars().count();
        let valid = (1..=200).contains(&length) && !self.key.contains(char::is_control);
        let message = "Enter 1 to 200 characters, without control characters";
        problems.check(valid, "key", "invalid", message);
        Self::check_source(&self.source, problems);
    }

    async fn run(&self, tx: &mut Tx) -> Result<Loaded, CommandError> {
        let skus = self.skus();
        let owner = keys::owner(tx.db(), &self.source, &self.key, &skus).await?;
        let id = match &owner {
            Owner::Others(others) => return Err(self.refuse_others(others)),
            Owner::Known(id) | Owner::BySku(id) => Some(*id),
            Owner::New => None,
        };
        let mut found = Found::default();
        let places = Places::find(tx, self, id, &mut found).await?;
        images::check(self.images.as_deref().unwrap_or_default(), &mut found);
        places.lock_categories(tx).await?;
        // Everything else is locked in the same order as when a product is created or edited.
        let mut before = Product::empty();
        if let Some(id) = id {
            store::lock(tx.db(), id).await?;
            self.keep_attributes(tx, &Plan::new(self, &before).changes)
                .await?;
            before = store::load(tx.db(), id).await?;
        } else {
            self.keep_attributes(tx, &Plan::new(self, &before).changes)
                .await?;
            store::keep_skus(tx.db(), &skus).await?;
        }
        // Another caller may have been faster while this one waited. A known key never changes.
        if !matches!(owner, Owner::Known(_))
            && owner != keys::owner(tx.db(), &self.source, &self.key, &skus).await?
        {
            return Err(CommandError::Temporary(Temporary::Busy));
        }
        if before.state == State::Archived {
            let message = "the product is archived, so a load does not change it";
            return Err(CommandError::Conflict(message));
        }

        let mut plan = Plan::new(self, &before);
        if owner == Owner::New && self.options.is_none() {
            plan.changes.options = options_of_type(tx, self.product_type).await?;
        }
        let after = changed(tx, &before, &plan.changes).await;
        let after = with_problems(after.map_err(|error| plan.name_fields(error)), found)?;
        let (saved, mut result) = save(tx, &before, after).await?;
        let mut is_changed = places.save(tx, saved.id).await?;
        if let Some(list) = &self.images {
            is_changed |= images::save(tx, &self.source, saved.id, list).await?;
        }
        if is_changed && result == LoadResult::Unchanged {
            result = LoadResult::Changed;
        }
        keys::save(tx.db(), self, saved.id, saved.version).await?;
        Places::check_saved(tx, self, saved.id).await?;
        // Also if only an image is on its way. The change log has it when it arrives.
        tx.nothing_to_record();
        Ok(Loaded {
            result,
            id: saved.id,
        })
    }
}

/// Names the mistakes of the product and of its places together.
fn with_problems(
    after: Result<Product, CommandError>,
    places: Found,
) -> Result<Product, CommandError> {
    let of_places = places.into_problems();
    let mut all = match after {
        Ok(after) => return of_places.into_result().map(|()| after),
        Err(CommandError::Invalid(problems)) => problems,
        Err(error) => return Err(error),
    };
    for problem in of_places.iter() {
        all.add(problem.field.clone(), problem.code, problem.message.clone());
    }
    Err(CommandError::Invalid(all))
}

/// Saves the product itself. `before` is empty for a new one.
async fn save(
    tx: &mut Tx,
    before: &Product,
    mut after: Product,
) -> Result<(SavedProduct, LoadResult), CommandError> {
    let new_state = match after.state {
        state if state == before.state => None,
        State::Active => Some("activated"),
        _ => Some("made_draft"),
    };
    if before.id == 0 {
        after.id = store::insert(tx.db(), &after).await?;
        let saved = finish(tx, before, after, "created").await?;
        if let Some(action) = new_state {
            tx.record(PRODUCT, saved.id, action);
        }
        return Ok((saved, LoadResult::Added));
    }
    if after == *before {
        return Ok((SavedProduct::of(before), LoadResult::Unchanged));
    }
    let is_edited = Product {
        state: before.state,
        ..after.clone()
    } != *before;
    after.version = before.version.check(before.version)?;
    store::update(tx.db(), before, &after).await?;
    let action = new_state.filter(|_| !is_edited).unwrap_or("edited");
    let saved = finish(tx, before, after, action).await?;
    if let Some(action) = new_state.filter(|_| is_edited) {
        tx.record(PRODUCT, saved.id, action);
    }
    Ok((saved, LoadResult::Changed))
}

impl LoadProduct {
    fn check_source(source: &str, problems: &mut Problems) {
        let message = "Enter 1 to 40 lowercase letters, digits, \"-\" or \"_\"";
        problems.check(is_source(source), "source", "invalid", message);
    }
}

impl Load for LoadProduct {
    fn check_address(address: &BTreeMap<String, String>, problems: &mut Problems) {
        let source = address.get("source").map(String::as_str);
        Self::check_source(source.unwrap_or_default(), problems);
    }

    fn key(&self) -> &str {
        &self.key
    }

    /// Two new products with the same SKU would otherwise be saved in any order.
    fn marks(&self) -> Vec<String> {
        self.skus()
    }

    fn set_fingerprint(&mut self, fingerprint: [u8; 32]) {
        self.fingerprint = fingerprint;
    }

    async fn unchanged(
        database: &Database,
        lines: &[Self],
    ) -> Result<Vec<Option<i64>>, CommandError> {
        keys::unchanged(database.read(), lines).await
    }
}
