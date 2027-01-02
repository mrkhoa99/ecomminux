use ecomminux_kernel::api::Read;
use ecomminux_kernel::command::CommandError;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::api;
use crate::store::Order;
use crate::unpaid::{WithToPay, with_to_pay};

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OwnOrder {
    /// The number of an order, as the buyer has it.
    number: String,
}

/// The number is on parcels, so it alone opens nothing.
pub(crate) async fn own_order(read: Read<OwnOrder>) -> Result<WithToPay, CommandError> {
    let order = api::own_order(&read.database, &read.caller, &read.input.number).await?;
    with_to_pay(&read.database, order).await
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneOrder {
    pub(crate) order: i64,
}

pub(crate) async fn order(read: Read<OneOrder>) -> Result<Order, CommandError> {
    api::order(&read.database, read.input.order).await
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct NoInput {}
