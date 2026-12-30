//! What other modules can use. Who a customer is comes from
//! [`Caller::customer_id`](ecomminux_kernel::access::Caller::customer_id).

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::command::CommandError;
use sqlx::postgres::PgExecutor;

pub use crate::data::{
    AddData, DataOf, DeleteCustomer, DeleteData, Export, Working, when_customer_exports,
    when_customer_is_deleted,
};
pub use crate::group::{AddGroup, ChangedCustomers, DeleteGroup, EditGroup, SavedGroup, SetGroup};
pub use crate::guest::{GuestSignedIn, Move, Moving, when_guest_signs_in};
pub use crate::messenger::{
    ConfirmMessage, MESSENGER, Messenger, ResetMessage, Sending, WarnMessage,
};

/// The kind in the change log for an account.
pub const ACCOUNT: &str = "customer.account";

/// The kind in the change log for a group of customers.
pub const GROUP: &str = "customer.customer_group";

/// The kind in the change log for an address of a customer.
pub const ADDRESS: &str = "customer.address";

pub const VIEW: Permission = Permission::new(
    "customer.view",
    "See customers, with their names, addresses and groups",
);
pub const EDIT: Permission = Permission::new(
    "customer.edit",
    "Change groups of customers, and put customers in them",
);

/// Is not part of [`VIEW`], because the export also has the orders and invoices.
pub const EXPORT: Permission = Permission::new(
    "customer.export",
    "Export everything that the shop has about a customer, also orders and invoices",
);
/// Is not part of [`EDIT`], because nobody can undo it.
pub const DELETE: Permission = Permission::new(
    "customer.delete",
    "Delete accounts of customers. This cannot be undone",
);

/// The ID of the group `general`. Every new customer is in it, and nobody can delete it.
pub const GENERAL: i64 = 1;

/// Is there a group with this ID?
pub async fn group_exists(db: impl PgExecutor<'_>, group: i64) -> Result<bool, CommandError> {
    crate::store::group_exists(db, group).await
}

/// The group of a customer, or `None` if there is no such customer. Never tell it to the customer, because the name is for staff.
pub async fn group_of(db: impl PgExecutor<'_>, customer: i64) -> Result<Option<i64>, CommandError> {
    crate::store::group_of(db, customer).await
}
