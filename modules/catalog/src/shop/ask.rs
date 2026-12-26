//! What a list for shoppers must ask at every request, because a copy would be too late.

use std::collections::HashMap;

use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::file::FileCopy;
use serde::Serialize;
use sqlx::postgres::PgExecutor;

use crate::attribute::{AttributeKind, AttributeOwner};
use crate::image::store::{self, by_id};
use crate::language;
use crate::product::Found;

/// A channel that is open, in a market that is open, and the language of a reader there.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct OpenChannel {
    pub id: i64,
    /// The code of the language. `None` if the shop has no languages.
    pub language: Option<String>,
    /// `None` for the main one.
    translation: Option<i64>,
}

/// The answer for a closed channel is the same as for one that does not exist. Without a language, the
/// reader gets the main one.
pub async fn open_channel(
    db: &Database,
    id: i64,
    language: Option<&str>,
) -> Result<OpenChannel, CommandError> {
    let sql = "SELECT c.open AND m.open FROM catalog.channel c
               JOIN catalog.market m ON m.id = c.market_id WHERE c.id = $1";
    let is_open: Option<bool> = sqlx::query_scalar(sql)
        .bind(id)
        .fetch_optional(db.read())
        .await?;
    if is_open != Some(true) {
        return Err(CommandError::NotFound("channel"));
    }
    let languages = language::store::all(db.read()).await?;
    let mut found = Found::default();
    let other = languages.other_than_main(language, "language", &mut found);
    found.into_problems().into_result()?;
    Ok(OpenChannel {
        id,
        language: other.or(languages.main()).map(|own| own.code.clone()),
        translation: other.map(|own| own.id),
    })
}

/// An attribute that shoppers can see.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PublicAttribute {
    pub owner: AttributeOwner,
    pub kind: AttributeKind,
}

/// By their code. Those that are not public or are archived are left out.
pub async fn public_attributes(
    db: impl PgExecutor<'_>,
) -> Result<HashMap<String, PublicAttribute>, CommandError> {
    let sql = "SELECT code, json_build_array(owner, kind)::text FROM catalog.attribute
               WHERE public AND NOT archived";
    let rows: Vec<(String, String)> = sqlx::query_as(sql).fetch_all(db).await?;
    let attribute = |(code, json): (String, String)| {
        let (owner, kind) = serde_json::from_str(&json)
            .map_err(|_| CommandError::internal("cannot read an attribute"))?;
        Ok((code, PublicAttribute { owner, kind }))
    };
    rows.into_iter().map(attribute).collect()
}

/// How a list shows a product.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct MainImage {
    pub address: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
    /// From small to large. Empty until they are ready.
    pub copies: Vec<FileCopy>,
    /// `None` if nobody has described the image. Clients must not invent a text.
    pub text: Option<String>,
}

/// The main images by the ID of their product, with the text in the language of the reader, or otherwise
/// in the main one. Products without images are left out.
pub async fn main_images(
    db: &Database,
    products: &[i64],
    channel: &OpenChannel,
) -> Result<HashMap<i64, MainImage>, CommandError> {
    find_main_images(db, products, channel.translation).await
}

/// `language` is `None` for the main one.
pub(crate) async fn find_main_images(
    db: &Database,
    products: &[i64],
    language: Option<i64>,
) -> Result<HashMap<i64, MainImage>, CommandError> {
    if products.is_empty() {
        return Ok(HashMap::new());
    }
    let images = store::main_images(db.read(), products, language).await?;
    if images.is_empty() {
        return Ok(HashMap::new());
    }
    let ids: Vec<_> = images.iter().map(|image| image.file_id).collect();
    let files = by_id(db.files(&ids).await?);
    let main = images.into_iter().filter_map(|image| {
        // Products can share a file.
        let file = files.get(&image.file_id)?.clone();
        let shown = MainImage {
            address: file.address,
            width: file.width,
            height: file.height,
            copies: file.copies,
            text: image.text,
        };
        Some((image.product_id, shown))
    });
    Ok(main.collect())
}
