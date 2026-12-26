//! What answers with data of the catalog depend on, see
//! [`SharedRead::depends_on`](ecomminux_kernel::api::SharedRead::depends_on). The commands of the catalog clear these
//! tags. For the products themselves, an answer depends on the index that it reads.

/// The languages of the shop, and which one is the main one.
pub const LANGUAGES: &str = "catalog.languages";

/// The names, choices and visibility of all attributes, in all languages.
pub const ATTRIBUTES: &str = "catalog.attributes";

/// The translations of options and their values.
pub const WORDS: &str = "catalog.words";

/// Is this channel open?
pub fn channel(id: i64) -> String {
    format!("catalog.channel:{id}")
}

/// The images of this product.
pub fn images(product: i64) -> String {
    format!("catalog.images:{product}")
}
