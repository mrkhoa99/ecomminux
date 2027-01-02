use std::collections::BTreeMap;

use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::{CommandError, Database, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::NoFilters;
use super::image::{ShownImages, Texts, images_of};
use crate::attribute::{self, AttributeKind, AttributeValues};
use crate::label::{self, ShownLabel};
use crate::language::{self, Language};
use crate::market::{ChannelCode, store as markets};
use crate::product::{Found, ProductOption};
use crate::special::store::{self, Filter};
use crate::special::{Saved, ValuesForReader};

pub(crate) async fn list_languages(
    read: Read<NoFilters>,
    page: PageRequest,
) -> Result<Page<Language>, CommandError> {
    let after = page.after::<i64>()?.unwrap_or(0);
    let mut list = language::store::all(read.database.read()).await?.0;
    list.retain(|language| language.id > after);
    list.truncate(page.limit() as usize + 1);
    Ok(Page::new(list, &page, |language| language.id))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ReadValues {
    id: i64,
    /// Without it, only values that count everywhere are used.
    channel: Option<ChannelCode>,
    /// Without it, the main one.
    language: Option<String>,
}

/// Everything that a page of a product shows in one language.
#[derive(Serialize, JsonSchema)]
pub(crate) struct ProductForReader {
    #[serde(flatten)]
    values: ValuesForReader,
    options: Vec<ProductOption>,
    /// The names of the attributes that have a value.
    labels: BTreeMap<String, ShownLabel>,
    images: ShownImages,
}

/// The ID of a channel, also of a closed one.
async fn known_channel(
    db: &Database,
    code: Option<&ChannelCode>,
    found: &mut Found,
) -> Result<Option<i64>, CommandError> {
    let Some(code) = code else { return Ok(None) };
    match markets::channel(db.read(), code).await {
        Err(CommandError::NotFound(_)) => {
            found.add("channel", "unknown", "This does not exist");
            Ok(None)
        }
        channel => channel.map(|channel| Some(channel.id)),
    }
}

/// What a reader gets, and where each value comes from.
pub(crate) async fn values_of_product(
    read: Read<ReadValues>,
) -> Result<ProductForReader, CommandError> {
    let (input, db) = (read.input, read.database);
    let languages = language::store::all(db.read()).await?;
    let mut found = Found::default();
    let code = input.language.as_deref();
    let language = languages.other_than_main(code, "language", &mut found);
    let channel = known_channel(&db, input.channel.as_ref(), &mut found).await?;
    found.into_problems().into_result()?;
    let texts = Texts::For(language.map(|language| language.code.as_str()));
    let images = images_of(&db, input.id, texts).await?;
    let language = language.map(|language| language.id);
    let mut values = store::for_reader(db.read(), input.id, channel, language).await?;
    let special = values.special.iter().map(|special| &special.attributes);
    let all = special.chain(&values.variants).chain([&values.attributes]);
    let codes = label::codes(all);
    let mut attributes = attribute::store::named(db.read(), &codes).await?;
    label::store::translate(db.read(), attributes.values_mut(), language).await?;

    let main = languages.main().map(|language| language.code.as_str());
    let is_text = |code: &str| {
        let attribute = attributes.get(code);
        attribute.is_some_and(|attribute| attribute.kind == AttributeKind::Text)
    };
    let options = std::mem::take(&mut values.options);
    let variants = std::mem::take(&mut values.variants);
    // Values of other channels do not count, so this is the only one that can be in the answer.
    let values = values.choose(input.id, input.channel.as_ref(), main, is_text);
    let shown = values.attributes().chain(variants.iter().flatten());
    let labels = label::of_values(shown, &attributes);
    Ok(ProductForReader {
        values,
        options,
        labels,
        images,
    })
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ListSpecialValues {
    id: i64,
    /// The ID of a market. Only what is different there.
    market: Option<i64>,
    /// The code of a channel. Only what is different there.
    channel: Option<ChannelCode>,
    /// The code of a language. Only what is different in it.
    language: Option<String>,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedSpecialValues {
    #[serde(skip)]
    id: i64,
    market: Option<i64>,
    channel: Option<ChannelCode>,
    /// `None` only if the shop has no languages.
    language: Option<String>,
    version: Version,
    name: Option<String>,
    description: Option<String>,
    attributes: AttributeValues,
}

/// Everything that is special about a product.
pub(crate) async fn list_special_values(
    read: Read<ListSpecialValues>,
    page: PageRequest,
) -> Result<Page<ListedSpecialValues>, CommandError> {
    let (input, db) = (read.input, read.database);
    let languages = language::store::all(db.read()).await?;
    let mut found = Found::default();
    let code = input.language.as_deref();
    let language = languages.other_than_main(code, "language", &mut found);
    let channel = known_channel(&db, input.channel.as_ref(), &mut found).await?;
    found.into_problems().into_result()?;
    let filter = Filter {
        market: input.market,
        channel,
        language: code.map(|_| language.map(|language| language.id)),
    };
    let (after, limit) = (page.after()?, page.one_more());
    let list = store::list(db.read(), input.id, &filter, after, limit).await?;
    if list.is_empty() {
        crate::store::state_and_type(db.read(), input.id).await?;
    }
    let channels: Vec<_> = list
        .iter()
        .filter_map(|saved| saved.values.channel)
        .collect();
    let channels = markets::channel_codes(db.read(), &channels).await?;
    let main = languages.main().map(|language| &language.code);
    let shown = |Saved {
                     id,
                     version,
                     values,
                 }: Saved| ListedSpecialValues {
        id,
        market: values.market,
        channel: values.channel.and_then(|id| channels.get(&id).cloned()),
        language: values.language.or_else(|| main.cloned()),
        version,
        name: values.name,
        description: values.description,
        attributes: values.attributes,
    };
    let list = list.into_iter().map(shown).collect();
    Ok(Page::new(list, &page, |values| values.id))
}
