//! Products in a form that is fast to search and list. It gets everything from other modules, and keeps
//! nothing of its own.

mod count;
mod filter;
mod index;
mod list;
mod price;
mod product;
mod queries;
mod tags;
mod wanted;

use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::Endpoint;
use ecomminux_kernel::index::IndexKind;
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct Search;

const INDEX: Permission = Permission::new("search.index", "Write the product index");

impl Module for Search {
    fn name(&self) -> &'static str {
        "search"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["catalog", "pricing"]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[INDEX]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        vec![
            Endpoint::shared_list(
                "/products",
                "Finds products on sale by name, category, price, attributes and options",
                list::list_products,
            ),
            Endpoint::shared_read(
                "/filters",
                "Shows the filters that fit a list of products, and how many products each one leaves",
                count::filters_of_list,
            ),
            Endpoint::read(
                "/products/{id}",
                "Shows a product on sale with its variants, images and prices",
                Access::Public,
                product::open_product,
            ),
            Endpoint::read(
                "/products/{id}",
                "Shows how shoppers find a product: its names, attributes and prices in each channel and language",
                Access::Needs(&catalog::api::VIEW),
                queries::one_product,
            ),
        ]
    }
    fn indexes(&self) -> Vec<IndexKind> {
        vec![IndexKind::of::<index::Products>()]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
