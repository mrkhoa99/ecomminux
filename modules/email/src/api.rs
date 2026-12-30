//! What other modules can use.

use ecomminux_kernel::access::Permission;

/// The code for a new password goes through these settings. So without this permission, whoever may edit settings could become an
/// owner.
pub const EDIT_SERVER: Permission = Permission::new(
    "email.edit_server",
    "Change the mail server and the emails for staff. Whoever has this can take over every account",
);

/// Is not a part of [`EDIT_SERVER`], so that somebody can write the texts for customers without the way to an owner.
pub const EDIT_RESET: Permission = Permission::new(
    "email.edit_reset",
    "Change the link and the text for a new password of a customer. Whoever has this can take over accounts of customers",
);

pub const SEND_TRIAL: Permission = Permission::new(
    "email.send_trial",
    "Send a trial email to the address of the shop",
);
