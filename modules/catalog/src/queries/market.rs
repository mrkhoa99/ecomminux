use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::CommandError;
use serde::{Deserialize, Serialize};

use super::{ListedProduct, NoFilters, OneRecord};
use crate::api::OfferSetting;
use crate::market::{Channel, Market, store};

pub(crate) async fn list_markets(
    read: Read<NoFilters>,
    page: PageRequest,
) -> Result<Page<Market>, CommandError> {
    let list = store::markets(read.database.read(), page.after()?, page.one_more()).await?;
    Ok(Page::new(list, &page, |market| market.id))
}

#[derive(Deserialize)]
pub(crate) struct ListChannels {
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

/// The active products that a channel offers, also before it opens, so that staff can check them.
pub(crate) async fn list_channel_products(
    read: Read<OneRecord>,
    page: PageRequest,
) -> Result<Page<ListedProduct>, CommandError> {
    let products: Vec<ListedProduct> = sqlx::query_as(
        "SELECT p.id, p.name, p.state, p.version
         FROM catalog.channel c JOIN catalog.market m ON m.id = c.market_id
         JOIN catalog.product p ON p.state = 'active'
         LEFT JOIN catalog.channel_product cp ON cp.product_id = p.id AND cp.channel_id = c.id
         LEFT JOIN catalog.market_product mp ON mp.product_id = p.id AND mp.market_id = m.id
         WHERE c.id = $3 AND p.id > coalesce($1::bigint, 0)
             AND coalesce(cp.offered, mp.offered, m.offers_all)
         ORDER BY p.id LIMIT $2",
    )
    .bind(page.after::<i64>()?)
    .bind(page.one_more())
    .bind(read.input.id)
    .fetch_all(read.database.read())
    .await?;
    if products.is_empty() {
        store::channel(read.database.read(), read.input.id).await?;
    }
    Ok(Page::new(products, &page, |product| product.id))
}

#[derive(Serialize)]
pub(crate) struct Offers {
    items: Vec<MarketOffer>,
}

#[derive(Serialize)]
struct MarketOffer {
    market: i64,
    setting: OfferSetting,
    channels: Vec<ChannelOffer>,
}

#[derive(Serialize)]
struct ChannelOffer {
    channel: i64,
    setting: OfferSetting,
    /// The result of all settings.
    offered: bool,
    /// The product is also active, and the channel and its market are open.
    for_sale: bool,
}

#[derive(sqlx::FromRow)]
struct OfferRow {
    market: Option<i64>,
    channel: Option<i64>,
    market_setting: Option<bool>,
    channel_setting: Option<bool>,
    offers_all: Option<bool>,
    is_open: Option<bool>,
}

/// Every market and channel, and whether they offer the product.
pub(crate) async fn offers_of_product(read: Read<OneRecord>) -> Result<Offers, CommandError> {
    // Without any market, there is still one row for the product.
    let rows: Vec<OfferRow> = sqlx::query_as(
        "SELECT m.id AS market, c.id AS channel, mp.offered AS market_setting,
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
