//! What other modules can use.

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::file::{FileKind, FileType, MB};
use ecomminux_kernel::hook::CheckPlace;
use sqlx::postgres::PgExecutor;

pub use crate::attribute::{
    AttributeKind, AttributeOwner, AttributeValue, AttributeValues, Choice,
};
pub use crate::category::Position;
pub use crate::commands::{
    AddAttribute, AddCategory, AddChannel, AddLanguage, AddMarket, AddProductType, ChangedCategory,
    ChangedOffers, CreateProduct, DeleteCategory, EditAttribute, EditCategory, EditChannel,
    EditLanguage, EditMarket, EditOption, EditProduct, EditProductType, EditValue, EditVariant,
    ImageChange, LoadProduct, MoveCategory, NewOption, NewVariant, NewWord, OfferSetting,
    PlaceProducts, RemoveLanguage, RemovedLanguage, SavedAttribute, SavedCategory, SavedImages,
    SavedLanguage, SavedPlace, SavedProduct, SavedProductType, SavedSpecialValues,
    SavedTranslation, SavedWord, SavedWords, SetImages, SetOffers, SetProductState,
    SetSpecialValues, TranslateAttribute, TranslateCategory, TranslateWords,
};
pub use crate::delivery::{
    DeliveryKind, DeliveryKinds, Shipped, add_delivery_kind, delivery_kinds,
};
pub use crate::load::images::LoadImage;
pub use crate::load::places::LoadSpecial;
pub use crate::load::{LoadState, LoadVariant};
pub use crate::product::{OptionValue, Product, ProductOption, State, Variant};
pub use crate::shop::{
    FilterAttribute, Look, MainImage, OpenChannel, PublicAttribute, ShopCategory, ShopChanges,
    ShopProduct, ShopVariant, filter_attributes, main_images, next_active_products, open_channel,
    option_names, public_attributes, shop_changes, shop_products,
};
pub use crate::special::SpecialValues;

/// What kept answers with data of the catalog depend on.
pub mod tags {
    pub use crate::tags::{ATTRIBUTES, LANGUAGES, WORDS, channel, images};
}

pub const VIEW: Permission = Permission::new("catalog.view", "See products, also drafts");
pub const EDIT: Permission = Permission::new(
    "catalog.edit",
    "Create, edit and archive products, and put them on sale",
);

/// Is separate from [`EDIT`], so that an agent that fills in values cannot change the fields.
pub const MANAGE_ATTRIBUTES: Permission = Permission::new(
    "catalog.manage_attributes",
    "Add, change and archive attributes and product types",
);

/// Is separate from [`EDIT`], so that an agent that sorts products cannot move or delete categories.
pub const MANAGE_CATEGORIES: Permission = Permission::new(
    "catalog.manage_categories",
    "Add, change, move and delete categories",
);

pub const MANAGE_MARKETS: Permission = Permission::new(
    "catalog.manage_markets",
    "Add, change, open and close markets and channels, and manage languages",
);

/// An image of a product. Everybody can see it. The largest photos of cameras fit too.
pub const PRODUCT_IMAGE: FileKind = FileKind::new(
    "catalog.product_image",
    &EDIT,
    &[
        FileType::Jpeg,
        FileType::Png,
        FileType::WebP,
        FileType::Avif,
        FileType::Gif,
    ],
    20 * MB,
);

/// Other modules can refuse a product here. They get the product as it would be after the change.
///
/// It runs when a product is created, edited or made active, but not when it is archived or restored.
/// Otherwise, a new rule would make it impossible to archive old products.
pub const BEFORE_SAVE_PRODUCT: CheckPlace<Product> = CheckPlace::new(
    "catalog.before_save_product",
    "Before a product is created, edited or made active",
);

/// Other modules can refuse special values here: those for one market, channel or language. They get
/// all of them for this place and language, as they would be after the change.
///
/// [`BEFORE_SAVE_PRODUCT`] does not see them, so a module that checks names needs both.
pub const BEFORE_SAVE_SPECIAL_VALUES: CheckPlace<SpecialValues> = CheckPlace::new(
    "catalog.before_save_special_values",
    "Before the values of a product for a market, channel or language are changed",
);

/// What another module needs to know about a variant.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct VariantInfo {
    pub id: i64,
    pub product_id: i64,
    pub sku: String,
    /// The product is active, the variant is not archived, and its delivery kind is known.
    pub for_sale: bool,
    /// `None` if no module in the project offers its delivery kind.
    pub delivery: Option<DeliveryKind>,
}

/// The variants with these IDs, in the order of the IDs. One that does not exist is left out.
///
/// The answer is true at this moment. It does not stop staff from archiving a product afterwards.
pub async fn variants(
    db: impl PgExecutor<'_>,
    kinds: &DeliveryKinds,
    ids: &[i64],
) -> Result<Vec<VariantInfo>, CommandError> {
    let rows: Vec<(i64, i64, String, String, bool)> = sqlx::query_as(
        "SELECT v.id, v.product_id, v.sku, v.delivery, p.state = 'active' AND NOT v.archived
         FROM catalog.variant v JOIN catalog.product p ON p.id = v.product_id
         WHERE v.id = ANY($1) ORDER BY v.id",
    )
    .bind(ids)
    .fetch_all(db)
    .await?;
    let info = |(id, product_id, sku, delivery, on_sale): (_, _, _, String, bool)| {
        let delivery = kinds.find(&delivery).copied();
        VariantInfo {
            id,
            product_id,
            sku,
            for_sale: on_sale && delivery.is_some(),
            delivery,
        }
    };
    Ok(rows.into_iter().map(info).collect())
}
