//! How products look to shoppers, in all channels and languages at once. For copies that are fast to
//! read. The database is only in `store` and `changes`.

mod ask;
mod changes;
mod store;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::attribute::AttributeValues;
use crate::category::Tree;
use crate::delivery::DeliveryKinds;
use crate::language::Languages;
use crate::product::{Product, ProductOption, Variant};
use crate::special::{ForReader, SpecialValues};

pub(crate) use ask::find_main_images;
pub use ask::{
    FilterAttribute, MainImage, OpenChannel, OpenMarket, PublicAttribute, filter_attributes,
    main_images, open_channel, open_market, open_market_by_id, option_names, public_attributes,
};
pub use changes::{ShopChanges, shop_changes};
pub use store::{next_active_products, shop_products};

/// A product that shoppers can find in at least one channel, open or not.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct ShopProduct {
    pub id: i64,
    /// One for each channel that offers it, and each language.
    pub looks: Vec<Look>,
    /// Those for sale.
    pub variants: Vec<ShopVariant>,
    /// Those that shoppers can see, also the ones above.
    pub categories: Vec<ShopCategory>,
}

/// What a product has in one channel and language.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Look {
    pub channel: i64,
    /// That of the channel.
    pub market: i64,
    /// `None` if the shop has no languages.
    pub language: Option<String>,
    pub name: String,
    /// Only public ones.
    pub attributes: AttributeValues,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct ShopVariant {
    pub id: i64,
    pub sku: String,
    /// The value for each option, in the main language, such as `Size` and `M`.
    pub options: BTreeMap<String, String>,
    /// Only public ones.
    pub attributes: AttributeValues,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct ShopCategory {
    pub id: i64,
    /// Staff have put the product here, in this order. `None` if it is only in a category inside.
    pub place: Option<i64>,
}

/// A product with everything of its own, as it comes from the database.
#[derive(Deserialize)]
struct Found {
    id: i64,
    name: String,
    attributes: AttributeValues,
    special: Vec<SpecialValues>,
    options: Vec<ProductOption>,
    /// Without archived ones.
    variants: Vec<Variant>,
    /// With the place of the product.
    categories: Vec<(i64, i64)>,
    /// That offer it, with their market.
    channels: Vec<(i64, i64)>,
}

/// What all products share.
struct Shared<'a> {
    kinds: &'a DeliveryKinds,
    languages: Languages,
    tree: Tree,
    /// The categories that shoppers can see.
    shown: HashSet<i64>,
    /// The codes of the public attributes.
    public: HashSet<String>,
}

impl Shared<'_> {
    fn only_public(&self, mut values: AttributeValues) -> AttributeValues {
        values.retain(|code, _| self.public.contains(code));
        values
    }

    /// `None` if no shopper can find it.
    fn product(&self, mut found: Found) -> Option<ShopProduct> {
        for special in &mut found.special {
            special.attributes = self.only_public(std::mem::take(&mut special.attributes));
        }
        found.attributes = self.only_public(found.attributes);
        let looks = self.looks(&found);
        let categories = self.categories(&found.categories);
        let mut product = Product::empty();
        product.options = found.options;
        product.variants = found.variants;
        product.name_values();
        let for_sale = product.variants.into_iter();
        let for_sale = for_sale.filter(|variant| self.kinds.find(&variant.delivery).is_some());
        let variants: Vec<_> = for_sale
            .map(|variant| ShopVariant {
                id: variant.id,
                sku: variant.sku,
                options: variant.values,
                attributes: self.only_public(variant.attributes),
            })
            .collect();
        let is_there = !looks.is_empty() && !variants.is_empty();
        is_there.then_some(ShopProduct {
            id: found.id,
            looks,
            variants,
            categories,
        })
    }

    fn looks(&self, found: &Found) -> Vec<Look> {
        let codes: Vec<_> = if self.languages.0.is_empty() {
            vec![None]
        } else {
            let all = self.languages.0.iter();
            all.map(|language| Some(language.code.as_str())).collect()
        };
        let mut looks = Vec::with_capacity(found.channels.len() * codes.len());
        for (channel, market) in &found.channels {
            for code in &codes {
                let counts = |special: &&SpecialValues| {
                    let language = special.language.as_deref();
                    (language.is_none() || language == *code)
                        && match (special.channel, special.market) {
                            (Some(own), _) => own == *channel,
                            (None, own) => own.is_none_or(|own| own == *market),
                        }
                };
                let values = ForReader {
                    name: found.name.clone(),
                    description: String::new(),
                    attributes: found.attributes.clone(),
                    special: found.special.iter().filter(counts).cloned().collect(),
                    options: Vec::new(),
                    variants: Vec::new(),
                };
                let (name, attributes) =
                    values.choose(found.id, None, None, |_| false).into_values();
                looks.push(Look {
                    channel: *channel,
                    market: *market,
                    language: code.map(str::to_owned),
                    name,
                    attributes,
                });
            }
        }
        looks
    }

    /// Nobody can get into a category through a hidden one, so that one does not lead up.
    fn categories(&self, own: &[(i64, i64)]) -> Vec<ShopCategory> {
        let own: HashMap<_, _> = own.iter().copied().collect();
        let mut all = BTreeSet::new();
        for id in own.keys().filter(|id| self.shown.contains(id)) {
            let mut next = Some(*id);
            // A category that is there already has brought those above it.
            while let Some(id) = next.filter(|id| all.insert(*id)) {
                next = self.tree.get(id).and_then(|node| node.parent);
            }
        }
        let category = |id| ShopCategory {
            id,
            place: own.get(&id).copied(),
        };
        all.into_iter().map(category).collect()
    }
}
