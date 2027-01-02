use catalog::api::{ChannelCode, open_market};
use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::{CommandError, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api;
use crate::later::Later;
use crate::methods::NewMethod;
use crate::provider::providers;
use crate::store::{self, Payment};

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneChannel {
    /// The code of a channel, such as `eu_web`.
    channel: ChannelCode,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ChannelMethods {
    methods: Vec<OfferedMethod>,
}

#[derive(Serialize, JsonSchema)]
struct OfferedMethod {
    provider: String,
    name: String,
    test: bool,
    /// If there is a value, no token is needed.
    later: Option<Later>,
}

/// What a buyer can choose.
pub(crate) async fn channel(read: Read<OneChannel>) -> Result<ChannelMethods, CommandError> {
    let db = read.database.read();
    let market = open_market(db, &read.input.channel).await?.id;
    let found = store::market(db, market).await?;
    let all = providers(read.database.hooks())?;
    let methods = found.map(|(_, methods)| methods).unwrap_or_default();
    // The module of a provider can be gone.
    let offered = methods.into_iter().filter_map(|method| {
        let provider = all.find(&method.provider)?;
        Some(OfferedMethod {
            test: provider.is_test(),
            later: provider.later(),
            provider: method.provider,
            name: method.name,
        })
    });
    let methods = offered.collect();
    Ok(ChannelMethods { methods })
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct NoInput {}

#[derive(Serialize, JsonSchema)]
pub(crate) struct AllProviders {
    providers: Vec<KnownProvider>,
}

#[derive(Serialize, JsonSchema)]
struct KnownProvider {
    provider: &'static str,
    description: &'static str,
    test: bool,
}

pub(crate) async fn list_providers(read: Read<NoInput>) -> Result<AllProviders, CommandError> {
    let all = providers(read.database.hooks())?;
    let providers = all.iter().map(|one| KnownProvider {
        provider: one.code(),
        description: one.description(),
        test: one.is_test(),
    });
    let providers = providers.collect();
    Ok(AllProviders { providers })
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneMarket {
    market: i64,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct MarketMethods {
    market: i64,
    version: Version,
    methods: Vec<NewMethod>,
}

pub(crate) async fn market(read: Read<OneMarket>) -> Result<MarketMethods, CommandError> {
    let market = read.input.market;
    let found = store::market(read.database.read(), market).await?;
    let (version, methods) = found.ok_or(CommandError::NotFound("payment methods"))?;
    Ok(MarketMethods {
        market,
        version,
        methods,
    })
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OnePayment {
    payment: i64,
}

pub(crate) async fn payment(read: Read<OnePayment>) -> Result<Payment, CommandError> {
    api::payment(&read.database, read.input.payment).await
}

pub(crate) async fn list_payments(
    read: Read<NoInput>,
    page: PageRequest,
) -> Result<Page<Payment>, CommandError> {
    let (before, limit) = (page.after()?, page.one_more());
    let found = store::payments(read.database.read(), before, limit).await?;
    Ok(Page::new(found, &page, |payment| payment.id))
}
