use catalog::api::{ChannelCode, open_channel};
use ecomminux_kernel::api::Read;
use ecomminux_kernel::command::CommandError;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::look::{CartNow, look};

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneChannel {
    /// The code of a channel, such as `eu_web`.
    channel: ChannelCode,
}

pub(crate) async fn cart(read: Read<OneChannel>) -> Result<CartNow, CommandError> {
    let channel = open_channel(&read.database, &read.input.channel, None).await?;
    look(&read.database, &read.caller, &channel).await
}
