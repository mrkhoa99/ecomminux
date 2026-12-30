//! What happens with a parcel after it has left.

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx};
use ecomminux_kernel::hook::Checking;
use inventory::api::{CorrectStock, LevelChange, StockReason};
use sales::api::Cancelling;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{PARCEL, SEND};
use crate::send::{SavedParcel, text};
use crate::store::{self, State};

/// Replaces who brings a parcel, and its number.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditParcel {
    pub parcel: i64,
    pub carrier: Option<String>,
    pub tracking: Option<String>,
}

/// A parcel has come back.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ReturnParcel {
    pub parcel: i64,
    /// Do all of its goods go on the shelf again?
    pub restock: bool,
}

impl Command for EditParcel {
    const NAME: &'static str = "fulfilment.edit_parcel";
    const ACCESS: Access = Access::Needs(&SEND);
    type Output = SavedParcel;

    async fn run(&self, tx: &mut Tx) -> Result<SavedParcel, CommandError> {
        let mut problems = Problems::default();
        let carrier = text("carrier", self.carrier.as_ref(), &mut problems);
        let tracking = text("tracking", self.tracking.as_ref(), &mut problems);
        problems.into_result()?;
        let (id, carrier, tracking) = (self.parcel, carrier.as_deref(), tracking.as_deref());
        if !store::edit(tx.db(), id, carrier, tracking).await? {
            return Err(CommandError::NotFound("parcel"));
        }
        tx.record(PARCEL, id, "edited");
        Ok(SavedParcel { id })
    }
}

impl Command for ReturnParcel {
    const NAME: &'static str = "fulfilment.return_parcel";
    const ACCESS: Access = Access::Needs(&SEND);
    type Output = SavedParcel;

    async fn run(&self, tx: &mut Tx) -> Result<SavedParcel, CommandError> {
        let id = self.parcel;
        let parcel = store::lock(tx.db(), id).await?;
        let parcel = parcel.ok_or(CommandError::NotFound("parcel"))?;
        if parcel.state == State::Returned {
            return Err(CommandError::Conflict("this parcel is back already"));
        }
        if self.restock {
            let changes = parcel.lines.iter().map(|line| LevelChange {
                variant: line.variant,
                change: line.quantity,
            });
            let correct = CorrectStock {
                id: parcel.location,
                changes: changes.collect(),
                reason: StockReason::Returned,
                note: Some(format!("Parcel {id}")),
            };
            tx.run(&correct).await?;
        }
        store::set_returned(tx.db(), id).await?;
        tx.record(PARCEL, id, "returned");
        Ok(SavedParcel { id })
    }
}

/// The buyer must not get both the goods and the money.
pub(crate) async fn no_parcel_is_away(
    mut check: Checking<'_, Cancelling>,
) -> Result<(), CommandError> {
    let order = check.input.order;
    if store::is_away(check.db().await?, order).await? {
        let message = "A parcel of this order has left. Mark it as back first";
        check.refuse("order", "parcel_away", message);
    }
    Ok(())
}
