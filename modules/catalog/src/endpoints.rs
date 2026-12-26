use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Endpoint, Method};

use crate::api::{
    AddAttribute, AddCategory, AddChannel, AddLanguage, AddMarket, AddProductType, CreateProduct,
    DeleteCategory, EditAttribute, EditCategory, EditChannel, EditLanguage, EditMarket,
    EditProduct, EditProductType, MoveCategory, PlaceProducts, RemoveLanguage, SetOffers,
    SetProductState, SetSpecialValues, TranslateAttribute, TranslateCategory, TranslateWords, VIEW,
};
use crate::queries::{
    categories_of_product, category_tree, list_attributes, list_category_products,
    list_channel_products, list_channels, list_delivery_kinds, list_languages, list_markets,
    list_product_types, list_products, list_special_values, list_untranslated_labels, list_words,
    offers_of_product, one_attribute, one_category, one_product, one_product_type, one_word,
    translations_of_attribute, translations_of_category, values_of_product,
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
        Endpoint::read("/products/{id}/offers", view, offers_of_product),
        Endpoint::command::<SetOffers>(Method::Put, "/offers"),
        Endpoint::command::<AddMarket>(Method::Post, "/markets"),
        Endpoint::command::<EditMarket>(Method::Patch, "/markets/{id}"),
        Endpoint::list("/markets", view, list_markets),
        Endpoint::command::<AddChannel>(Method::Post, "/channels"),
        Endpoint::command::<EditChannel>(Method::Patch, "/channels/{id}"),
        Endpoint::list("/channels", view, list_channels),
        Endpoint::list("/channels/{id}/products", view, list_channel_products),
        Endpoint::command::<AddLanguage>(Method::Post, "/languages"),
        Endpoint::command::<EditLanguage>(Method::Patch, "/languages/{id}"),
        Endpoint::command::<RemoveLanguage>(Method::Delete, "/languages/{id}"),
        Endpoint::list("/languages", view, list_languages),
        Endpoint::command::<SetSpecialValues>(Method::Patch, "/products/{id}/special-values"),
        Endpoint::list("/products/{id}/special-values", view, list_special_values),
        Endpoint::read("/products/{id}/values", view, values_of_product),
        Endpoint::command::<AddAttribute>(Method::Post, "/attributes"),
        Endpoint::command::<EditAttribute>(Method::Patch, "/attributes/{id}"),
        Endpoint::read("/attributes/{id}", view, one_attribute),
        Endpoint::list("/attributes", view, list_attributes),
        Endpoint::command::<TranslateCategory>(Method::Patch, "/categories/{id}/translations"),
        Endpoint::list(
            "/categories/{id}/translations",
            view,
            translations_of_category,
        ),
        Endpoint::command::<TranslateAttribute>(Method::Patch, "/attributes/{id}/translations"),
        Endpoint::list(
            "/attributes/{id}/translations",
            view,
            translations_of_attribute,
        ),
        Endpoint::command::<TranslateWords>(Method::Patch, "/words"),
        Endpoint::list("/words", view, list_words),
        Endpoint::read("/words/{id}", view, one_word),
        Endpoint::list("/untranslated-labels", view, list_untranslated_labels),
        Endpoint::command::<AddProductType>(Method::Post, "/product-types"),
        Endpoint::command::<EditProductType>(Method::Patch, "/product-types/{id}"),
        Endpoint::read("/product-types/{id}", view, one_product_type),
        Endpoint::list("/product-types", view, list_product_types),
        Endpoint::list("/delivery-kinds", view, list_delivery_kinds),
    ]
}
