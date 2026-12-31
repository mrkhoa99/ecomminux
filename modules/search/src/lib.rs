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
            Endpoint::shared_list("/products", list::list_products),
            Endpoint::shared_read("/filters", count::filters_of_list),
            Endpoint::read("/products/{id}", Access::Public, product::open_product),
            Endpoint::read(
                "/products/{id}",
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
