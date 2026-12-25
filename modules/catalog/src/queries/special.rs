use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::{CommandError, Version};
use serde::{Deserialize, Serialize};

use super::NoFilters;
use crate::attribute::{self, AttributeKind, AttributeValues};
use crate::language::{self, Language};
use crate::market::store as markets;
use crate::product::Found;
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

#[derive(Deserialize)]
pub(crate) struct ReadValues {
    id: i64,
    /// Without it, only values that count everywhere are used.
    channel: Option<i64>,
    /// Without it, the main one.
    language: Option<String>,
}

/// What a reader gets, and where each value comes from.
pub(crate) async fn values_of_product(
    read: Read<ReadValues>,
) -> Result<ValuesForReader, CommandError> {
    let (input, db) = (read.input, read.database);
    let languages = language::store::all(db.read()).await?;
    let mut found = Found::default();
    let code = input.language.as_deref();
    let language = languages.other_than_main(code, "language", &mut found);
    if let Some(channel) = input.channel {
        match markets::channel(db.read(), channel).await {
            Err(CommandError::NotFound(_)) => {
                found.add("channel", "unknown", "This does not exist");
            }
            channel => drop(channel?),
        }
    }
    found.into_problems().into_result()?;
    let language = language.map(|language| language.id);
    let values = store::for_reader(db.read(), input.id, input.channel, language).await?;
    let mut texts = Vec::new();
    // Without languages, it does not matter which attributes are texts.
    if languages.main().is_some() {
        texts = attribute::store::codes_of_kind(db.read(), AttributeKind::Text).await?;
    }
    let main = languages.main().map(|language| language.code.as_str());
    let is_text = |code: &str| texts.iter().any(|text| text == code);
    Ok(values.choose(input.id, main, is_text))
}

#[derive(Deserialize)]
pub(crate) struct ListSpecialValues {
    id: i64,
    market: Option<i64>,
    channel: Option<i64>,
    language: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct ListedSpecialValues {
    #[serde(skip)]
    id: i64,
    market: Option<i64>,
    channel: Option<i64>,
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
    found.into_problems().into_result()?;
    let filter = Filter {
        market: input.market,
        channel: input.channel,
        language: code.map(|_| language.map(|language| language.id)),
    };
    let (after, limit) = (page.after()?, page.one_more());
    let list = store::list(db.read(), input.id, &filter, after, limit).await?;
    if list.is_empty() {
        crate::store::state_and_type(db.read(), input.id).await?;
    }
    let main = languages.main().map(|language| &language.code);
    let shown = |Saved {
                     id,
                     version,
                     values,
                 }: Saved| ListedSpecialValues {
        id,
        market: values.market,
        channel: values.channel,
        language: values.language.or_else(|| main.cloned()),
        version,
        name: values.name,
        description: values.description,
        attributes: values.attributes,
    };
    let list = list.into_iter().map(shown).collect();
    Ok(Page::new(list, &page, |values| values.id))
}
