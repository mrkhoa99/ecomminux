//! What a customer has chosen, if they want their data or their account is deleted.

use catalog::api::{ChannelCode, channel_codes};
use customer::api::{DataOf, Export, Working};
use ecomminux_kernel::command::{CommandError, Database, Tx};
use serde::Serialize;

use crate::api::CHOICE;
use crate::store;

#[derive(Serialize)]
struct Chosen {
    channel: Option<ChannelCode>,
    country: Option<String>,
    postcode: Option<String>,
    shipping_method: Option<String>,
    codes: Vec<String>,
}

pub(crate) fn add<'a>(
    database: &'a Database,
    of: &'a DataOf,
    export: &'a mut Export,
) -> Working<'a> {
    Box::pin(async move {
        let all = store::all(database.read(), &of.owner).await?;
        let channels: Vec<_> = all.iter().map(|(channel, _)| *channel).collect();
        let codes = channel_codes(database.read(), &channels).await?;
        let all = all.into_iter().map(|(channel, choice)| Chosen {
            channel: codes.get(&channel).cloned(),
            country: choice.country,
            postcode: choice.postcode,
            shipping_method: choice.method,
            codes: choice.codes,
        });
        export.add("checkout_choices", &all.collect::<Vec<_>>())
    })
}

pub(crate) fn delete<'a>(tx: &'a mut Tx, of: &'a DataOf) -> Working<'a> {
    Box::pin(delete_all(tx, of))
}

async fn delete_all(tx: &mut Tx, of: &DataOf) -> Result<(), CommandError> {
    for (_, one) in store::lock_all(tx.db(), &of.owner).await? {
        store::delete(tx.db(), one.id).await?;
        tx.record(CHOICE, one.id, "deleted");
    }
    Ok(())
}
