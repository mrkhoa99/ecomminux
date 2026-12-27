//! What other modules can use.

use ecomminux_kernel::access::Permission;

pub use crate::levels::{
    CorrectStock, CountStock, CountedLevel, LevelChange, SavedLevel, SavedLevels, StockReason,
};
pub use crate::load::LoadStock;
pub use crate::locations::{AddLocation, EditLocation, SavedLocation};
pub use crate::markets::{SavedMarketLocations, SetMarketLocations};
pub use crate::reservations::{
    AvailableStock, ReleaseStock, ReserveStock, ShipStock, StockLine, available_stock,
};
pub use crate::store::reservations::{ReservedStock, of_order as reserved_stock};
pub use crate::store::{
    LocationInfo, StockLevel, all_locations as locations, of_variants as stock_levels,
};

pub const VIEW: Permission = Permission::new(
    "inventory.view",
    "See locations, stock levels and their history",
);

pub const EDIT: Permission = Permission::new("inventory.edit", "Count and correct stock");

/// Is not part of [`EDIT`], so that somebody who counts shelves cannot add a warehouse.
pub const MANAGE_LOCATIONS: Permission =
    Permission::new("inventory.manage_locations", "Add and change locations");

/// The kind in the change log for a variant with another level or other reservations. The ID is the one of the variant.
pub const VARIANT: &str = "inventory.variant";

/// The kind in the change log for a location.
pub const LOCATION: &str = "inventory.location";

/// The kind in the change log for a market with other locations. The ID is the one of the market.
pub const MARKET: &str = "inventory.market";
