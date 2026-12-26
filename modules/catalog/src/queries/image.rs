use std::collections::{BTreeMap, HashMap};

use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::{CommandError, Database, Version};
use ecomminux_kernel::file::{File, FileCopy};
use serde::{Deserialize, Serialize};

use super::{ListedProduct, OneRecord};
use crate::image::store::{self, by_id};
use crate::image::{Image, Images};
use crate::load::image_store::{self as loaded, MissingImage};

#[derive(Serialize)]
pub(crate) struct ShownImages {
    /// Of the images, and not of the product.
    version: Version,
    pub(super) items: Vec<ShownImage>,
}

#[derive(Serialize)]
pub(crate) struct ShownImage {
    pub(super) id: i64,
    address: String,
    #[serde(rename = "type")]
    media_type: String,
    width: Option<i32>,
    height: Option<i32>,
    /// From small to large. Empty until they are ready.
    copies: Vec<FileCopy>,
    pub(super) linked_to: Vec<i64>,
    /// `None` if nobody has described the image. Clients must not invent a text.
    text: Option<String>,
    /// Only to edit them.
    #[serde(skip_serializing_if = "Option::is_none")]
    translations: Option<BTreeMap<String, String>>,
}

/// Which texts of an image are shown.
#[derive(Clone, Copy)]
pub(super) enum Texts<'a> {
    /// The one in this language, and otherwise in the main one. `None` is the main language.
    For(Option<&'a str>),
    All,
}

impl ShownImage {
    fn of(image: Image, file: File, texts: Texts<'_>) -> Self {
        let mut translations = image.translations;
        let (text, translations) = match texts {
            Texts::For(None) => (image.text, None),
            Texts::For(Some(code)) => (translations.remove(code).or(image.text), None),
            Texts::All => (image.text, Some(translations)),
        };
        Self {
            id: image.id,
            address: file.address,
            media_type: file.media_type,
            width: file.width,
            height: file.height,
            copies: file.copies,
            linked_to: image.linked_to.into_iter().collect(),
            text,
            translations,
        }
    }
}

pub(super) async fn images_of(
    db: &Database,
    product: i64,
    texts: Texts<'_>,
) -> Result<ShownImages, CommandError> {
    let Images { version, items } = store::load(db.read(), product).await?;
    let ids: Vec<_> = items.iter().map(|image| image.file).collect();
    let mut files = match ids.is_empty() {
        true => HashMap::new(),
        false => by_id(db.files(&ids).await?),
    };
    let items = items.into_iter().filter_map(|image| {
        let file = files.remove(&image.file)?;
        Some(ShownImage::of(image, file, texts))
    });
    let items = items.collect();
    Ok(ShownImages { version, items })
}

pub(crate) async fn images_of_product(read: Read<OneRecord>) -> Result<ShownImages, CommandError> {
    images_of(&read.database, read.input.id, Texts::All).await
}

#[derive(Deserialize)]
pub(crate) struct ListMissing {
    source: String,
    state: Option<MissingState>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MissingState {
    Waiting,
    Failed,
    Removed,
}

/// The images that a source wants for its products, but that are not there.
pub(crate) async fn list_missing_images(
    read: Read<ListMissing>,
    page: PageRequest,
) -> Result<Page<MissingImage>, CommandError> {
    let ListMissing { source, state } = read.input;
    let state = state.map(|state| match state {
        MissingState::Waiting => "waiting",
        MissingState::Failed => "failed",
        MissingState::Removed => "removed",
    });
    let (after, limit) = (page.after()?, page.one_more());
    let list = loaded::missing(read.database.read(), &source, state, after, limit).await?;
    Ok(Page::new(list, &page, |image| image.id))
}

/// How a list shows a product.
#[derive(Serialize)]
pub(crate) struct MainImage {
    address: String,
    width: Option<i32>,
    height: Option<i32>,
    /// From small to large. Empty until they are ready.
    copies: Vec<FileCopy>,
    text: Option<String>,
}

/// Gives each product its main image, with the text in this language or otherwise in the main one.
pub(super) async fn add_main_images(
    db: &Database,
    products: &mut [ListedProduct],
    language: Option<i64>,
) -> Result<(), CommandError> {
    let ids: Vec<_> = products.iter().map(|product| product.id).collect();
    if ids.is_empty() {
        return Ok(());
    }
    let images = store::main_images(db.read(), &ids, language).await?;
    if images.is_empty() {
        return Ok(());
    }
    let ids: Vec<_> = images.iter().map(|image| image.file_id).collect();
    let mut files = by_id(db.files(&ids).await?);
    let main = images.into_iter().filter_map(|image| {
        let file = files.remove(&image.file_id)?;
        let shown = MainImage {
            address: file.address,
            width: file.width,
            height: file.height,
            copies: file.copies,
            text: image.text,
        };
        Some((image.product_id, shown))
    });
    let mut main: HashMap<_, _> = main.collect();
    for product in products {
        product.image = main.remove(&product.id);
    }
    Ok(())
}
