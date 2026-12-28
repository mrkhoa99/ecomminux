//! What other modules can use.

use catalog::api::{DeliveryKind, Shipped};
use ecomminux_kernel::access::Permission;
use ecomminux_kernel::file::{FileKind, FileType, LARGEST_FILE};

pub use crate::files::{SavedFiles, SetFiles};
pub use crate::start::{RenewDownloads, SaveDownload, StartDownload, StartedDownload};

pub const VIEW: Permission = Permission::new(
    "download.view",
    "See the files of products, and what buyers have downloaded",
);

pub const EDIT: Permission = Permission::new(
    "download.edit",
    "Change and read the files that buyers download, and their limits",
);

pub const RENEW: Permission = Permission::new(
    "download.renew",
    "Let buyers download the files of an order again",
);

/// A variant with this kind is not shipped. The buyer downloads its files.
pub const DOWNLOAD: DeliveryKind =
    DeliveryKind::new("download", "Files to download after payment", Shipped::No);

/// Only buyers who have started a download can read it, and staff with [`EDIT`].
pub const PRODUCT_FILE: FileKind = FileKind::new(
    "download.product_file",
    &EDIT,
    &[FileType::Any],
    LARGEST_FILE,
);

/// The kind in the change log for the files and limits of a variant. The ID is the one of the variant.
pub const VARIANT: &str = "download.variant";

/// The kind in the change log for a download. `started` is the only action, once for each download that counts.
pub const START: &str = "download.start";

/// The kind in the change log for an order whose limits begin again. The ID is the one of the order.
pub const RENEWAL: &str = "download.renewal";
