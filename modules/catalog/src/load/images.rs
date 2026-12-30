//! Images from web addresses. A load saves what it wants, and a job for each image fetches it and puts it
//! into the product.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx};
use ecomminux_kernel::file::Fetched;
use ecomminux_kernel::job::{Job, Work};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::image_store::{self as loaded, LoadedImage};
use crate::api::{EDIT, PRODUCT_IMAGE};
use crate::commands::{ImageChange, SetImages};
use crate::image::{Images, MOST_IMAGES, store as images};
use crate::product::{Found, State, key};
use crate::{language, store};

/// In bytes.
const LONGEST_ADDRESS: usize = 2000;

/// An image in a line of a file.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct LoadImage {
    /// Where it is on the web. The same address is never fetched again.
    pub address: String,
    /// What the image shows, in the main language. An empty text removes it.
    pub text: Option<String>,
    pub translations: Option<BTreeMap<String, Option<String>>>,
    /// Names of option values by the name of their option. Empty means all variants.
    pub linked_to: Option<BTreeMap<String, Vec<String>>>,
}

/// What a line says about an image, with IDs. Changes only what is given.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Wanted {
    text: Option<String>,
    translations: Option<BTreeMap<String, Option<String>>>,
    linked_to: Option<Vec<i64>>,
}

impl Wanted {
    fn change(&self, id: Option<i64>, file: Option<i64>) -> ImageChange {
        ImageChange {
            id,
            file,
            linked_to: self.linked_to.clone(),
            text: self.text.clone(),
            translations: self.translations.clone(),
        }
    }
}

/// Notes what is wrong with the addresses. The rest needs the saved product.
pub(crate) fn check(list: &[LoadImage], found: &mut Found) {
    if list.len() > MOST_IMAGES {
        found.add(
            "images",
            "too_many",
            "A product can have at most 100 images",
        );
        return;
    }
    let mut named = HashSet::new();
    for (place, image) in list.iter().enumerate() {
        let address = image.address.as_str();
        let field = format!("images[{place}].address");
        let is_web = ["http://", "https://"].iter().any(|start| {
            let begin = address.get(..start.len());
            begin.is_some_and(|begin| begin.eq_ignore_ascii_case(start))
        });
        let has_space = address.contains(|c: char| c.is_whitespace() || c.is_control());
        if !is_web || has_space || address.len() > LONGEST_ADDRESS {
            let message = "Enter an address that starts with http:// or https://, without spaces";
            found.add(field, "invalid", message);
        } else if !named.insert(address) {
            found.add(field, "repeated", "Name each address once");
        }
    }
}

/// Saves what the line wants, and adds jobs for what is missing. Tells whether something is different.
/// The product must be locked.
pub(crate) async fn save(
    tx: &mut Tx,
    source: &str,
    product: i64,
    list: &[LoadImage],
) -> Result<bool, CommandError> {
    language::store::keep(tx.db()).await?;
    let before = loaded::load(tx.db(), product, source).await?;
    let wanted = check_wanted(tx, product, list, &before).await?;
    let old: HashMap<_, _> = before
        .iter()
        .map(|image| (image.address.as_str(), image))
        .collect();
    let mut is_changed = false;
    for (place, (image, wanted)) in list.iter().zip(&wanted).enumerate() {
        let place = i32::try_from(place).ok();
        let old = old.get(image.address.as_str());
        if old.is_none_or(|old| old.place != place || old.wanted.0 != *wanted) {
            loaded::want(tx.db(), product, source, &image.address, place, wanted).await?;
            is_changed = true;
        }
    }
    let named: HashSet<_> = list.iter().map(|image| image.address.as_str()).collect();
    let is_gone =
        |image: &&LoadedImage| image.place.is_some() && !named.contains(image.address.as_str());
    let gone: Vec<_> = before
        .iter()
        .filter(is_gone)
        .map(|image| image.id)
        .collect();
    if !gone.is_empty() {
        loaded::no_longer_want(tx.db(), &gone).await?;
        is_changed = true;
    }
    for image in loaded::ask(tx.db(), product, source).await? {
        tx.add_job(&FetchImage { image }).await?;
    }
    Ok(arrange(tx, product, source, None).await? || is_changed)
}

/// Checks the texts and the option values, and finds the IDs of these.
async fn check_wanted(
    tx: &mut Tx,
    product: i64,
    list: &[LoadImage],
    loaded: &[LoadedImage],
) -> Result<Vec<Wanted>, CommandError> {
    let mut found = Found::default();
    let values = loaded::values_by_name(tx.db(), product).await?;
    let mut all = Vec::new();
    for (place, image) in list.iter().enumerate() {
        let mut ids = BTreeSet::new();
        for (option, names) in image.linked_to.iter().flatten() {
            for name in names {
                match values.get(&(key(option), key(name))) {
                    Some(id) => drop(ids.insert(*id)),
                    None => {
                        let field = format!("images[{place}].linked_to.{option}");
                        let message = format!("The product does not have the value {name}");
                        found.add(field, "unknown", &message);
                    }
                }
            }
        }
        all.push(Wanted {
            text: image.text.clone(),
            translations: image.translations.clone(),
            linked_to: image.linked_to.as_ref().map(|_| ids.into_iter().collect()),
        });
    }
    // As if all of them were new, to find mistakes now and not when the image is there.
    let changes = all.iter().zip(1_i64..);
    let changes: Vec<_> = changes
        .map(|(wanted, file)| wanted.change(None, Some(file)))
        .collect();
    let languages = language::store::all(tx.db()).await?;
    let ids = values.values().copied().collect();
    let images = images::load(tx.db(), product).await?;
    let nothing = Images {
        version: images.version,
        items: Vec::new(),
    };
    nothing.changed(&changes, &ids, &languages, &mut found);
    let from_here: HashSet<_> = loaded.iter().filter_map(|image| image.image_id).collect();
    let others = images
        .items
        .iter()
        .filter(|image| !from_here.contains(&image.id));
    if others.count() + list.len() > MOST_IMAGES {
        let message =
            "With those that are not from this source, the product has more than 100 images";
        found.add("images", "too_many", message);
    }
    found.into_problems().into_result()?;
    Ok(all)
}

/// A file that has just arrived for an image.
struct New {
    image: i64,
    file: i64,
}

/// Puts the images of this source into the order of the last load. Removes those that it no longer
/// wants, but only when all others are there, so that a product never waits without a photo.
async fn arrange(
    tx: &mut Tx,
    product: i64,
    source: &str,
    new: Option<New>,
) -> Result<bool, CommandError> {
    let loaded = loaded::load(tx.db(), product, source).await?;
    let is_new = |image: &LoadedImage| new.as_ref().is_some_and(|new| new.image == image.id);
    let mut named = HashSet::new();
    let mut in_order = Vec::new();
    let mut are_all_there = true;
    for image in loaded.iter().filter(|image| image.place.is_some()) {
        match (image.image_id, &new) {
            // Two addresses can have the same photo.
            (Some(id), _) if named.insert(id) => {
                in_order.push(image.wanted.change(Some(id), None));
            }
            (Some(_), _) => {}
            (None, Some(new)) if is_new(image) => {
                in_order.push(image.wanted.change(None, Some(new.file)));
            }
            (None, _) => are_all_there = false,
        }
    }
    let old = loaded.iter().filter(|image| image.place.is_none());
    let unwanted: HashSet<_> = old
        .filter_map(|image| image.image_id)
        .filter(|id| !named.contains(id) && are_all_there)
        .collect();
    let before = images::load(tx.db(), product).await?;
    let mut now: Vec<_> = before.items.iter().map(|image| image.id).collect();
    now.retain(|id| !unwanted.contains(id));
    let set = SetImages {
        id: product,
        version: before.version,
        images: fill(&now, &named, in_order),
    };
    let saved = tx.run(&set).await?;
    if let Some(new) = &new {
        let place = set
            .images
            .iter()
            .position(|image| image.file == Some(new.file));
        let id = place.and_then(|place| saved.images.get(place));
        let id = id.ok_or_else(|| CommandError::internal("a loaded image is gone"))?;
        loaded::arrived(tx.db(), new.image, *id).await?;
    }
    if are_all_there {
        loaded::forget(tx.db(), product, source).await?;
    }
    Ok(saved.version != before.version)
}

/// Every image that is not from the source keeps its place. The others fill the places between them, and
/// more of them come after the last one.
fn fill(now: &[i64], from_source: &HashSet<i64>, in_order: Vec<ImageChange>) -> Vec<ImageChange> {
    let last = now.iter().rposition(|id| from_source.contains(id));
    let mut in_order = in_order.into_iter();
    let mut all = Vec::new();
    for (place, id) in now.iter().enumerate() {
        if from_source.contains(id) {
            all.extend(in_order.next());
        } else {
            all.push(ImageChange {
                id: Some(*id),
                ..ImageChange::default()
            });
        }
        if last == Some(place) {
            all.extend(in_order.by_ref());
        }
    }
    all.extend(in_order);
    all
}

/// Fetches one image, and puts it into its product.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct FetchImage {
    /// In `loaded_image`.
    image: i64,
}

impl Job for FetchImage {
    const NAME: &'static str = "catalog.fetch_image";

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let image = self.image;
        let Some(address) = loaded::address(work.database().read(), image).await? else {
            return work.finish_with(&EndFetch::nothing(image)).await;
        };
        let file = match work.fetch_file(&PRODUCT_IMAGE, &address).await? {
            Fetched::File(file) => file,
            Fetched::Failed(failure) if failure.can_pass && !work.is_last_attempt() => {
                let text = format!("cannot fetch image {image}: {}", failure.message);
                return Err(CommandError::internal(text));
            }
            Fetched::Failed(failure) => {
                let failed = EndFetch::failed(image, failure.code, failure.message);
                return work.finish_with(&failed).await;
            }
        };
        match work.finish_with(&ConnectImage { image, file }).await {
            // Such as an option value that was removed meanwhile.
            Err(CommandError::Invalid(problems)) => {
                let failed = match problems.iter().next() {
                    Some(problem) => EndFetch::failed(image, problem.code, problem.message.clone()),
                    None => EndFetch::nothing(image),
                };
                work.finish_with(&failed).await
            }
            result => result,
        }
    }
}

/// Locks the product of an image, and gives the image if it is still wanted and not there.
async fn still_wanted(tx: &mut Tx, image: i64) -> Result<Option<LoadedImage>, CommandError> {
    let Some(product) = loaded::product_of(tx.db(), image).await? else {
        return Ok(None);
    };
    store::lock(tx.db(), product).await?;
    let loaded = loaded::one(tx.db(), image).await?;
    Ok(loaded.filter(|image| image.place.is_some() && image.image_id.is_none()))
}

/// Puts a fetched file into the product.
struct ConnectImage {
    image: i64,
    file: i64,
}

impl Command for ConnectImage {
    const NAME: &'static str = "catalog.connect_image";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let Some(image) = still_wanted(tx, self.image).await? else {
            // The clean-up removes the file.
            return Ok(());
        };
        let (state, _) = store::state_and_type(tx.db(), image.product_id).await?;
        if state == State::Archived.as_str() {
            let mut problems = Problems::default();
            problems.add("image", "archived", "The product is archived");
            return Err(CommandError::Invalid(problems));
        }
        let has = images::load(tx.db(), image.product_id).await?.items;
        let files: Vec<_> = has.iter().map(|image| image.file).collect();
        let mut new = Some(New {
            image: image.id,
            file: self.file,
        });
        if let Some(same) = tx.same_file(self.file, &files).await?
            && let Some(same) = has.iter().find(|image| image.file == same)
        {
            loaded::arrived(tx.db(), image.id, same.id).await?;
            new = None;
        }
        arrange(tx, image.product_id, &image.source, new).await?;
        Ok(())
    }
}

/// Saves that no image has arrived, and why.
struct EndFetch {
    image: i64,
    failure: Option<(&'static str, String)>,
}

impl EndFetch {
    fn nothing(image: i64) -> Self {
        let failure = None;
        Self { image, failure }
    }

    fn failed(image: i64, code: &'static str, message: String) -> Self {
        let failure = Some((code, message));
        Self { image, failure }
    }
}

impl Command for EndFetch {
    const NAME: &'static str = "catalog.end_fetch";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        if let Some((code, message)) = &self.failure
            && still_wanted(tx, self.image).await?.is_some()
        {
            loaded::failed(tx.db(), self.image, code, message).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_of_staff_keep_their_places() {
        let from_source = HashSet::from([1, 2, 3]);
        for (now, in_order, expected) in [
            (vec![], vec![1, 2], vec![1, 2]),
            (vec![9], vec![1, 2], vec![9, 1, 2]),
            (vec![9, 1, 8], vec![1, 2], vec![9, 1, 2, 8]),
            (vec![2, 9, 1], vec![1, 2], vec![1, 9, 2]),
            (
                vec![9, 3, 2, 8, 1],
                vec![1, 2, 3, 4],
                vec![9, 1, 2, 8, 3, 4],
            ),
            (vec![9, 1, 8], vec![], vec![9, 8]),
        ] {
            let change = |id: &i64| ImageChange {
                id: Some(*id),
                ..ImageChange::default()
            };
            let all = fill(&now, &from_source, in_order.iter().map(change).collect());
            let ids: Vec<_> = all.iter().filter_map(|image| image.id).collect();
            assert_eq!(ids, expected, "{now:?} {in_order:?}");
        }
    }
}
