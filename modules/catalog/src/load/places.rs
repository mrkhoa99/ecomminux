//! Where a loaded product belongs: categories, markets and channels, and its values there. It finds them
//! by their names and codes, and runs the commands that staff use.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use ecomminux_kernel::command::{CommandError, Problems, Temporary, Tx};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::store;
use crate::category::store as categories;
use crate::commands::{LoadProduct, OfferSetting, PlaceProducts, SetOffers, SetSpecialValues};
use crate::market::ChannelCode;
use crate::product::Found;
use crate::special::store as special;

const MOST: usize = 100;

/// Values that count only in a place or language.
#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
pub struct LoadSpecial {
    /// The code of a market. At most one of this and `channel`.
    pub market: Option<String>,
    pub channel: Option<String>,
    pub language: Option<String>,
    /// An empty text takes it back, as for the description.
    pub name: Option<String>,
    pub description: Option<String>,
    /// Values by the code of their attribute. `None` takes one back.
    pub attributes: Option<BTreeMap<String, Option<Value>>>,
}

/// The places of a line, with IDs.
#[derive(Default)]
pub(crate) struct Places {
    put: BTreeSet<i64>,
    remove: BTreeSet<i64>,
    /// Where the offer is another one than in the line.
    offers: Vec<SetOffers>,
    /// Still without the product and the version.
    special: Vec<SetSpecialValues>,
}

impl Places {
    /// Finds everything that the line names, and notes what does not exist. `product` is `None` for a new
    /// one. What is already right is left out.
    pub(crate) async fn find(
        tx: &mut Tx,
        line: &LoadProduct,
        product: Option<i64>,
        found: &mut Found,
    ) -> Result<Self, CommandError> {
        let mut places = Self::default();
        if !line.has_places() {
            return Ok(places);
        }
        places.find_categories(tx, line, product, found).await?;

        let special = line.special.as_deref().unwrap_or_default();
        let names = |of_line: &Option<BTreeMap<String, OfferSetting>>, own: Own| {
            let codes = of_line.iter().flat_map(|all| all.keys().cloned());
            codes.chain(special.iter().filter_map(own)).collect()
        };
        let markets: Vec<String> = names(&line.markets, |one| one.market.clone());
        let channels: Vec<String> = names(&line.channels, |one| one.channel.clone());
        let known = store::places(tx.db(), product, &markets, &channels).await?;
        places.find_offers(line, &known, found);
        places.find_special(special, &known, found);
        Ok(places)
    }

    async fn find_categories(
        &mut self,
        tx: &mut Tx,
        line: &LoadProduct,
        product: Option<i64>,
        found: &mut Found,
    ) -> Result<(), CommandError> {
        let mut named = HashSet::new();
        let lists = [
            ("categories", &line.categories, true),
            ("not_in_categories", &line.not_in_categories, false),
        ];
        for (field, paths, is_put) in lists {
            let paths = paths.as_deref().unwrap_or_default();
            if paths.len() > MOST {
                found.add(field, "too_many", "Send at most 100 categories");
                continue;
            }
            if paths.is_empty() {
                continue;
            }
            // Each path with its category, and whether the product is in it.
            let known = store::categories(tx.db(), paths, product).await?;
            for (place, path) in paths.iter().enumerate() {
                let field = format!("{field}[{place}]");
                let Some((id, is_inside)) = known.get(&place) else {
                    match path.is_empty() {
                        true => found.add(field, "invalid", "Name the category"),
                        false => found.add(field, "unknown", "The shop has no such category"),
                    }
                    continue;
                };
                if !named.insert(*id) {
                    found.add(field, "repeated", "Name each category once");
                } else if is_put && !is_inside {
                    self.put.insert(*id);
                } else if !is_put && *is_inside {
                    self.remove.insert(*id);
                }
            }
        }
        Ok(())
    }

    fn find_offers(&mut self, line: &LoadProduct, known: &Known, found: &mut Found) {
        for (field, settings, known, is_market) in [
            ("markets", &line.markets, &known.markets, true),
            ("channels", &line.channels, &known.channels, false),
        ] {
            for (code, setting) in settings.iter().flatten() {
                let Some((id, offered)) = known.get(code) else {
                    found.add(format!("{field}.{code}"), "unknown", "This does not exist");
                    continue;
                };
                if OfferSetting::of(*offered) != *setting {
                    self.offers.push(SetOffers {
                        market: is_market.then_some(*id),
                        channel: (!is_market).then(|| ChannelCode::new(code.as_str())),
                        products: Vec::new(),
                        offered: *setting,
                    });
                }
            }
        }
    }

    fn find_special(&mut self, special: &[LoadSpecial], known: &Known, found: &mut Found) {
        if special.len() > MOST {
            found.add("special", "too_many", "Send at most 100 places");
            return;
        }
        let mut named = HashSet::new();
        for (place, one) in special.iter().enumerate() {
            let field = format!("special[{place}]");
            // Without a language, it is the main one.
            let language = one.language.as_ref().or(known.main_language.as_ref());
            if !named.insert((&one.market, &one.channel, language)) {
                found.add(field, "repeated", "Name each place once");
                continue;
            }
            let mut id = |code: &Option<String>, name: &str, known: &HashMap<_, (i64, _)>| {
                let id = known.get(code.as_ref()?).map(|(id, _)| *id);
                if id.is_none() {
                    let field = format!("{field}.{name}");
                    found.add(field, "unknown", "This does not exist");
                }
                id
            };
            self.special.push(SetSpecialValues {
                id: 0,
                market: id(&one.market, "market", &known.markets),
                channel: id(&one.channel, "channel", &known.channels)
                    .and(one.channel.as_ref())
                    .map(ChannelCode::new),
                language: one.language.clone(),
                version: None,
                name: one.name.clone(),
                description: one.description.clone(),
                attributes: one.attributes.clone(),
            });
        }
    }

    /// Waits until nobody else changes these categories. It must come before the lock of the product,
    /// because whoever places products locks the category first too.
    pub(crate) async fn lock_categories(&self, tx: &mut Tx) -> Result<(), CommandError> {
        for id in self.put.union(&self.remove) {
            match categories::lock_products(tx.db(), *id).await {
                // Somebody has just deleted it. The next try names the path.
                Err(CommandError::NotFound(_)) => {
                    return Err(CommandError::Temporary(Temporary::Busy));
                }
                locked => locked?,
            }
        }
        Ok(())
    }

    /// Somebody may have changed a place after `find`, where nothing was to do and nothing was locked.
    /// Must run after the stamp is saved: a change before it is found here, and a later one makes the
    /// stamp another one, so that the next load finds it.
    pub(crate) async fn check_saved(
        tx: &mut Tx,
        line: &LoadProduct,
        product: i64,
    ) -> Result<(), CommandError> {
        let mut found = Found::default();
        let left = Self::find(tx, line, Some(product), &mut found).await?;
        let is_done = left.put.is_empty() && left.remove.is_empty() && left.offers.is_empty();
        if is_done && !found.has_problems() {
            return Ok(());
        }
        Err(CommandError::Temporary(Temporary::Busy))
    }

    /// Saves everything for this product, and tells whether something has changed.
    pub(crate) async fn save(self, tx: &mut Tx, product: i64) -> Result<bool, CommandError> {
        let mut is_changed = false;
        for id in self.put.union(&self.remove) {
            let products = |all: &BTreeSet<i64>| all.contains(id).then(|| vec![product]);
            let place = PlaceProducts {
                id: *id,
                put: products(&self.put),
                remove: products(&self.remove),
                position: None,
                after: None,
            };
            tx.run(&place).await?;
            is_changed = true;
        }
        for mut offer in self.offers {
            offer.products = vec![product];
            is_changed |= tx.run(&offer).await?.changed > 0;
        }
        let mut problems = Problems::default();
        for (place, mut values) in self.special.into_iter().enumerate() {
            let language = values.language.as_deref();
            values.id = product;
            values.version = special::version(
                tx.db(),
                product,
                values.market,
                values.channel.as_ref(),
                language,
            )
            .await?;
            match tx.run(&values).await {
                Ok(saved) => is_changed |= saved.version != values.version,
                // The other places may have mistakes too.
                Err(CommandError::Invalid(own)) => {
                    for problem in own.iter() {
                        let field = format!("special[{place}].{}", problem.field);
                        problems.add(field, problem.code, problem.message.clone());
                    }
                }
                Err(error) => return Err(error),
            }
        }
        problems.into_result()?;
        Ok(is_changed)
    }
}

type Own = fn(&LoadSpecial) -> Option<String>;

/// Markets and channels by their code: the ID, and whether they have a setting for the product.
pub(crate) struct Known {
    pub(crate) markets: HashMap<String, (i64, Option<bool>)>,
    pub(crate) channels: HashMap<String, (i64, Option<bool>)>,
    pub(crate) main_language: Option<String>,
}
