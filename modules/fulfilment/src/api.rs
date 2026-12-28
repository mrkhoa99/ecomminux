//! What other modules can use.

use ecomminux_kernel::access::Permission;

pub use crate::parcels::{EditParcel, ReturnParcel};
pub use crate::send::{SaveParcel, SavedParcel, SendParcel};
pub use crate::store::State;

pub const VIEW: Permission = Permission::new(
    "fulfilment.view",
    "See parcels, and the orders that wait for one",
);

pub const SEND: Permission = Permission::new(
    "fulfilment.send",
    "Send parcels, which takes held money, and mark them as back",
);

/// The kind in the change log for a parcel. After `sent`, `returned` comes at most once.
pub const PARCEL: &str = "fulfilment.parcel";
