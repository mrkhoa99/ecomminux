use std::collections::BTreeMap;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::PRODUCT;
use crate::api::{EDIT, PRODUCT_IMAGE};
use crate::image::store as images;
use crate::image::{Image, Images};
use crate::product::{Found, State};
use crate::{language, store, tags};

/// Saves all images of a product. The product itself does not change, so staff can edit it at the same
/// time.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetImages {
    /// The product.
    pub id: i64,
    /// The version of the images that the caller read, not of the product.
    pub version: Version,
    /// The complete new list, in the new order. What is left out is removed.
    pub images: Vec<ImageChange>,
}

/// An image that the product has, or a new one. Changes only what is given.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct ImageChange {
    /// An image that the product has.
    pub id: Option<i64>,
    /// A new image: a file that the caller has sent.
    pub file: Option<i64>,
    /// The IDs of option values. An empty list means all variants.
    pub linked_to: Option<Vec<i64>>,
    /// What the image shows, in the main language. An empty text removes it.
    pub text: Option<String>,
    /// The same in other languages, by their code. An empty text or `None` removes one.
    pub translations: Option<BTreeMap<String, Option<String>>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedImages {
    /// The product.
    pub id: i64,
    /// Send it with the next change of the images.
    pub version: Version,
    /// The IDs of all images, in their order.
    pub images: Vec<i64>,
}

impl SavedImages {
    fn of(product: i64, images: &Images) -> Self {
        Self {
            id: product,
            version: images.version,
            images: images.items.iter().map(|image| image.id).collect(),
        }
    }
}

impl SetImages {
    /// Uses the files of new images, and releases those of removed ones.
    async fn change_files(
        &self,
        tx: &mut Tx,
        before: &Images,
        after: &[Image],
        found: &mut Found,
    ) -> Result<(), CommandError> {
        let mut new = BTreeMap::new();
        for image in after.iter().filter(|image| image.id == 0) {
            let same = |change: &ImageChange| change.file == Some(image.file);
            new.insert(image.file, self.images.iter().position(same));
        }
        let is_kept = |id: i64| after.iter().any(|image| image.id == id);
        let removed = before.items.iter().filter(|image| !is_kept(image.id));
        let removed: Vec<_> = removed.map(|image| image.file).collect();
        // All in one order, so that two callers with the same files cannot wait in a circle.
        let mut files: Vec<_> = new.keys().chain(&removed).copied().collect();
        files.sort_unstable();
        files.dedup();
        for file in files {
            if let Some(place) = new.get(&file) {
                let field = format!("images[{}].file", place.unwrap_or_default());
                match tx.use_file(&PRODUCT_IMAGE, &field, file).await {
                    Ok(file) if file.width.is_none() => {
                        let message = "The size of this image cannot be read. Save it again with another program";
                        found.add(field, "unreadable", message);
                    }
                    Err(CommandError::Invalid(problems)) => {
                        for problem in problems.iter() {
                            found.add(problem.field.clone(), problem.code, &problem.message);
                        }
                    }
                    file => drop(file?),
                }
            }
            if removed.contains(&file) {
                tx.release_file(&PRODUCT_IMAGE, file).await?;
            }
        }
        Ok(())
    }
}

impl Command for SetImages {
    const NAME: &'static str = "catalog.set_images";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedImages;

    async fn run(&self, tx: &mut Tx) -> Result<SavedImages, CommandError> {
        // The same order as in other changes of a product, so that callers cannot wait in a circle.
        // The lock also keeps the option values.
        store::lock(tx.db(), self.id).await?;
        language::store::keep(tx.db()).await?;
        let (state, _) = store::state_and_type(tx.db(), self.id).await?;
        if state == State::Archived.as_str() {
            let message = "an archived product cannot be edited, so restore it first";
            return Err(CommandError::Conflict(message));
        }
        let before = images::load(tx.db(), self.id).await?;
        let next = self.version.check(before.version)?;
        let values = images::option_values(tx.db(), self.id).await?;
        let languages = language::store::all(tx.db()).await?;
        let mut found = Found::default();
        let items = before.changed(&self.images, &values, &languages, &mut found);
        self.change_files(tx, &before, &items, &mut found).await?;
        found.into_problems().into_result()?;
        if items == before.items {
            tx.nothing_to_record();
            return Ok(SavedImages::of(self.id, &before));
        }
        let mut after = Images {
            version: next,
            items,
        };
        images::save(tx.db(), self.id, &before, &mut after, &languages).await?;
        tx.record(PRODUCT, self.id, "images_changed");
        tx.clear(tags::images(self.id));
        Ok(SavedImages::of(self.id, &after))
    }
}
