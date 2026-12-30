//! What other modules can use.

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::file::{FileKind, FileType, MB};
use ecomminux_kernel::hook::CheckPlace;

pub use crate::attribute::{
    AttributeKind, AttributeOwner, AttributeValue, AttributeValues, Choice,
};
pub use crate::category::Position;
pub use crate::category::store::{categories_of_products, known_categories, known_products};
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
pub use crate::market::{
    ChannelCode, ChannelPlace, CurrencyChange, MarketInfo, is_country,
    store::{
        all_markets as markets, channel_codes, channel_places, channel_time_zones, market_time_zone,
    },
};
pub use crate::product::{OptionValue, Product, ProductOption, State, Variant};
pub use crate::shop::{
    FilterAttribute, Look, MainImage, OpenChannel, OpenMarket, PublicAttribute, ShopCategory,
    ShopChanges, ShopProduct, ShopVariant, filter_attributes, main_images, next_active_products,
    open_channel, open_market, open_market_by_id, option_names, public_attributes, shop_changes,
    shop_products,
};
pub use crate::special::SpecialValues;
pub use crate::variant::{
    VariantInfo, variants, variants_by_sku, variants_of_channel, variants_of_market,
    variants_of_product,
};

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

/// A module that saves amounts in the currency of a market must refuse here if it has one, with the code `in_use`. To save an amount, it
/// reads the currency with [`markets`] in the transaction of its command. Then no currency can change in between.
pub const BEFORE_CHANGE_CURRENCY: CheckPlace<CurrencyChange> = CheckPlace::new(
    "catalog.before_change_currency",
    "Before the currency of a market is changed",
);
