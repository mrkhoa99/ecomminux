use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Endpoint, Method};

use crate::api::{
    AddAttribute, AddCategory, AddChannel, AddLanguage, AddMarket, AddProductType, CreateProduct,
    DeleteCategory, EditAttribute, EditCategory, EditChannel, EditLanguage, EditMarket,
    EditProduct, EditProductType, LoadProduct, MoveCategory, PlaceProducts, RemoveLanguage,
    SetImages, SetOffers, SetProductState, SetSpecialValues, TranslateAttribute, TranslateCategory,
    TranslateWords, VIEW,
};
use crate::queries::{
    categories_of_product, category_tree, images_of_product, list_attributes,
    list_category_products, list_channel_products, list_channels, list_delivery_kinds,
    list_languages, list_markets, list_missing_images, list_product_types, list_products,
    list_special_values, list_untranslated_labels, list_words, offers_of_product, one_attribute,
    one_category, one_open_channel, one_product, one_product_type, one_word,
    translations_of_attribute, translations_of_category, values_of_product,
};

pub(crate) fn all() -> Vec<Endpoint> {
    let view = Access::Needs(&VIEW);
    vec![
        Endpoint::command::<CreateProduct>(
            Method::Post,
            "/products",
            "Adds a product with its variants, as a draft",
        ),
        Endpoint::command::<EditProduct>(
            Method::Patch,
            "/products/{id}",
            "Changes the details of a product",
        ),
        Endpoint::command::<SetProductState>(
            Method::Put,
            "/products/{id}/state",
            "Puts a product on sale, makes it a draft again, or archives it",
        ),
        Endpoint::read(
            "/products/{id}",
            "Shows a product with its variants, options and attributes, also a draft",
            view,
            one_product,
        ),
        Endpoint::list(
            "/products",
            "Finds products by name, SKU, state or type, also those that shoppers cannot see",
            view,
            list_products,
        ),
        Endpoint::file::<LoadProduct>(
            Method::Post,
            "/sources/{source}/products",
            "Adds or changes many products from a file of another program",
        ),
        Endpoint::list(
            "/sources/{source}/missing-images",
            "Lists the images that could not be loaded from another program",
            view,
            list_missing_images,
        ),
        Endpoint::command::<SetImages>(
            Method::Put,
            "/products/{id}/images",
            "Replaces the images of a product",
        ),
        Endpoint::read(
            "/products/{id}/images",
            "Shows the images of a product",
            view,
            images_of_product,
        ),
        Endpoint::read(
            "/products/{id}/categories",
            "Shows the categories of a product",
            view,
            categories_of_product,
        ),
        Endpoint::command::<AddCategory>(
            Method::Post,
            "/categories",
            "Adds a category, which is hidden at first",
        ),
        Endpoint::command::<EditCategory>(
            Method::Patch,
            "/categories/{id}",
            "Changes the details of a category",
        ),
        Endpoint::command::<MoveCategory>(
            Method::Put,
            "/categories/{id}/place",
            "Moves a category with everything inside it",
        ),
        Endpoint::command::<DeleteCategory>(
            Method::Delete,
            "/categories/{id}",
            "Deletes a category that has no others inside it, and keeps its products",
        ),
        Endpoint::command::<PlaceProducts>(
            Method::Patch,
            "/categories/{id}/products",
            "Adds products to a category, moves them inside it, or removes them",
        ),
        Endpoint::read(
            "/categories",
            "Shows the tree of all categories",
            view,
            category_tree,
        ),
        Endpoint::read("/categories/{id}", "Shows one category", view, one_category),
        Endpoint::list(
            "/categories/{id}/products",
            "Lists the products of a category, in the order that staff chose",
            view,
            list_category_products,
        ),
        Endpoint::read(
            "/products/{id}/offers",
            "Shows which markets and channels offer a product",
            view,
            offers_of_product,
        ),
        Endpoint::command::<SetOffers>(
            Method::Put,
            "/offers",
            "Offers products in a market or channel, or stops offering them",
        ),
        Endpoint::command::<AddMarket>(
            Method::Post,
            "/markets",
            "Adds a market with its currency and countries, which is closed at first",
        ),
        Endpoint::command::<EditMarket>(
            Method::Patch,
            "/markets/{id}",
            "Changes the details of a market, or opens and closes it",
        ),
        Endpoint::list(
            "/markets",
            "Lists the markets with their currency, countries and time zone",
            view,
            list_markets,
        ),
        Endpoint::command::<AddChannel>(
            Method::Post,
            "/channels",
            "Adds a channel, such as a website, to a market",
        ),
        Endpoint::command::<EditChannel>(
            Method::Patch,
            "/channels/{channel}",
            "Changes the details of a channel, or opens and closes it",
        ),
        Endpoint::list(
            "/channels",
            "Lists the channels, such as websites, and their markets",
            view,
            list_channels,
        ),
        Endpoint::list(
            "/channels/{channel}/products",
            "Lists the products on sale that a channel offers, also before it opens",
            view,
            list_channel_products,
        ),
        Endpoint::read(
            "/open-channels/{channel}",
            "Shows an open channel with its name, currency and time zone",
            Access::Public,
            one_open_channel,
        ),
        Endpoint::command::<AddLanguage>(
            Method::Post,
            "/languages",
            "Adds a language, and the first one is the main language",
        ),
        Endpoint::command::<EditLanguage>(
            Method::Patch,
            "/languages/{id}",
            "Changes the details of a language",
        ),
        Endpoint::command::<RemoveLanguage>(
            Method::Delete,
            "/languages/{id}",
            "Removes a language in which nothing is written",
        ),
        Endpoint::list(
            "/languages",
            "Lists the languages of the shop",
            view,
            list_languages,
        ),
        Endpoint::command::<SetSpecialValues>(
            Method::Patch,
            "/products/{id}/special-values",
            "Sets what is different for a product in one market, channel or language",
        ),
        Endpoint::list(
            "/products/{id}/special-values",
            "Lists everything that is different for a product in some market, channel or language",
            view,
            list_special_values,
        ),
        Endpoint::read(
            "/products/{id}/values",
            "Shows the values of a product as a shopper of a channel gets them, and where each one comes from",
            view,
            values_of_product,
        ),
        Endpoint::command::<AddAttribute>(
            Method::Post,
            "/attributes",
            "Adds an attribute, such as material, to products or variants",
        ),
        Endpoint::command::<EditAttribute>(
            Method::Patch,
            "/attributes/{id}",
            "Changes the details of an attribute",
        ),
        Endpoint::read(
            "/attributes/{id}",
            "Shows one attribute with its choices",
            view,
            one_attribute,
        ),
        Endpoint::list(
            "/attributes",
            "Lists the attributes that products and variants can have",
            view,
            list_attributes,
        ),
        Endpoint::command::<TranslateCategory>(
            Method::Patch,
            "/categories/{id}/translations",
            "Translates the name and description of a category",
        ),
        Endpoint::list(
            "/categories/{id}/translations",
            "Lists the translations of a category",
            view,
            translations_of_category,
        ),
        Endpoint::command::<TranslateAttribute>(
            Method::Patch,
            "/attributes/{id}/translations",
            "Translates the name and the choices of an attribute",
        ),
        Endpoint::list(
            "/attributes/{id}/translations",
            "Lists the translations of an attribute",
            view,
            translations_of_attribute,
        ),
        Endpoint::command::<TranslateWords>(
            Method::Patch,
            "/words",
            "Translates names and values of options, such as colours, for all products at once",
        ),
        Endpoint::list(
            "/words",
            "Lists the translations of names and values of options",
            view,
            list_words,
        ),
        Endpoint::read(
            "/words/{id}",
            "Shows one translation of a name or value of an option",
            view,
            one_word,
        ),
        Endpoint::list(
            "/untranslated-labels",
            "Lists the names around the products that have no translation in a language",
            view,
            list_untranslated_labels,
        ),
        Endpoint::command::<AddProductType>(
            Method::Post,
            "/product-types",
            "Adds a product type, such as shoes, with its attributes and options",
        ),
        Endpoint::command::<EditProductType>(
            Method::Patch,
            "/product-types/{id}",
            "Changes the details of a product type",
        ),
        Endpoint::read(
            "/product-types/{id}",
            "Shows one product type with its attributes and options",
            view,
            one_product_type,
        ),
        Endpoint::list(
            "/product-types",
            "Lists the product types",
            view,
            list_product_types,
        ),
        Endpoint::list(
            "/delivery-kinds",
            "Lists the ways in which a product can reach the buyer, such as a parcel or a download",
            view,
            list_delivery_kinds,
        ),
    ]
}
