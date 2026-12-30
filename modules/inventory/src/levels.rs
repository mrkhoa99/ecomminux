//! Counts and corrections.

use std::collections::{BTreeSet, HashSet};

use catalog::api::{delivery_kinds, variants};
use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{EDIT, VARIANT};
use crate::check::{Found, MOST};
use crate::store::{self, NewLevel, Place};

const MOST_LEVELS: usize = 1000;

/// Enters how many pieces are at a location. Either all are saved or none.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CountStock {
    /// Of the location.
    pub id: i64,
    /// 1 to 1,000 variants.
    pub levels: Vec<CountedLevel>,
    /// For the history.
    pub note: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CountedLevel {
    pub variant: i64,
    pub quantity: i32,
    /// The version that the caller read, or `None` if there was no level.
    pub version: Option<Version>,
}

/// Adds pieces or takes them away. Either all are saved or none.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CorrectStock {
    /// Of the location.
    pub id: i64,
    /// 1 to 1,000 variants.
    pub changes: Vec<LevelChange>,
    pub reason: StockReason,
    /// For the history.
    pub note: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct LevelChange {
    pub variant: i64,
    /// Below zero to take pieces away. A variant without a level begins at zero.
    pub change: i32,
}

/// Why staff correct a level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StockReason {
    /// Adds pieces.
    Received,
    /// Adds pieces that a buyer has sent back.
    Returned,
    /// Takes pieces away.
    Damaged,
    /// Takes pieces away.
    Lost,
    Other,
}

/// In the order of the request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedLevels {
    pub levels: Vec<SavedLevel>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedLevel {
    pub variant: i64,
    pub quantity: i32,
    /// Send it with the next count.
    pub version: Version,
}

impl StockReason {
    const fn name(self) -> &'static str {
        match self {
            Self::Received => "received",
            Self::Returned => "returned",
            Self::Damaged => "damaged",
            Self::Lost => "lost",
            Self::Other => "other",
        }
    }

    const fn allows(self, change: i32) -> bool {
        match self {
            Self::Received | Self::Returned => change > 0,
            Self::Damaged | Self::Lost => change < 0,
            Self::Other => true,
        }
    }
}

/// Checks the number of lines, and that each has another variant that exists.
async fn check_variants(
    tx: &mut Tx,
    list: &str,
    ids: &[i64],
    found: &mut Found,
) -> Result<(), CommandError> {
    if ids.is_empty() {
        found.add(list, "required", "Send at least one variant");
        return Ok(());
    }
    let kinds = delivery_kinds(tx.hooks())?;
    let known = variants(tx.db(), &kinds, ids).await?;
    let known: HashSet<_> = known.iter().map(|variant| variant.id).collect();
    let mut named = HashSet::new();
    for (place, id) in ids.iter().enumerate() {
        let field = format!("{list}[{place}].variant");
        if !named.insert(id) {
            found.add(field, "repeated", "Name each variant once");
        } else if !known.contains(id) {
            found.add(field, "unknown", "This variant does not exist");
        }
    }
    Ok(())
}

/// Before anything else, because a long list is slow to check.
fn check_length(list: &str, length: usize) -> Result<(), CommandError> {
    if length <= MOST_LEVELS {
        return Ok(());
    }
    let mut found = Found::default();
    found.add(list, "too_many", "Send at most 1000 variants");
    Err(CommandError::Invalid(found.into_problems()))
}

async fn check_location(tx: &mut Tx, id: i64) -> Result<(), CommandError> {
    match store::location_exists(tx.db(), id).await? {
        true => Ok(()),
        false => Err(CommandError::NotFound("location")),
    }
}

/// What the history says about a change.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Why<'a> {
    pub(crate) reason: &'static str,
    pub(crate) note: Option<&'a str>,
    /// Of a parcel.
    pub(crate) order: Option<i64>,
}

/// Saves new levels of locked rows with their history, and tells other modules. This is the only way to change a level.
pub(crate) async fn save(
    tx: &mut Tx,
    changes: &[NewLevel],
    why: Why<'_>,
) -> Result<(), CommandError> {
    if changes.is_empty() {
        tx.nothing_to_record();
        return Ok(());
    }
    store::save(tx.db(), changes, why).await?;
    let changed: BTreeSet<_> = changes.iter().map(|new| new.place.0).collect();
    for variant in changed {
        tx.record(VARIANT, variant, "stock_changed");
    }
    Ok(())
}

/// A level as a number in JSON. It always fits, because of the limits.
pub(crate) fn number(quantity: i64) -> i32 {
    i32::try_from(quantity).unwrap_or(i32::MAX)
}

impl Command for CountStock {
    const NAME: &'static str = "inventory.count_stock";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedLevels;

    async fn run(&self, tx: &mut Tx) -> Result<SavedLevels, CommandError> {
        check_length("levels", self.levels.len())?;
        check_location(tx, self.id).await?;
        let mut found = Found::default();
        let ids: Vec<_> = self.levels.iter().map(|level| level.variant).collect();
        check_variants(tx, "levels", &ids, &mut found).await?;
        for (place, level) in self.levels.iter().enumerate() {
            found.quantity(format!("levels[{place}].quantity"), level.quantity);
        }
        let note = found.note(self.note.as_deref());
        found.into_problems().into_result()?;

        let places: Vec<Place> = ids.iter().map(|id| (*id, self.id)).collect();
        let before = store::lock(tx.db(), &places).await?;
        let mut changes = Vec::new();
        let mut levels = Vec::new();
        for (place, level) in places.iter().zip(&self.levels) {
            let old = before.get(place).copied().unwrap_or_default();
            if old.known_version() != level.version {
                return Err(CommandError::Conflict("a stock level has changed"));
            }
            let quantity = i64::from(level.quantity);
            let mut version = old.version;
            if old.is_new() || old.quantity != quantity {
                changes.push(old.to(*place, quantity));
                version += 1;
            }
            levels.push(SavedLevel {
                variant: level.variant,
                quantity: level.quantity,
                version: Version::new(version),
            });
        }
        let why = Why {
            reason: "counted",
            note,
            order: None,
        };
        save(tx, &changes, why).await?;
        Ok(SavedLevels { levels })
    }
}

impl Command for CorrectStock {
    const NAME: &'static str = "inventory.correct_stock";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedLevels;

    async fn run(&self, tx: &mut Tx) -> Result<SavedLevels, CommandError> {
        check_length("changes", self.changes.len())?;
        check_location(tx, self.id).await?;
        let mut found = Found::default();
        let ids: Vec<_> = self.changes.iter().map(|one| one.variant).collect();
        check_variants(tx, "changes", &ids, &mut found).await?;
        for (place, one) in self.changes.iter().enumerate() {
            let field = format!("changes[{place}].change");
            if one.change == 0 || i64::from(one.change).abs() > MOST {
                let message = "Enter a number up to 1000000000, but not zero";
                found.add(field, "invalid", message);
            } else if !self.reason.allows(one.change) {
                let message = "This reason needs a number on the other side of zero";
                found.add(field, "wrong_direction", message);
            }
        }
        let note = found.note(self.note.as_deref());
        found.into_problems().into_result()?;

        let places: Vec<Place> = ids.iter().map(|id| (*id, self.id)).collect();
        let before = store::lock(tx.db(), &places).await?;
        let mut found = Found::default();
        let mut changes = Vec::new();
        let mut levels = Vec::new();
        for (number_of, (place, one)) in places.iter().zip(&self.changes).enumerate() {
            let old = before.get(place).copied().unwrap_or_default();
            let quantity = old.quantity + i64::from(one.change);
            let field = format!("changes[{number_of}].change");
            if quantity < 0 {
                let message = format!("There are only {}", old.quantity);
                found.add(field, "not_enough", &message);
            } else if quantity > MOST {
                found.add(field, "too_large", "The highest level is 1000000000");
            }
            changes.push(old.to(*place, quantity));
            levels.push(SavedLevel {
                variant: one.variant,
                quantity: number(quantity),
                version: Version::new(old.version + 1),
            });
        }
        found.into_problems().into_result()?;
        let why = Why {
            reason: self.reason.name(),
            note,
            order: None,
        };
        save(tx, &changes, why).await?;
        Ok(SavedLevels { levels })
    }
}
