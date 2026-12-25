use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Endpoint, Method};

use crate::api::{
    AddAttribute, AddCategory, CreateProduct, DeleteCategory, EditAttribute, EditCategory,
    EditProduct, MoveCategory, PlaceProducts, SetProductState, VIEW,
};
use crate::queries::{
    categories_of_product, category_tree, list_attributes, list_category_products,
    list_delivery_kinds, list_products, one_attribute, one_category, one_product,
};

pub(crate) fn all() -> Vec<Endpoint> {
    let view = Access::Needs(&VIEW);
    vec![
        Endpoint::command::<CreateProduct>(Method::Post, "/products"),
        Endpoint::command::<EditProduct>(Method::Patch, "/products/{id}"),
        Endpoint::command::<SetProductState>(Method::Put, "/products/{id}/state"),
        Endpoint::read("/products/{id}", view, one_product),
        Endpoint::list("/products", view, list_products),
        Endpoint::read("/products/{id}/categories", view, categories_of_product),
        Endpoint::command::<AddCategory>(Method::Post, "/categories"),
        Endpoint::command::<EditCategory>(Method::Patch, "/categories/{id}"),
        Endpoint::command::<MoveCategory>(Method::Put, "/categories/{id}/place"),
        Endpoint::command::<DeleteCategory>(Method::Delete, "/categories/{id}"),
        Endpoint::command::<PlaceProducts>(Method::Patch, "/categories/{id}/products"),
        Endpoint::read("/categories", view, category_tree),
        Endpoint::read("/categories/{id}", view, one_category),
        Endpoint::list("/categories/{id}/products", view, list_category_products),
        Endpoint::command::<AddAttribute>(Method::Post, "/attributes"),
        Endpoint::command::<EditAttribute>(Method::Patch, "/attributes/{id}"),
        Endpoint::read("/attributes/{id}", view, one_attribute),
        Endpoint::list("/attributes", view, list_attributes),
        Endpoint::list("/delivery-kinds", view, list_delivery_kinds),
    ]
}
