use catalog::api::open_channel;
use ecomminux_kernel::api::Read;
use ecomminux_kernel::command::CommandError;
use serde::Deserialize;

use crate::look::{CartNow, look};

#[derive(Deserialize)]
pub(crate) struct OneChannel {
    channel: i64,
}

pub(crate) async fn cart(read: Read<OneChannel>) -> Result<CartNow, CommandError> {
    let channel = open_channel(&read.database, read.input.channel, None).await?;
    look(&read.database, &read.caller, &channel).await
}
