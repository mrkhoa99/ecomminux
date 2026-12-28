//! What other modules can use.

use ecomminux_kernel::access::Permission;

pub const SEND_TRIAL: Permission = Permission::new(
    "email.send_trial",
    "Send a trial email to the address of the shop",
);
