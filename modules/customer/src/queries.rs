use ecomminux_kernel::api::Read;
use ecomminux_kernel::command::CommandError;
use serde::{Deserialize, Serialize};

use crate::store;

#[derive(Deserialize)]
pub(crate) struct NoInput {}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct Me {
    customer: i64,
    name: String,
    email: String,
}

pub(crate) async fn me(read: Read<NoInput>) -> Result<Me, CommandError> {
    let customer = read.caller.customer_id();
    let customer = customer.ok_or(CommandError::UnknownCaller)?;
    let me = store::me(read.database.read(), customer).await?;
    me.ok_or(CommandError::NotFound("customer"))
}
