use std::collections::HashMap;

use customer::api::{DataOf, Export, Working};
use ecomminux_kernel::api::{LocalTime, Read, Time, TimeZone};
use ecomminux_kernel::command::{CommandError, Database, Version};
use ecomminux_kernel::file::File;
use sales::api::{
    Order, State, order as sales_order, orders_of_customer, own_order as sales_own_order,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::store::{self, Start};

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneVariant {
    variant: i64,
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

#[derive(Serialize, JsonSchema)]
pub(crate) struct VariantFiles {
    version: Version,
    files: Vec<File>,
    downloads: Option<i32>,
    days: Option<i32>,
}

/// A file that belongs to an order. Its address comes only when a download is started.
#[derive(Serialize, JsonSchema)]
struct FileInfo {
    file: i64,
    variant: i64,
    /// As the buyer has ordered it.
    sku: String,
    product_name: String,
    name: String,
    #[serde(rename = "type")]
    media_type: String,
    size: i64,
    /// How many downloads can still be started. `None` means no limit.
    left: Option<u32>,
    /// `None` means no limit.
    ends_at: Option<Time>,
    ends_at_local: Option<LocalTime>,
    /// Of a download that can be continued without counting again.
    open_until: Option<Time>,
    open_until_local: Option<LocalTime>,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Files {
    files: Vec<FileInfo>,
    /// Of the order.
    time_zone: TimeZone,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct FilesForStaff {
    files: Vec<FileInfo>,
    /// Also of files that were removed since, the oldest first.
    started: Vec<Started>,
    /// Of the order.
    time_zone: TimeZone,
}

#[derive(Serialize, JsonSchema)]
struct Started {
    file: i64,
    at: Time,
    at_local: LocalTime,
}

#[derive(Serialize)]
struct ExportedDownload {
    order_number: String,
    #[serde(flatten)]
    started: Started,
    time_zone: TimeZone,
}

fn started(one: &Start, zone: &TimeZone) -> Started {
    Started {
        file: one.file,
        at: one.started_at,
        at_local: one.started_at.local(zone),
    }
}

/// For a customer who wants their data. Nothing is deleted here, because it shows that the shop has delivered.
pub(crate) fn add<'a>(
    database: &'a Database,
    of: &'a DataOf,
    export: &'a mut Export,
) -> Working<'a> {
    Box::pin(async move {
        let orders = orders_of_customer(database, of.customer).await?;
        let orders = orders.into_iter().map(|order| order.summary);
        let orders: HashMap<_, _> = orders.map(|order| (order.id, order)).collect();
        let ids: Vec<_> = orders.keys().copied().collect();
        let found = store::starts_of(database.read(), &ids).await?.into_iter();
        let all = found.filter_map(|(order, one)| {
            let order = orders.get(&order)?;
            Some(ExportedDownload {
                order_number: order.number.clone(),
                started: started(&one, &order.time_zone),
                time_zone: order.time_zone.clone(),
            })
        });
        export.add("downloads", &all.collect::<Vec<_>>())
    })
}

pub(crate) async fn variant(read: Read<OneVariant>) -> Result<VariantFiles, CommandError> {
    let id = read.input.variant;
    let version = store::version(read.database.read(), id).await?;
    let version = version.ok_or(CommandError::NotFound("files of the variant"))?;
    let mut db = read.database.read().acquire().await?;
    let files = store::files(&mut db, id).await?;
    let limits = store::limits(&mut db, id).await?;
    drop(db);
    Ok(VariantFiles {
        version,
        files: read.database.files(&files).await?,
        downloads: limits.and_then(|limits| limits.downloads),
        days: limits.and_then(|limits| limits.days),
    })
}

/// Empty unless the order is confirmed.
async fn files(database: &Database, order: &Order) -> Result<Vec<FileInfo>, CommandError> {
    if order.summary.state != State::Confirmed {
        return Ok(Vec::new());
    }
    let mut db = database.read().acquire().await?;
    let found = store::of_order(&mut db, order).await?;
    drop(db);
    let ids: Vec<_> = found.iter().map(|one| one.file).collect();
    let known = database.files(&ids).await?.into_iter();
    let mut known: HashMap<_, _> = known.map(|file| (file.id, file)).collect();
    let zone = &order.summary.time_zone;
    let infos = found.into_iter().filter_map(|one| {
        let file = known.remove(&one.file)?;
        let line = order
            .lines
            .iter()
            .find(|line| line.variant == one.variant)?;
        Some(FileInfo {
            file: one.file,
            variant: one.variant,
            sku: line.sku.clone(),
            product_name: line.name.clone(),
            name: file.name,
            media_type: file.media_type,
            size: file.size,
            left: one.left(),
            ends_at: one.ends_at,
            ends_at_local: one.ends_at.map(|time| time.local(zone)),
            open_until: one.open_until,
            open_until_local: one.open_until.map(|time| time.local(zone)),
        })
    });
    Ok(infos.collect())
}

pub(crate) async fn order(read: Read<OneOrder>) -> Result<FilesForStaff, CommandError> {
    let order = sales_order(&read.database, read.input.order).await?;
    let started = store::starts(read.database.read(), order.summary.id).await?;
    let zone = &order.summary.time_zone;
    let started = started.iter().map(|one| self::started(one, zone));
    Ok(FilesForStaff {
        files: files(&read.database, &order).await?,
        started: started.collect(),
        time_zone: zone.clone(),
    })
}

pub(crate) async fn own_order(read: Read<OwnOrder>) -> Result<Files, CommandError> {
    let order = sales_own_order(&read.database, &read.caller, &read.input.number).await?;
    Ok(Files {
        files: files(&read.database, &order).await?,
        time_zone: order.summary.time_zone,
    })
}
