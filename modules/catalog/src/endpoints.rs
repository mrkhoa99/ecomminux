use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Endpoint, Method};

use crate::api::{AddAttribute, CreateProduct, EditAttribute, EditProduct, SetProductState, VIEW};
use crate::queries::{
    list_attributes, list_delivery_kinds, list_products, one_attribute, one_product,
};

pub(crate) fn all() -> Vec<Endpoint> {
    let view = Access::Needs(&VIEW);
    vec![
        Endpoint::command::<CreateProduct>(Method::Post, "/products"),
        Endpoint::command::<EditProduct>(Method::Patch, "/products/{id}"),
        Endpoint::command::<SetProductState>(Method::Put, "/products/{id}/state"),
        Endpoint::read("/products/{id}", view, one_product),
        Endpoint::list("/products", view, list_products),
        Endpoint::command::<AddAttribute>(Method::Post, "/attributes"),
        Endpoint::command::<EditAttribute>(Method::Patch, "/attributes/{id}"),
        Endpoint::read("/attributes/{id}", view, one_attribute),
        Endpoint::list("/attributes", view, list_attributes),
        Endpoint::list("/delivery-kinds", view, list_delivery_kinds),
    ]
}
