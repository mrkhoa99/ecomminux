use std::collections::BTreeMap;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Load, LoadResult, Loaded};
use ecomminux_kernel::command::{Command, CommandError, Database, Problems, Temporary, Tx};
use serde::Deserialize;
use serde_json::Value;

use super::{NewOption, PRODUCT, changed, finish, keep_attributes, options_of_type};
use crate::api::EDIT;
use crate::load::store::{self as keys, Owner};
use crate::load::{LoadState, LoadVariant, Plan, is_source};
use crate::product::{Found, Product, State, key};
use crate::store;

/// Adds or changes one product of another program. It changes only what is given, and never takes away
/// a variant, an option or a value.
#[derive(Clone, Debug, Deserialize)]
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
    #[serde(skip)]
    pub(crate) fingerprint: [u8; 32],
}

impl LoadProduct {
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
        // Everything is locked in the same order as when a product is created or edited.
        let mut before = Product::empty();
        match &owner {
            Owner::Others(others) => return Err(self.refuse_others(others)),
            Owner::Known(id) | Owner::BySku(id) => {
                store::lock(tx.db(), *id).await?;
                keep_attributes(tx, &Plan::new(self, &before).changes).await?;
                before = store::load(tx.db(), *id).await?;
            }
            Owner::New => {
                keep_attributes(tx, &Plan::new(self, &before).changes).await?;
                store::keep_skus(tx.db(), &skus).await?;
            }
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
        let mut after = changed(tx, &before, &plan.changes)
            .await
            .map_err(|error| plan.name_fields(error))?;
        let new_state = match after.state {
            state if state == before.state => None,
            State::Active => Some("activated"),
            _ => Some("made_draft"),
        };
        if owner == Owner::New {
            after.id = store::insert(tx.db(), &after).await?;
            let saved = finish(tx, &before, after, "created").await?;
            if let Some(action) = new_state {
                tx.record(PRODUCT, saved.id, action);
            }
            keys::save(tx.db(), self, saved.id, saved.version).await?;
            return Ok(Loaded {
                result: LoadResult::Added,
                id: saved.id,
            });
        }
        if after == before {
            keys::save(tx.db(), self, before.id, before.version).await?;
            tx.nothing_to_record();
            return Ok(Loaded {
                result: LoadResult::Unchanged,
                id: before.id,
            });
        }
        let is_edited = Product {
            state: before.state,
            ..after.clone()
        } != before;
        after.version = before.version.check(before.version)?;
        store::update(tx.db(), &before, &after).await?;
        let action = new_state.filter(|_| !is_edited).unwrap_or("edited");
        let saved = finish(tx, &before, after, action).await?;
        if let Some(action) = new_state.filter(|_| is_edited) {
            tx.record(PRODUCT, saved.id, action);
        }
        keys::save(tx.db(), self, saved.id, saved.version).await?;
        Ok(Loaded {
            result: LoadResult::Changed,
            id: saved.id,
        })
    }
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
