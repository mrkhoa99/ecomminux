//! A shop with all modules.

use ecomminux_kernel::Registry;

/// All modules of the folder `modules`.
pub(crate) fn shop() -> Registry {
    let modules: Vec<Box<dyn ecomminux_kernel::Module>> = vec![
        Box::new(access::AccessControl),
        Box::new(audit::Audit),
        Box::new(cart::Carts),
        Box::new(catalog::Catalog),
        Box::new(checkout::Checkout),
        Box::new(customer::Customers),
        Box::new(download::Downloads),
        Box::new(email::Emails),
        Box::new(fulfilment::Fulfilment),
        Box::new(import::Imports),
        Box::new(inventory::Inventory),
        Box::new(invoicing::Invoicing),
        Box::new(payment::Payments),
        Box::new(pricing::Pricing),
        Box::new(promotion::Promotions),
        Box::new(sales::Sales),
        Box::new(schedule::Schedules),
        Box::new(search::Search),
        Box::new(second_step::SecondStep),
        Box::new(setting::Settings),
        Box::new(shipping::Shipping),
        Box::new(tax::Taxes),
    ];
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../modules");
    let folders = std::fs::read_dir(folder).unwrap();
    let folders = folders.filter(|entry| entry.as_ref().unwrap().path().is_dir());
    assert_eq!(
        folders.count(),
        modules.len(),
        "a module is not in this list"
    );
    Registry::new(modules).unwrap()
}
