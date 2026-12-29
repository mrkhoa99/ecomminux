//! What other modules can use.

use catalog::api::ChannelCode;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::command::{CommandError, Database};

pub use crate::commands::{ChangedChoice, ForgetChoices, SetAddress, SetCodes, SetShippingMethod};
pub use crate::record::{Calculation, DiscountAgain, LineAgain, TotalsAgain};
pub use crate::totals::{AppliedDiscount, Code, Destination, LineTotals, Missing, Totals};

/// The kind in the change log for what a buyer has chosen.
pub const CHOICE: &str = "checkout.choice";

/// What the cart of a buyer costs now with everything, and what is missing for an order.
///
/// Ask before the transaction of a command begins, because companies for shipping and tax can take seconds. If they do not answer, the
/// error is [`Temporary`](ecomminux_kernel::command::CommandError::Temporary).
pub async fn totals(
    database: &Database,
    caller: &Caller,
    channel: &ChannelCode,
) -> Result<Totals, CommandError> {
    crate::totals::find(database, caller, channel).await
}
