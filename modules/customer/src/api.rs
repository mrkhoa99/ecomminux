//! What other modules can use. Who a customer is comes from
//! [`Caller::customer_id`](ecomminux_kernel::access::Caller::customer_id).

pub use crate::messenger::{MESSENGER, Messenger, ResetMessage, Sending};

/// The kind in the change log for an account.
pub const ACCOUNT: &str = "customer.account";
