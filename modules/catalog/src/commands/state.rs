use std::collections::HashMap;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{PRODUCT, SavedProduct, check_required, finish, type_of};
use crate::api::EDIT;
use crate::product::{Found, State};
use crate::store;

/// Puts a product on sale, makes it a draft again, or archives it.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetProductState {
    pub id: i64,
    /// The version that the caller read. It does not matter if the product already has this state.
    pub version: Version,
    pub state: State,
}

impl Command for SetProductState {
    const NAME: &'static str = "catalog.set_product_state";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedProduct;

    async fn run(&self, tx: &mut Tx) -> Result<SavedProduct, CommandError> {
        store::lock(tx.db(), self.id).await?;
        let before = store::load(tx.db(), self.id).await?;
        let action = match (before.state, self.state) {
            (old, new) if old == new => {
                tx.nothing_to_record();
                return Ok(SavedProduct::of(&before));
            }
            (State::Archived, State::Active) => {
                let message = "an archived product cannot be sold, so make it a draft first";
                return Err(CommandError::Conflict(message));
            }
            (State::Archived, _) => "restored",
            (_, State::Archived) => "archived",
            (_, State::Active) => "activated",
            (_, State::Draft) => "made_draft",
        };
        let mut after = before.clone();
        after.version = self.version.check(before.version)?;
        after.state = self.state;
        if after.state == State::Active && !after.has_open_variant() {
            let message = "an active product needs a variant that is not archived";
            return Err(CommandError::Conflict(message));
        }
        let mut found = Found::default();
        let own = type_of(tx, before.product_type).await?;
        let types = [own.as_ref(), own.as_ref()];
        check_required(tx, &before, &after, types, &HashMap::new(), &mut found).await?;
        found.into_problems().into_result()?;
        store::update(tx.db(), &before, &after).await?;
        if after.state == State::Active {
            return finish(tx, &before, after, action).await;
        }
        // Other modules are not asked, see `BEFORE_SAVE_PRODUCT`.
        tx.record(PRODUCT, after.id, action);
        Ok(SavedProduct::of(&after))
    }
}
