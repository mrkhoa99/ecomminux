use std::collections::HashMap;

use customer::api::{DataOf, Export, Working};
use ecomminux_kernel::api::{LocalTime, Page, PageRequest, Read, Time, TimeZone};
use ecomminux_kernel::command::{CommandError, Database};
use inventory::api::reserved_stock;
use sales::api::{
    Order, OrderSummary, order as sales_order, orders, orders_of_customer,
    own_order as sales_own_order,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::store::{self, Parcel, State};

#[derive(Deserialize, JsonSchema)]
pub(crate) struct NoInput {}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneOrder {
    order: i64,
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OwnOrder {
    /// The number of an order, as the buyer has it.
    number: String,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ParcelInfo {
    id: i64,
    /// Only for staff.
    #[serde(skip_serializing_if = "Option::is_none")]
    location: Option<i64>,
    state: State,
    carrier: Option<String>,
    tracking: Option<String>,
    sent_at: Time,
    sent_at_local: LocalTime,
    returned_at: Option<Time>,
    returned_at_local: Option<LocalTime>,
    /// Of the order.
    time_zone: TimeZone,
    lines: Vec<Line>,
}

#[derive(Serialize, JsonSchema)]
struct Line {
    variant: i64,
    /// As the buyer has ordered it.
    sku: String,
    name: String,
    quantity: i32,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Parcels {
    parcels: Vec<ParcelInfo>,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ParcelsForStaff {
    parcels: Vec<ParcelInfo>,
    to_send: Vec<ToSend>,
}

#[derive(Serialize, JsonSchema)]
struct ToSend {
    variant: i64,
    location: i64,
    quantity: i64,
}

/// The oldest first.
async fn parcels(
    database: &Database,
    order: &Order,
    is_staff: bool,
) -> Result<Vec<ParcelInfo>, CommandError> {
    let found = store::of_orders(database.read(), &[order.summary.id]).await?;
    Ok(infos(found, order, is_staff))
}

fn infos(found: Vec<Parcel>, order: &Order, is_staff: bool) -> Vec<ParcelInfo> {
    let names = order.lines.iter();
    let names: HashMap<_, _> = names
        .map(|line| (line.variant, (&line.sku, &line.name)))
        .collect();
    let zone = &order.summary.time_zone;
    let infos = found.into_iter().map(|one| {
        let lines = one.lines.iter().map(|line| {
            let known = names.get(&line.variant);
            let (sku, name) = known.map_or_else(Default::default, |(sku, name)| {
                (String::clone(sku), String::clone(name))
            });
            Line {
                variant: line.variant,
                sku,
                name,
                quantity: line.quantity,
            }
        });
        ParcelInfo {
            id: one.id,
            location: is_staff.then_some(one.location),
            state: one.state,
            lines: lines.collect(),
            carrier: one.carrier,
            tracking: one.tracking,
            sent_at: one.sent_at,
            sent_at_local: one.sent_at.local(zone),
            returned_at: one.returned_at,
            returned_at_local: one.returned_at.map(|time| time.local(zone)),
            time_zone: zone.clone(),
        }
    });
    infos.collect()
}

pub(crate) async fn order(read: Read<OneOrder>) -> Result<ParcelsForStaff, CommandError> {
    let order = sales_order(&read.database, read.input.order).await?;
    let held = reserved_stock(read.database.read(), read.input.order).await?;
    let to_send = held.into_iter().map(|one| ToSend {
        variant: one.variant,
        location: one.location,
        quantity: one.quantity,
    });
    Ok(ParcelsForStaff {
        parcels: parcels(&read.database, &order, true).await?,
        to_send: to_send.collect(),
    })
}

pub(crate) async fn own_order(read: Read<OwnOrder>) -> Result<Parcels, CommandError> {
    let order = sales_own_order(&read.database, &read.caller, &read.input.number).await?;
    Ok(Parcels {
        parcels: parcels(&read.database, &order, false).await?,
    })
}

/// The oldest first.
pub(crate) async fn list_open(
    read: Read<NoInput>,
    page: PageRequest,
) -> Result<Page<OrderSummary>, CommandError> {
    let (after, limit) = (page.after()?, page.one_more());
    let ids = store::open(read.database.read(), after, limit).await?;
    let orders = orders(&read.database, &ids).await?;
    Ok(Page::new(orders, &page, |order| order.id))
}

#[derive(Serialize)]
struct ExportedParcel {
    order_number: String,
    #[serde(flatten)]
    parcel: ParcelInfo,
}

/// For a customer who wants their data. Nothing is deleted here.
pub(crate) fn add<'a>(
    database: &'a Database,
    of: &'a DataOf,
    export: &'a mut Export,
) -> Working<'a> {
    Box::pin(async move {
        let orders = orders_of_customer(database, of.customer).await?;
        let ids: Vec<_> = orders.iter().map(|order| order.summary.id).collect();
        let mut found: HashMap<_, Vec<_>> = HashMap::new();
        for parcel in store::of_orders(database.read(), &ids).await? {
            found.entry(parcel.order).or_default().push(parcel);
        }
        let mut all = Vec::new();
        for order in &orders {
            let own = found.remove(&order.summary.id).unwrap_or_default();
            all.extend(infos(own, order, false).into_iter().map(|parcel| {
                let order_number = order.summary.number.clone();
                ExportedParcel {
                    order_number,
                    parcel,
                }
            }));
        }
        export.add("parcels", &all)
    })
}
