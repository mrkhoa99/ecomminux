//! A shop with all modules.

use ecomminux_kernel::Registry;

/// All modules of the folder `modules`.
pub(crate) fn shop() -> Registry {
    let modules = shop::modules();
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../modules");
    let folders = std::fs::read_dir(folder).unwrap();
    let folders = folders.filter(|entry| entry.as_ref().unwrap().path().is_dir());
    assert_eq!(
        folders.count(),
        modules.len(),
        "a module is missing in shop/src/lib.rs"
    );
    Registry::new(modules).unwrap()
}
