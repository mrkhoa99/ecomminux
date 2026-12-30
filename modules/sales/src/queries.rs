use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::{CommandError, Problems};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::api;
use crate::store::{self, Order, OrderSummary};
use crate::unpaid::{WithToPay, with_to_pay};

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OwnOrder {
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

#[derive(Deserialize, JsonSchema)]
pub(crate) struct Kind {
    guest: Option<u8>,
}

pub(crate) async fn list_orders(
    read: Read<Kind>,
    page: PageRequest,
) -> Result<Page<OrderSummary>, CommandError> {
    let guest = read.input.guest;
    if guest.is_some_and(|guest| guest > 1) {
        let mut problems = Problems::default();
        problems.add("guest", "invalid", "Use 1 for guests, or 0 for customers");
        return Err(CommandError::Invalid(problems));
    }
    let (before, limit) = (page.after()?, page.one_more());
    let found = store::newest(read.database.read(), before, guest, limit).await?;
    Ok(Page::new(found, &page, |order| order.id))
}
