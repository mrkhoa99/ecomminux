//! What other modules can use. A module whose loads can be imported needs nothing from here: each
//! [`Endpoint::file`](ecomminux_kernel::api::Endpoint::file) is found by itself.

use std::time::Duration;

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::file::{FileKind, FileType, LARGEST_FILE};

pub use crate::saved::{AddSaved, EditSaved, RemoveSaved, RunSaved, SavedVersion};
pub use crate::start::{CancelImport, StartImport, StartedImport};

pub const VIEW: Permission = Permission::new(
    "import.view",
    "See the imports, how far they are, and the lines that were refused",
);

pub const EDIT: Permission = Permission::new(
    "import.edit",
    "Import files, cancel an import, and save addresses that are imported every night. What is loaded needs its own \
     permission too",
);

/// A file with one JSON object on each line.
pub const FILE: FileKind = FileKind::new("import.file", &EDIT, &[FileType::Any], LARGEST_FILE);

/// The kind in the change log for an import. The actions are `started`, `cancelled`, `done` and `failed`.
pub const IMPORT: &str = "import.import";

/// The kind in the change log for a saved import. The actions are `added`, `edited` and `removed`.
pub const SAVED: &str = "import.saved";

/// How long an import and its refused lines stay after its end.
pub const KEEP_IMPORTS: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// After so many refused lines, the file is probably wrong as a whole, and the import stops.
pub const MOST_REFUSED: i32 = 10_000;
