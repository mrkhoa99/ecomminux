//! The default project, with all core modules. Your own project has a list like this one.

use access::AccessControl;
use audit::Audit;
use cart::Carts;
use catalog::Catalog;
use checkout::Checkout;
use customer::Customers;
use download::Downloads;
use ecomminux_kernel::Module;
use email::Emails;
use fulfilment::Fulfilment;
use import::Imports;
use inventory::Inventory;
use invoicing::Invoicing;
use payment::Payments;
use pricing::Pricing;
use promotion::Promotions;
use sales::Sales;
use schedule::Schedules;
use search::Search;
use second_step::SecondStep;
use setting::Settings;
use shipping::Shipping;
use tax::Taxes;

/// Every module of the shop. `ecomminux new-module` adds a new one at the end.
#[must_use]
pub fn modules() -> Vec<Box<dyn Module>> {
    vec![
        Box::new(AccessControl),
        Box::new(Audit),
        Box::new(Schedules),
        Box::new(Imports),
        Box::new(Settings),
        Box::new(SecondStep),
        Box::new(Catalog),
        Box::new(Inventory),
        Box::new(Pricing),
        Box::new(Promotions),
        Box::new(Search),
        Box::new(Carts),
        Box::new(Shipping),
        Box::new(Taxes),
        Box::new(Checkout),
        Box::new(Payments),
        Box::new(Sales),
        Box::new(Fulfilment),
        Box::new(Invoicing),
        Box::new(Downloads),
        Box::new(Customers),
        Box::new(Emails),
    ]
}
