//! Which requests of a shop with all modules need no permission.

use std::collections::BTreeSet;

use ecomminux_http::Api;
use ecomminux_kernel::Registry;
use ecomminux_kernel::access::Access;

/// All modules of the folder `modules`.
fn shop() -> Registry {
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

/// If this fails, look twice: a request in the file is open to everybody on the internet.
#[test]
fn the_public_requests_are_known() {
    let api = Api::new(&shop()).unwrap();
    let mut public = BTreeSet::new();
    for (method, address, access) in api.requests() {
        let method = format!("{method:?}").to_uppercase();
        let is_admin = address.starts_with("/v1/admin/");
        // A public one below it, such as the sign-in of staff, is in the file too.
        assert!(is_admin || access == Access::Public, "{method} {address}");
        if access == Access::Public {
            public.insert(format!("{method} {address}"));
        }
    }
    let known = include_str!("../public_requests.txt");
    let known: BTreeSet<_> = known.lines().map(str::to_owned).collect();
    let new: Vec<_> = public.difference(&known).collect();
    let gone: Vec<_> = known.difference(&public).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "public, but not in tests/start/public_requests.txt: {new:#?}\nin the file, but not public: {gone:#?}"
    );
}
