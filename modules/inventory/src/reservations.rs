//! What orders do with stock. They run these commands inside their own.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use catalog::api::{VariantInfo, delivery_kinds, variants};
use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::allocate::allocate;
use crate::api::{EDIT, VARIANT};
use crate::check::{Found, MOST};
use crate::levels::{Why, save};
use crate::store::{NewLevel, Place, reservations};

const MOST_LINES: usize = 1000;

/// Holds pieces for an order, from the locations of its market. Everything is reserved or nothing. Variants that are not shipped need
/// no stock.
///
/// Run it in the command that saves the order, which must hold the lock of the order. The same reservation again does nothing.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReserveStock {
    pub order: i64,
    pub market: i64,
    /// 1 to 1,000 variants, each once.
    pub lines: Vec<StockLine>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct StockLine {
    pub variant: i64,
    /// Above zero.
    pub quantity: i32,
}

/// Lets go of everything that an order still holds, because it is cancelled or was never paid. A second time does nothing.
///
/// The caller must hold the lock of the order.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ReleaseStock {
    pub order: i64,
}

/// A parcel leaves a location. Its pieces are taken from the reservation of the order and from the level.
///
/// The caller must hold the lock of the order, and must know whether this parcel has left already: a second time counts again.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShipStock {
    pub order: i64,
    pub location: i64,
    /// 1 to 1,000 variants, each once. Without those that need no stock.
    pub lines: Vec<StockLine>,
}

/// What buyers in a market can order now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct AvailableStock {
    pub variant: i64,
    /// `None` if it needs no stock, such as a gift card.
    pub pieces: Option<i64>,
}

/// An unknown delivery kind needs stock, so that nothing is sold by mistake.
fn needs_stock(variant: &VariantInfo) -> bool {
    variant.delivery.is_none_or(|kind| kind.is_shipped())
}

/// What is available in a market, in the order of the variants. One that does not exist is left out.
///
/// The answer is true at this moment only. Only [`ReserveStock`] decides who gets the last piece.
pub async fn available_stock(
    database: &Database,
    market: i64,
    ids: &[i64],
) -> Result<Vec<AvailableStock>, CommandError> {
    let db = database.read();
    let known = variants(db, &delivery_kinds(database.hooks())?, ids).await?;
    let own = reservations::market(db, market).await?;
    let locations = own.map(|own| own.locations).unwrap_or_default();
    let free = reservations::free(db, ids, &locations).await?;
    let known = known.iter().map(|variant| {
        let pieces = free.get(&variant.id).copied().unwrap_or(0);
        AvailableStock {
            variant: variant.id,
            pieces: needs_stock(variant).then_some(pieces),
        }
    });
    Ok(known.collect())
}

fn check_lines(lines: &[StockLine]) -> Result<Found, CommandError> {
    let mut found = Found::default();
    if lines.is_empty() {
        found.add("lines", "required", "Send at least one variant");
    }
    if lines.len() > MOST_LINES {
        found.add("lines", "too_many", "Send at most 1000 variants");
        return Err(CommandError::Invalid(found.into_problems()));
    }
    let mut named = HashSet::new();
    for (number, line) in lines.iter().enumerate() {
        if !named.insert(line.variant) {
            let field = format!("lines[{number}].variant");
            found.add(field, "repeated", "Name each variant once");
        }
        if !(1..=MOST).contains(&i64::from(line.quantity)) {
            let field = format!("lines[{number}].quantity");
            found.add(field, "invalid", "Enter 1 to 1000000000");
        }
    }
    Ok(found)
}

impl Command for ReserveStock {
    const NAME: &'static str = "inventory.reserve_stock";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let mut found = check_lines(&self.lines)?;
        let ids: Vec<_> = self.lines.iter().map(|line| line.variant).collect();
        let kinds = delivery_kinds(tx.hooks())?;
        let known = variants(tx.db(), &kinds, &ids).await?.into_iter();
        let known: HashMap<_, _> = known.map(|variant| (variant.id, variant)).collect();
        // Those that need stock, with the number of their line.
        let (mut numbers, mut wanted) = (Vec::new(), Vec::new());
        for (number, line) in self.lines.iter().enumerate() {
            match known.get(&line.variant) {
                Some(variant) if needs_stock(variant) => {
                    numbers.push(number);
                    wanted.push((line.variant, i64::from(line.quantity)));
                }
                Some(_) => {}
                None => {
                    let field = format!("lines[{number}].variant");
                    found.add(field, "unknown", "This variant does not exist");
                }
            }
        }
        found.into_problems().into_result()?;

        let own = reservations::market(tx.db(), self.market).await?;
        let locations = own.map(|own| own.locations).unwrap_or_default();
        let ids: Vec<_> = wanted.iter().map(|(variant, _)| *variant).collect();
        let shelves = reservations::lock_shelves(tx.db(), &ids, &locations).await?;
        // Now nobody else can reserve these for the same order.
        let mut held: BTreeMap<i64, i64> = BTreeMap::new();
        for one in reservations::of_order(tx.db(), self.order).await? {
            *held.entry(one.variant).or_default() += one.quantity;
        }
        if !held.is_empty() {
            if held != wanted.iter().copied().collect() {
                return Err(CommandError::Conflict("the order has another reservation"));
            }
            wanted.clear();
        }
        if wanted.is_empty() {
            tx.nothing_to_record();
            return Ok(());
        }
        let free = shelves.iter().map(|(place, shelf)| (*place, shelf.free()));
        let taken = allocate(&wanted, &locations, &free.collect());
        let taken = taken.map_err(|missing| {
            let mut found = Found::default();
            for (place, pieces) in missing {
                let field = format!("lines[{}].quantity", numbers[place]);
                let message = format!("Only {pieces} are available");
                found.add(field, "not_enough", &message);
            }
            CommandError::Invalid(found.into_problems())
        })?;
        reservations::hold(tx.db(), self.order, &taken).await?;
        for variant in ids.into_iter().collect::<BTreeSet<_>>() {
            tx.record(VARIANT, variant, "reserved");
        }
        Ok(())
    }
}

impl Command for ReleaseStock {
    const NAME: &'static str = "inventory.release_stock";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        reservations::lock_of_order(tx.db(), self.order).await?;
        let released = reservations::let_go(tx.db(), self.order).await?;
        if released.is_empty() {
            tx.nothing_to_record();
        }
        for variant in released {
            tx.record(VARIANT, variant, "released");
        }
        Ok(())
    }
}

impl Command for ShipStock {
    const NAME: &'static str = "inventory.ship_stock";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        check_lines(&self.lines)?.into_problems().into_result()?;
        let ids: Vec<_> = self.lines.iter().map(|line| line.variant).collect();
        let shelves = reservations::lock_shelves(tx.db(), &ids, &[self.location]).await?;
        let held = reservations::of_order(tx.db(), self.order)
            .await?
            .into_iter();
        let held: HashMap<Place, i64> = held
            .map(|one| ((one.variant, one.location), one.quantity))
            .collect();
        let mut found = Found::default();
        let (mut parcel, mut changes) = (Vec::new(), Vec::new());
        for (number, line) in self.lines.iter().enumerate() {
            let place = (line.variant, self.location);
            let wanted = i64::from(line.quantity);
            let held = held.get(&place).copied().unwrap_or(0);
            let on_shelf = shelves.get(&place).copied().unwrap_or_default().quantity;
            let field = format!("lines[{number}].quantity");
            if wanted > held {
                let message = format!("The order has only {held} here");
                found.add(field, "not_reserved", &message);
            } else if wanted > on_shelf {
                let message = format!("The level is only {on_shelf}. Correct it first");
                found.add(field, "not_enough", &message);
            }
            parcel.push((place, wanted));
            changes.push(NewLevel {
                place,
                change: -wanted,
                quantity: on_shelf - wanted,
            });
        }
        found.into_problems().into_result()?;
        reservations::let_go_of(tx.db(), self.order, &parcel).await?;
        let why = Why {
            reason: "shipped",
            order: Some(self.order),
            ..Why::default()
        };
        save(tx, &changes, why).await
    }
}
