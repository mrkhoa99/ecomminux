//! The orders of a customer who wants their data, or whose account is deleted. Orders always stay as they are.

use customer::api::{DataOf, Export, Working};
use ecomminux_kernel::api::{LocalTime, Page, PageRequest, Read, Time, TimeZone};
use ecomminux_kernel::command::{CommandError, Database, Tx};
use payment::api::{Payment, payments};
use schemars::JsonSchema;
use serde::Serialize;

use crate::queries::NoInput;
use crate::store::{self, Order};

#[derive(Serialize)]
struct ExportedOrder {
    #[serde(flatten)]
    order: Order,
    payment_details: Option<Payment>,
}

pub(crate) fn add<'a>(
    database: &'a Database,
    of: &'a DataOf,
    export: &'a mut Export,
) -> Working<'a> {
    Box::pin(async move {
        let orders = store::of_customer(database.read(), of.customer).await?;
        let ids: Vec<_> = orders
            .iter()
            .filter_map(|one| one.summary.payment)
            .collect();
        let mut payments = payments(database, &ids).await?;
        payments.sort_unstable_by_key(|one| one.id);
        let orders = orders.into_iter().map(|order| {
            let paid = order.summary.payment;
            let place = paid.and_then(|id| payments.binary_search_by_key(&id, |one| one.id).ok());
            ExportedOrder {
                order,
                payment_details: place.map(|place| payments[place].clone()),
            }
        });
        export.add("orders", &orders.collect::<Vec<_>>())
    })
}

/// Writes down which orders belong to a customer who is gone. No order can come later, because the deletion waits for the commands of
/// the customer.
pub(crate) fn track<'a>(tx: &'a mut Tx, of: &'a DataOf) -> Working<'a> {
    Box::pin(store::track_deleted(tx.db(), of.customer))
}

/// An order whose customer is gone.
#[derive(Serialize, JsonSchema)]
pub(crate) struct Tracked {
    pub(crate) order: i64,
    pub(crate) number: String,
    /// The number that the customer had.
    pub(crate) customer: i64,
    pub(crate) ordered_at: Time,
    pub(crate) ordered_at_local: LocalTime,
    pub(crate) deleted_at: Time,
    pub(crate) deleted_at_local: LocalTime,
    /// When staff removed the personal data. `None` while it is still there.
    pub(crate) cleaned_at: Option<Time>,
    pub(crate) cleaned_at_local: Option<LocalTime>,
    /// Of the order.
    pub(crate) time_zone: TimeZone,
}

/// The oldest order first.
pub(crate) async fn list_tracked(
    read: Read<NoInput>,
    page: PageRequest,
) -> Result<Page<Tracked>, CommandError> {
    let (after, limit) = (page.after()?, page.one_more());
    let found = store::tracked(read.database.read(), after, limit).await?;
    Ok(Page::new(found, &page, |one| one.order))
}
