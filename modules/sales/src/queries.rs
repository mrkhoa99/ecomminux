use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::CommandError;
use serde::Deserialize;

use crate::store::{self, Order, OrderSummary};
use crate::unpaid::{WithToPay, with_to_pay};
use crate::{api, number};

#[derive(Deserialize)]
pub(crate) struct OwnOrder {
    number: String,
}

/// The number is on parcels, so it alone opens nothing.
pub(crate) async fn own_order(read: Read<OwnOrder>) -> Result<WithToPay, CommandError> {
    let number = number::read(&read.input.number);
    let owner = read.caller.to_string();
    let found = store::by_number(read.database.read(), &number, &owner).await?;
    let order = found.ok_or(CommandError::NotFound("order"))?;
    with_to_pay(&read.database, order).await
}

#[derive(Deserialize)]
pub(crate) struct OneOrder {
    pub(crate) order: i64,
}

pub(crate) async fn order(read: Read<OneOrder>) -> Result<Order, CommandError> {
    api::order(&read.database, read.input.order).await
}

#[derive(Deserialize)]
pub(crate) struct NoInput {}

pub(crate) async fn list_orders(
    read: Read<NoInput>,
    page: PageRequest,
) -> Result<Page<OrderSummary>, CommandError> {
    let (before, limit) = (page.after()?, page.one_more());
    let found = store::newest(read.database.read(), before, limit).await?;
    Ok(Page::new(found, &page, |order| order.id))
}
