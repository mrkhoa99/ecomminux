//! What other modules can use.

use ecomminux_kernel::access::Permission;

pub use crate::seller::{SavedSeller, SetSeller};
pub use crate::store::Kind;

pub const VIEW: Permission = Permission::new(
    "invoicing.view",
    "See invoices and credit notes, with names and addresses",
);

pub const EDIT: Permission = Permission::new(
    "invoicing.edit",
    "Set the company and the numbers on invoices",
);

/// The kind in the change log for an invoice or a credit note. `created` is the only action, because nothing changes them.
pub const DOCUMENT: &str = "invoicing.document";

/// The kind in the change log for the seller of a market. The ID is the one of the market.
pub const SELLER: &str = "invoicing.seller";
