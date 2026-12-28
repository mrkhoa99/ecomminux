use std::collections::HashMap;

use ecomminux_kernel::api::{Page, PageRequest, Read, Time};
use ecomminux_kernel::command::{CommandError, Database};
use inventory::api::reserved_stock;
use sales::api::{Order, OrderSummary, order as sales_order, own_order as sales_own_order};
use serde::{Deserialize, Serialize};

use crate::store::{self, State};

#[derive(Deserialize)]
pub(crate) struct NoInput {}

#[derive(Deserialize)]
pub(crate) struct OneOrder {
    order: i64,
}

#[derive(Deserialize)]
pub(crate) struct OwnOrder {
    number: String,
}

#[derive(Serialize)]
pub(crate) struct ParcelInfo {
    id: i64,
    /// Only for staff.
    #[serde(skip_serializing_if = "Option::is_none")]
    location: Option<i64>,
    state: State,
    carrier: Option<String>,
    tracking: Option<String>,
    sent_at: Time,
    returned_at: Option<Time>,
    lines: Vec<Line>,
}

#[derive(Serialize)]
struct Line {
    variant: i64,
    /// As the buyer has ordered it.
    sku: String,
    name: String,
    quantity: i32,
}

#[derive(Serialize)]
pub(crate) struct Parcels {
    parcels: Vec<ParcelInfo>,
}

#[derive(Serialize)]
pub(crate) struct ParcelsForStaff {
    parcels: Vec<ParcelInfo>,
    to_send: Vec<ToSend>,
}

#[derive(Serialize)]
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
    let names = order.lines.iter();
    let names: HashMap<_, _> = names
        .map(|line| (line.variant, (&line.sku, &line.name)))
        .collect();
    let found = store::of_order(database.read(), order.summary.id).await?;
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
            returned_at: one.returned_at,
        }
    });
    Ok(infos.collect())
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
    let mut orders = Vec::new();
    for id in store::open(read.database.read(), after, limit).await? {
        orders.push(sales_order(&read.database, id).await?.summary);
    }
    Ok(Page::new(orders, &page, |order| order.id))
}
