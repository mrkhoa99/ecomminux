//! The carts of a customer who wants their data, or whose account is deleted.

use catalog::api::{ChannelCode, channel_codes};
use customer::api::{DataOf, Export, Working};
use ecomminux_kernel::command::{CommandError, Database, Tx};
use serde::Serialize;

use crate::api::CART;
use crate::store;

#[derive(Serialize)]
struct Line {
    channel: Option<ChannelCode>,
    variant: i64,
    quantity: i64,
}

pub(crate) fn add<'a>(
    database: &'a Database,
    of: &'a DataOf,
    export: &'a mut Export,
) -> Working<'a> {
    Box::pin(async move {
        let lines = store::all_lines(database.read(), &of.owner).await?;
        let channels: Vec<_> = lines.iter().map(|(channel, ..)| *channel).collect();
        let codes = channel_codes(database.read(), &channels).await?;
        let lines = lines.into_iter().map(|(channel, variant, quantity)| Line {
            channel: codes.get(&channel).cloned(),
            variant,
            quantity,
        });
        export.add("cart_lines", &lines.collect::<Vec<_>>())
    })
}

pub(crate) fn delete<'a>(tx: &'a mut Tx, of: &'a DataOf) -> Working<'a> {
    Box::pin(delete_all(tx, of))
}

async fn delete_all(tx: &mut Tx, of: &DataOf) -> Result<(), CommandError> {
    for (cart, _) in store::lock_all(tx.db(), &of.owner).await? {
        store::delete(tx.db(), cart).await?;
        tx.record(CART, cart, "deleted");
    }
    Ok(())
}
