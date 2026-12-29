//! What other modules can use.

use ecomminux_kernel::access::Permission;

/// Besides `setting.edit`.
pub const MANAGE: Permission = Permission::new(
    "second_step.manage",
    "Decide which staff need a code from their phone when they sign in",
);

/// The name of the step at the sign-in.
pub const STEP: &str = "phone_code";
