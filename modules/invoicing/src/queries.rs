use customer::api::{DataOf, Export, Working};
use ecomminux_kernel::api::{LocalTime, Page, PageRequest, Read, Time, TimeZone};
use ecomminux_kernel::command::{CommandError, Database, Version};
use sales::api::{
    OrderSummary, order as sales_order, orders, orders_of_customer, own_order as sales_own_order,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::seller::Details;
use crate::store::{self, Content, Document, Kind};

#[derive(Deserialize, JsonSchema)]
pub(crate) struct NoInput {}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneMarket {
    market: i64,
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneOrder {
    order: i64,
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OwnOrder {
    /// The number of an order, as the buyer has it.
    number: String,
}

/// What everybody may see who may see the document.
#[derive(Serialize, JsonSchema)]
pub(crate) struct Shown {
    kind: Kind,
    number: String,
    /// For a credit note, the number of its invoice.
    invoice: Option<String>,
    issued_at: Time,
    /// The date of the document.
    issued_at_local: LocalTime,
    time_zone: TimeZone,
    #[serde(flatten)]
    content: Content,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ShownToStaff {
    id: i64,
    order: i64,
    market: i64,
    /// `None` for an invoice, and for the rest of a cancelled order.
    refund: Option<i64>,
    #[serde(flatten)]
    shown: Shown,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Documents<T> {
    documents: Vec<T>,
}

impl From<Document> for Shown {
    fn from(mut from: Document) -> Self {
        let time_zone = from.content.time_zone.take().unwrap_or_default();
        Self {
            kind: from.kind,
            number: from.number,
            invoice: from.invoice,
            issued_at: from.issued_at,
            issued_at_local: from.issued_at.local(&time_zone),
            time_zone,
            content: from.content,
        }
    }
}

impl From<Document> for ShownToStaff {
    fn from(from: Document) -> Self {
        Self {
            id: from.id,
            order: from.order,
            market: from.market,
            refund: from.refund,
            shown: from.into(),
        }
    }
}

pub(crate) async fn list_documents(
    read: Read<NoInput>,
    page: PageRequest,
) -> Result<Page<ShownToStaff>, CommandError> {
    let (before, limit) = (page.after()?, page.one_more());
    let found = store::newest(read.database.read(), before, limit).await?;
    let found = found.into_iter().map(ShownToStaff::from).collect();
    Ok(Page::new(found, &page, |one| one.id))
}

pub(crate) async fn order(read: Read<OneOrder>) -> Result<Documents<ShownToStaff>, CommandError> {
    let order = sales_order(&read.database, read.input.order).await?;
    let found = store::of_order(read.database.read(), order.summary.id).await?;
    Ok(Documents {
        documents: found.into_iter().map(ShownToStaff::from).collect(),
    })
}

pub(crate) async fn own_order(read: Read<OwnOrder>) -> Result<Documents<Shown>, CommandError> {
    let order = sales_own_order(&read.database, &read.caller, &read.input.number).await?;
    let found = store::of_order(read.database.read(), order.summary.id).await?;
    Ok(Documents {
        documents: found.into_iter().map(Shown::from).collect(),
    })
}

/// For a customer who wants their data. Nothing is ever deleted here.
pub(crate) fn add<'a>(
    database: &'a Database,
    of: &'a DataOf,
    export: &'a mut Export,
) -> Working<'a> {
    Box::pin(async move {
        let orders = orders_of_customer(database, of.customer).await?;
        let orders: Vec<_> = orders.iter().map(|order| order.summary.id).collect();
        let found = store::of_orders(database.read(), &orders).await?;
        let shown: Vec<_> = found.into_iter().map(Shown::from).collect();
        export.add("invoices_and_credit_notes", &shown)
    })
}

/// The oldest first.
pub(crate) async fn list_waiting(
    read: Read<NoInput>,
    page: PageRequest,
) -> Result<Page<OrderSummary>, CommandError> {
    let (after, limit) = (page.after()?, page.one_more());
    let ids = store::waiting(read.database.read(), None, after, limit).await?;
    let orders = orders(&read.database, &ids).await?;
    Ok(Page::new(orders, &page, |order| order.id))
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct SellerOfMarket {
    market: i64,
    version: Version,
    #[serde(flatten)]
    details: Details,
    invoice_prefix: String,
    credit_prefix: String,
}

pub(crate) async fn seller(read: Read<OneMarket>) -> Result<SellerOfMarket, CommandError> {
    let market = read.input.market;
    let found = store::seller(read.database.read(), market).await?;
    let (version, found) = found.ok_or(CommandError::NotFound("seller"))?;
    Ok(SellerOfMarket {
        market,
        version,
        details: found.details,
        invoice_prefix: found.invoice_prefix,
        credit_prefix: found.credit_prefix,
    })
}
