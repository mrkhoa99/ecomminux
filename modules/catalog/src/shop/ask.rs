//! What a list for shoppers must ask whenever it is made, because the copy in an index would be too late.

use std::collections::HashMap;

use ecomminux_kernel::api::TimeZone;
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::file::FileCopy;
use ecomminux_kernel::money::Currency;
use schemars::JsonSchema;
use serde::Serialize;
use sqlx::postgres::PgExecutor;

use crate::attribute::{self, Attribute, AttributeKind, AttributeOwner, Choice};
use crate::image::store::{self, by_id};
use crate::label::{self, word};
use crate::language;
use crate::market::ChannelCode;
use crate::product::Found;

/// A channel that is open, in a market that is open, and the language of a reader there.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct OpenChannel {
    pub id: i64,
    pub code: ChannelCode,
    pub market: i64,
    /// That of the market.
    pub currency: Currency,
    /// Its own, or that of the market.
    pub time_zone: TimeZone,
    /// The code of the language. `None` if the shop has no languages.
    pub language: Option<String>,
    /// `None` for the main one.
    translation: Option<i64>,
}

/// An open channel and its market, for a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::FromRow)]
#[non_exhaustive]
pub struct OpenMarket {
    pub id: i64,
    pub channel: i64,
}

const NOT_FOUND: CommandError = CommandError::NotFound("channel");

/// The answer for a closed channel is the same as for one that does not exist.
pub async fn open_market(
    db: impl PgExecutor<'_>,
    channel: &ChannelCode,
) -> Result<OpenMarket, CommandError> {
    let sql = "SELECT m.id, c.id AS channel FROM catalog.channel c
               JOIN catalog.market m ON m.id = c.market_id WHERE c.code = $1 AND c.open AND m.open";
    let found = sqlx::query_as(sql).bind(channel).fetch_optional(db).await?;
    found.ok_or(NOT_FOUND)
}

/// The same for a module that has saved the ID of a channel, for example for a job.
pub async fn open_market_by_id(
    db: impl PgExecutor<'_>,
    channel: i64,
) -> Result<OpenMarket, CommandError> {
    let sql = "SELECT m.id, c.id AS channel FROM catalog.channel c
               JOIN catalog.market m ON m.id = c.market_id WHERE c.id = $1 AND c.open AND m.open";
    let found = sqlx::query_as(sql).bind(channel).fetch_optional(db).await?;
    found.ok_or(NOT_FOUND)
}

/// The answer for a closed channel is the same as for one that does not exist. Without a language, the
/// reader gets the main one.
pub async fn open_channel(
    db: &Database,
    channel: &ChannelCode,
    language: Option<&str>,
) -> Result<OpenChannel, CommandError> {
    let sql =
        "SELECT c.id, m.id, m.currency, coalesce(c.time_zone, m.time_zone) FROM catalog.channel c
               JOIN catalog.market m ON m.id = c.market_id WHERE c.code = $1 AND c.open AND m.open";
    let found = sqlx::query_as(sql).bind(channel);
    let found = found.fetch_optional(db.read()).await?;
    let (id, market, currency, time_zone) = found.ok_or(NOT_FOUND)?;
    let languages = language::store::all(db.read()).await?;
    let mut found = Found::default();
    let other = languages.other_than_main(language, "language", &mut found);
    found.into_problems().into_result()?;
    Ok(OpenChannel {
        id,
        code: channel.clone(),
        market,
        currency,
        time_zone,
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

/// What a shopper sees of an attribute that can be a filter.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FilterAttribute {
    pub code: String,
    pub name: String,
    pub kind: AttributeKind,
    pub unit: Option<String>,
    /// In the order of staff. Empty for the other kinds.
    pub choices: Vec<Choice>,
}

/// Those of the attributes that shoppers can see, in the order in which staff added them, with the names
/// in the language of the reader.
pub async fn filter_attributes(
    db: &Database,
    codes: &[&str],
    channel: &OpenChannel,
) -> Result<Vec<FilterAttribute>, CommandError> {
    let mut found = attribute::store::named(db.read(), codes).await?;
    found.retain(|_, attribute| attribute.public && !attribute.archived);
    label::store::translate(db.read(), found.values_mut(), channel.translation).await?;
    let mut found: Vec<_> = found.into_values().collect();
    found.sort_by_key(|attribute| attribute.id);
    let shown = |own: Attribute| FilterAttribute {
        code: own.code,
        name: own.name,
        kind: own.kind,
        unit: own.unit,
        choices: own.choices,
    };
    Ok(found.into_iter().map(shown).collect())
}

/// The names of options, or of their values, in the language of the reader and in the same order. Those
/// without a translation stay as they are.
pub async fn option_names(
    db: &Database,
    words: &[(&str, Option<&str>)],
    channel: &OpenChannel,
) -> Result<Vec<String>, CommandError> {
    let (options, values): (Vec<_>, Vec<_>) = words.iter().copied().unzip();
    let mut names: Vec<_> = words
        .iter()
        .map(|(name, value)| value.unwrap_or(name).to_owned())
        .collect();
    if channel.translation.is_none() {
        return Ok(names);
    }
    let mut db = db.read().acquire().await?;
    let found = word::find(&mut db, channel.translation, &options, &values).await?;
    for (name, word) in names.iter_mut().zip(found) {
        if let Some(text) = word.text {
            *name = text;
        }
    }
    Ok(names)
}

/// How a list shows a product.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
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
