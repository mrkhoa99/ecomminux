//! What other modules can use.

use ecomminux_kernel::access::Permission;

pub use crate::commands::AddItem;

pub const VIEW: Permission = Permission::new("new_module.view", "See the items");

pub const EDIT: Permission = Permission::new("new_module.edit", "Add items");

/// The kind in the change log for an item.
pub const ITEM: &str = "new_module.item";
