use std::collections::HashMap;

use catalog::api::{delivery_kinds, variants, variants_of_product};
use ecomminux_kernel::api::{Page, PageRequest, Read, Time};
use ecomminux_kernel::command::{CommandError, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::check::time;
use crate::levels::number;
use crate::markets::check_market;
use crate::store::{self, reservations};

#[derive(Deserialize, JsonSchema)]
pub(crate) struct Nothing {}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedLocation {
    id: i64,
    version: Version,
    code: String,
    name: String,
}

pub(crate) async fn list_locations(
    read: Read<Nothing>,
    page: PageRequest,
) -> Result<Page<ListedLocation>, CommandError> {
    let (after, limit) = (page.after()?, page.one_more());
    let found = store::list_locations(read.database.read(), after, limit).await?;
    let found = found.into_iter().map(|location| ListedLocation {
        id: location.id,
        version: location.version,
        code: location.code,
        name: location.name,
    });
    Ok(Page::new(found.collect(), &page, |location| location.id))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct One {
    id: i64,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ProductLevels {
    variants: Vec<VariantLevels>,
}

#[derive(Serialize, JsonSchema)]
struct VariantLevels {
    id: i64,
    sku: String,
    levels: Vec<LocationLevel>,
}

#[derive(Serialize, JsonSchema)]
struct LocationLevel {
    location: i64,
    quantity: i32,
    /// What orders hold of it.
    reserved: i32,
    version: Version,
}

/// All levels of a product. A location that is not there has none.
pub(crate) async fn levels_of_product(read: Read<One>) -> Result<ProductLevels, CommandError> {
    let db = read.database.read();
    let kinds = delivery_kinds(read.database.hooks())?;
    let own = variants_of_product(db, &kinds, read.input.id).await?;
    if own.is_empty() {
        return Err(CommandError::NotFound("product"));
    }
    let ids: Vec<_> = own.iter().map(|variant| variant.id).collect();
    let mut levels: HashMap<i64, Vec<LocationLevel>> = HashMap::new();
    for level in store::of_variants(db, &ids).await? {
        let place = levels.entry(level.variant).or_default();
        place.push(LocationLevel {
            location: level.location,
            quantity: number(level.quantity),
            reserved: number(level.reserved),
            version: level.version,
        });
    }
    let variants = own.into_iter().map(|variant| VariantLevels {
        id: variant.id,
        sku: variant.sku,
        levels: levels.remove(&variant.id).unwrap_or_default(),
    });
    let variants = variants.collect();
    Ok(ProductLevels { variants })
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedLevel {
    variant: i64,
    product: i64,
    sku: String,
    quantity: i32,
    /// What orders hold of it.
    reserved: i32,
    version: Version,
}

pub(crate) async fn list_levels(
    read: Read<One>,
    page: PageRequest,
) -> Result<Page<ListedLevel>, CommandError> {
    let (db, location) = (read.database.read(), read.input.id);
    if !store::location_exists(db, location).await? {
        return Err(CommandError::NotFound("location"));
    }
    let levels = store::at_location(db, location, page.after()?, page.one_more()).await?;
    let ids: Vec<_> = levels.iter().map(|level| level.variant).collect();
    let kinds = delivery_kinds(read.database.hooks())?;
    let known = variants(db, &kinds, &ids).await?.into_iter();
    let mut known: HashMap<_, _> = known.map(|variant| (variant.id, variant)).collect();
    let levels = levels.into_iter().map(|level| {
        let variant = known.remove(&level.variant);
        let variant = variant.ok_or_else(|| CommandError::internal("a variant is missing"))?;
        Ok(ListedLevel {
            variant: variant.id,
            product: variant.product_id,
            sku: variant.sku,
            quantity: number(level.quantity),
            reserved: number(level.reserved),
            version: level.version,
        })
    });
    let levels = levels.collect::<Result<Vec<_>, CommandError>>()?;
    Ok(Page::new(levels, &page, |level| level.variant))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneVariant {
    variant: i64,
    /// The ID of a location. Only the changes there.
    location: Option<i64>,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedChange {
    id: i64,
    location: i64,
    change: i32,
    quantity: i32,
    reason: String,
    note: Option<String>,
    /// Of a parcel.
    order: Option<i64>,
    at: Time,
}

pub(crate) async fn list_changes(
    read: Read<OneVariant>,
    page: PageRequest,
) -> Result<Page<ListedChange>, CommandError> {
    let (db, variant) = (read.database.read(), read.input.variant);
    let kinds = delivery_kinds(read.database.hooks())?;
    if variants(db, &kinds, &[variant]).await?.is_empty() {
        return Err(CommandError::NotFound("variant"));
    }
    let (after, limit) = (page.after()?, page.one_more());
    let found = store::history(db, variant, read.input.location, after, limit).await?;
    let found = found.into_iter().map(|one| ListedChange {
        id: one.id,
        location: one.location,
        change: number(one.change),
        quantity: number(one.quantity),
        reason: one.reason,
        note: one.note,
        order: one.order,
        at: time(one.at),
    });
    Ok(Page::new(found.collect(), &page, |one| one.id))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OneMarket {
    market: i64,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct LocationsOfMarket {
    /// `None` if nobody has set them.
    version: Option<Version>,
    locations: Vec<i64>,
}

pub(crate) async fn market_locations(
    read: Read<OneMarket>,
) -> Result<LocationsOfMarket, CommandError> {
    let (db, market) = (read.database.read(), read.input.market);
    check_market(db, market).await?;
    let own = reservations::market(db, market).await?;
    Ok(LocationsOfMarket {
        version: own.as_ref().map(|own| own.version),
        locations: own.map(|own| own.locations).unwrap_or_default(),
    })
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct OnePlace {
    id: i64,
    variant: i64,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedReservation {
    order: i64,
    quantity: i32,
}

/// The orders that hold a variant at a location.
pub(crate) async fn list_reservations(
    read: Read<OnePlace>,
    page: PageRequest,
) -> Result<Page<ListedReservation>, CommandError> {
    let (db, OnePlace { id, variant }) = (read.database.read(), read.input);
    if !store::location_exists(db, id).await? {
        return Err(CommandError::NotFound("location"));
    }
    let kinds = delivery_kinds(read.database.hooks())?;
    if variants(db, &kinds, &[variant]).await?.is_empty() {
        return Err(CommandError::NotFound("variant"));
    }
    let (after, limit) = (page.after()?, page.one_more());
    let found = reservations::holders(db, (variant, id), after, limit).await?;
    let found = found
        .into_iter()
        .map(|(order, quantity)| ListedReservation {
            order,
            quantity: number(quantity),
        });
    Ok(Page::new(found.collect(), &page, |one| one.order))
}
