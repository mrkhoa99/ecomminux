use std::time::{Duration, SystemTime};

use ecomminux_kernel::api::{Page, PageRequest, Read, Time};
use ecomminux_kernel::command::{CommandError, Database, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::address::Address;
use crate::store;

#[derive(Deserialize, JsonSchema)]
pub(crate) struct NoInput {}

#[derive(Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct Me {
    customer: i64,
    #[schemars(extend("x-personal" = true))]
    name: String,
    #[schemars(extend("x-personal" = true))]
    email: String,
}

pub(crate) async fn me(read: Read<NoInput>) -> Result<Me, CommandError> {
    let customer = read.caller.customer_id();
    let customer = customer.ok_or(CommandError::UnknownCaller)?;
    let me = store::me(read.database.read(), customer).await?;
    me.ok_or(CommandError::NotFound("customer"))
}

#[derive(Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct ListedGroup {
    id: i64,
    version: Version,
    code: String,
    name: String,
}

pub(crate) async fn list_groups(
    read: Read<NoInput>,
    page: PageRequest,
) -> Result<Page<ListedGroup>, CommandError> {
    let (after, limit) = (page.after()?, page.one_more());
    let found = store::groups(read.database.read(), after, limit).await?;
    Ok(Page::new(found, &page, |group| group.id))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct Search {
    /// The whole address.
    email: Option<String>,
    /// The ID of a group. Only its customers.
    group: Option<i64>,
}

#[derive(sqlx::FromRow)]
pub(crate) struct ListedCustomer {
    id: i64,
    email: String,
    name: String,
    group_id: i64,
    /// Microseconds since 1970.
    created: i64,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ShownCustomer {
    id: i64,
    #[schemars(extend("x-personal" = true))]
    email: String,
    #[schemars(extend("x-personal" = true))]
    name: String,
    group: i64,
    created_at: Time,
}

impl From<ListedCustomer> for ShownCustomer {
    fn from(one: ListedCustomer) -> Self {
        let created = Duration::from_micros(one.created.unsigned_abs());
        Self {
            id: one.id,
            email: one.email,
            name: one.name,
            group: one.group_id,
            created_at: Time(SystemTime::UNIX_EPOCH + created),
        }
    }
}

pub(crate) async fn list_customers(
    read: Read<Search>,
    page: PageRequest,
) -> Result<Page<ShownCustomer>, CommandError> {
    // As it is saved.
    let email = read.input.email.map(|email| email.trim().to_lowercase());
    let search = (email.as_deref(), read.input.group);
    let (after, limit) = (page.after()?, page.one_more());
    let found = store::customers(read.database.read(), search, after, limit).await?;
    let shown = found.into_iter().map(ShownCustomer::from);
    Ok(Page::new(shown.collect(), &page, |customer| customer.id))
}

/// For staff.
pub(crate) async fn one_customer(read: Read<OneCustomer>) -> Result<ShownCustomer, CommandError> {
    let found = store::customer(read.database.read(), read.input.id).await?;
    let found = found.ok_or(CommandError::NotFound("customer"))?;
    Ok(found.into())
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Addresses {
    addresses: Vec<ShownAddress>,
}

#[derive(Serialize, JsonSchema)]
struct ShownAddress {
    id: i64,
    version: Version,
    usual: bool,
    address: Address,
}

async fn addresses(database: &Database, customer: i64) -> Result<Addresses, CommandError> {
    let all = store::addresses(database.read(), customer).await?;
    let all = all.into_iter().map(|one| ShownAddress {
        id: one.id,
        version: one.version,
        usual: one.usual,
        address: one.address,
    });
    let addresses = all.collect();
    Ok(Addresses { addresses })
}

/// Of whoever is signed in.
pub(crate) async fn own_addresses(read: Read<NoInput>) -> Result<Addresses, CommandError> {
    let customer = read.caller.customer_id();
    let customer = customer.ok_or(CommandError::UnknownCaller)?;
    addresses(&read.database, customer).await
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneCustomer {
    id: i64,
}

/// For staff.
pub(crate) async fn addresses_of(read: Read<OneCustomer>) -> Result<Addresses, CommandError> {
    let customer = read.input.id;
    if !store::account_exists(read.database.read(), customer).await? {
        return Err(CommandError::NotFound("customer"));
    }
    addresses(&read.database, customer).await
}
