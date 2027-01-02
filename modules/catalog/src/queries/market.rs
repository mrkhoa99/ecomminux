use ecomminux_kernel::api::{Page, PageRequest, Read, TimeZone};
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::money::Currency;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::image::add_main_images;
use super::{ListedProduct, NoFilters, OneRecord, language_of_reader};
use crate::api::OfferSetting;
use crate::language;
use crate::market::{Channel, ChannelCode, Market, store};
use crate::shop::open_channel;

pub(crate) async fn list_markets(
    read: Read<NoFilters>,
    page: PageRequest,
) -> Result<Page<Market>, CommandError> {
    let list = store::markets(read.database.read(), page.after()?, page.one_more()).await?;
    Ok(Page::new(list, &page, |market| market.id))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ListChannels {
    /// The ID of a market. Only its channels.
    market: Option<i64>,
}

pub(crate) async fn list_channels(
    read: Read<ListChannels>,
    page: PageRequest,
) -> Result<Page<Channel>, CommandError> {
    let (after, limit) = (page.after()?, page.one_more());
    let list = store::channels(read.database.read(), read.input.market, after, limit).await?;
    Ok(Page::new(list, &page, |channel| channel.id))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneChannel {
    /// The code of a channel, such as `eu_web`.
    channel: ChannelCode,
}

/// What a storefront must know before it shows anything. It has nothing that is only for staff.
#[derive(Serialize, JsonSchema)]
pub(crate) struct ChannelForAll {
    code: ChannelCode,
    name: String,
    currency: Currency,
    languages: Vec<LanguageForAll>,
    /// For what belongs to no order yet, such as the opening hours.
    time_zone: TimeZone,
}

#[derive(Serialize, JsonSchema)]
struct LanguageForAll {
    code: String,
    main: bool,
}

pub(crate) async fn one_open_channel(
    read: Read<OneChannel>,
) -> Result<ChannelForAll, CommandError> {
    let db = &read.database;
    let open = open_channel(db, &read.input.channel, None).await?;
    let channel = store::channel(db.read(), &open.code).await?;
    let languages = language::store::all(db.read()).await?.0.into_iter();
    let languages = languages.map(|language| LanguageForAll {
        code: language.code,
        main: language.main,
    });
    Ok(ChannelForAll {
        code: open.code,
        name: channel.name,
        currency: open.currency,
        languages: languages.collect(),
        time_zone: open.time_zone,
    })
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ListChannelProducts {
    /// The code of a channel, such as `eu_web`.
    channel: ChannelCode,
    /// Without it, the main one.
    language: Option<String>,
}

/// The active products that a channel offers, also before it opens, so that staff can check them. The
/// names are those for this channel and the language.
pub(crate) async fn list_channel_products(
    read: Read<ListChannelProducts>,
    page: PageRequest,
) -> Result<Page<ListedProduct>, CommandError> {
    let input = read.input;
    let language = language_of_reader(&read.database, input.language.as_deref()).await?;
    let channel = store::channel(read.database.read(), &input.channel).await?;
    // The names are looked up only for this page. The order is the same as in
    // `special::ForReader::choose`.
    let mut products: Vec<ListedProduct> = sqlx::query_as(
        "SELECT page.id, coalesce((
             SELECT s.name FROM catalog.special_value s
             WHERE s.product_id = page.id AND s.name IS NOT NULL
                 AND (s.language_id IS NULL OR s.language_id = $4)
                 AND (s.channel_id = $3 OR s.market_id = page.market_id
                     OR (s.market_id IS NULL AND s.channel_id IS NULL))
             ORDER BY s.language_id IS NULL, s.channel_id IS NULL, s.market_id IS NULL LIMIT 1
         ), page.name) AS name, page.state, page.version
         FROM (
             SELECT p.id, p.name, p.state, p.version, c.market_id
             FROM catalog.channel c JOIN catalog.market m ON m.id = c.market_id
             JOIN catalog.product p ON p.state = 'active'
             LEFT JOIN catalog.channel_product cp ON cp.product_id = p.id AND cp.channel_id = c.id
             LEFT JOIN catalog.market_product mp ON mp.product_id = p.id AND mp.market_id = m.id
             WHERE c.id = $3 AND p.id > coalesce($1::bigint, 0)
                 AND coalesce(cp.offered, mp.offered, m.offers_all)
             ORDER BY p.id LIMIT $2
         ) AS page ORDER BY page.id",
    )
    .bind(page.after::<i64>()?)
    .bind(page.one_more())
    .bind(channel.id)
    .bind(language)
    .fetch_all(read.database.read())
    .await?;
    add_main_images(&read.database, &mut products, language).await?;
    Ok(Page::new(products, &page, |product| product.id))
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Offers {
    items: Vec<MarketOffer>,
}

#[derive(Serialize, JsonSchema)]
struct MarketOffer {
    market: i64,
    setting: OfferSetting,
    channels: Vec<ChannelOffer>,
}

#[derive(Serialize, JsonSchema)]
struct ChannelOffer {
    channel: ChannelCode,
    setting: OfferSetting,
    /// The result of all settings.
    offered: bool,
    /// The product is also active, and the channel and its market are open.
    for_sale: bool,
}

#[derive(sqlx::FromRow)]
struct OfferRow {
    market: Option<i64>,
    channel: Option<ChannelCode>,
    market_setting: Option<bool>,
    channel_setting: Option<bool>,
    offers_all: Option<bool>,
    is_open: Option<bool>,
}

/// Every market and channel, and whether they offer the product.
pub(crate) async fn offers_of_product(read: Read<OneRecord>) -> Result<Offers, CommandError> {
    // Without any market, there is still one row for the product.
    let rows: Vec<OfferRow> = sqlx::query_as(
        "SELECT m.id AS market, c.code AS channel, mp.offered AS market_setting,
             cp.offered AS channel_setting, m.offers_all,
             p.state = 'active' AND m.open AND c.open AS is_open
         FROM catalog.product p
         LEFT JOIN catalog.market m ON true
         LEFT JOIN catalog.channel c ON c.market_id = m.id
         LEFT JOIN catalog.market_product mp ON mp.product_id = p.id AND mp.market_id = m.id
         LEFT JOIN catalog.channel_product cp ON cp.product_id = p.id AND cp.channel_id = c.id
         WHERE p.id = $1 ORDER BY m.id, c.id",
    )
    .bind(read.input.id)
    .fetch_all(read.database.read())
    .await?;
    if rows.is_empty() {
        return Err(CommandError::NotFound("product"));
    }
    let mut items: Vec<MarketOffer> = Vec::new();
    for row in rows {
        let Some(market) = row.market else { continue };
        if items.last().is_none_or(|last| last.market != market) {
            items.push(MarketOffer {
                market,
                setting: OfferSetting::of(row.market_setting),
                channels: Vec::new(),
            });
        }
        if let (Some(channel), Some(last)) = (row.channel, items.last_mut()) {
            let settings = row.channel_setting.or(row.market_setting);
            let offered = settings.or(row.offers_all).unwrap_or(false);
            last.channels.push(ChannelOffer {
                channel,
                setting: OfferSetting::of(row.channel_setting),
                offered,
                for_sale: offered && row.is_open == Some(true),
            });
        }
    }
    Ok(Offers { items })
}
