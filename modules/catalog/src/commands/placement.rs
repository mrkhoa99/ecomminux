use std::collections::{BTreeSet, HashMap, HashSet};

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::PRODUCT;
use super::category::{CATEGORY, ChangedCategory};
use crate::api::EDIT;
use crate::category::{Position, Target, store};
use crate::market;
use crate::product::Found;

const MOST_PRODUCTS: usize = 1000;

/// Adds products to a category, moves them inside it, or removes them. The products do not change.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PlaceProducts {
    /// The category.
    pub id: i64,
    /// Products to add or move, in this order. Without `position` and `after`, new ones come last, and
    /// the others stay where they are.
    pub put: Option<Vec<i64>>,
    pub remove: Option<Vec<i64>>,
    pub position: Option<Position>,
    pub after: Option<i64>,
}

impl PlaceProducts {
    fn check(&self, known: &HashMap<i64, bool>, target: Option<Target>, found: &mut Found) {
        let put = self.put.as_deref().unwrap_or_default();
        let remove = self.remove.as_deref().unwrap_or_default();
        if target.is_some() && put.is_empty() {
            let message = "Name the products for this place";
            found.add("put", "required", message);
        }
        let mut named = HashSet::new();
        for (field, list) in [("put", put), ("remove", remove)] {
            for (place, id) in list.iter().enumerate() {
                let field_name = format!("{field}[{place}]");
                if !named.insert(*id) {
                    found.add(field_name, "repeated", "Name each product once");
                } else if field == "put" && !known.contains_key(id) {
                    found.add(field_name, "unknown", "This product does not exist");
                }
            }
        }
        if let Some(Target::After(id)) = target
            && (named.contains(&id) || known.get(&id) != Some(&true))
        {
            let message = "This is not another product of this category";
            found.add("after", "unknown", message);
        }
    }
}

impl Command for PlaceProducts {
    const NAME: &'static str = "catalog.place_products";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ChangedCategory;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedCategory, CommandError> {
        let id = self.id;
        store::lock_products(tx.db(), id).await?;
        let mut found = Found::default();
        let mut named = [self.put.clone(), self.remove.clone()].map(Option::unwrap_or_default);
        if named[0].len() + named[1].len() > MOST_PRODUCTS {
            let message = "Send at most 1000 products in one request";
            let mut problems = Problems::default();
            problems.add("put", "too_many", message);
            return Err(CommandError::Invalid(problems));
        }
        let target = Target::read(self.position, self.after, &mut found);
        let mut all = named.concat();
        all.extend(self.after);
        // Whether each product that exists is in the category.
        let known = store::known(tx.db(), id, &all).await?;
        let known: HashMap<_, _> = known.into_iter().collect();
        self.check(&known, target, &mut found);
        found.into_problems().into_result()?;

        let is_inside = |product: &i64| known.get(product) == Some(&true);
        let [put, remove] = &mut named;
        remove.retain(is_inside);
        if target.is_none() {
            put.retain(|product| !is_inside(product));
        }
        if put.is_empty() && remove.is_empty() {
            tx.nothing_to_record();
            return Ok(ChangedCategory { id });
        }
        // The category comes first, and then the products in the order of their IDs, as in every command.
        let changed: BTreeSet<_> = put.iter().chain(remove.iter()).copied().collect();
        let changed: Vec<_> = changed.into_iter().collect();
        market::store::lock_products(tx.db(), &changed).await?;
        // A product that moves is taken out first, so that its old place is free.
        remove.extend(put.iter().copied().filter(is_inside));
        store::remove_products(tx.db(), id, remove).await?;
        let mut have_others_moved = false;
        if !put.is_empty() {
            let target = target.unwrap_or(Target::Last);
            have_others_moved = store::add_products(tx.db(), id, put, target).await?;
        }
        for product in changed {
            tx.record(PRODUCT, product, "categories_changed");
        }
        tx.record(CATEGORY, id, "products_changed");
        if have_others_moved {
            tx.record(CATEGORY, id, "places_changed");
        }
        Ok(ChangedCategory { id })
    }
}
