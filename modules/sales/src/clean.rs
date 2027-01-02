//! Staff remove the personal data from old orders of deleted customers. Invoices and credit notes keep it, because they never change.

use std::collections::HashSet;
use std::pin::Pin;
use std::time::Duration;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::Read;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx};
use ecomminux_kernel::hook::{AdjustPlace, Hook, Hooks};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgConnection;

use crate::api::{CLEAN, DELETED_CUSTOMER_ORDER};
use crate::store;

/// So that other requests do not wait long.
const MOST_AT_ONCE: usize = 200;

pub type FindingOrders<'a> =
    Pin<Box<dyn Future<Output = Result<Vec<i64>, CommandError>> + Send + 'a>>;

/// Gives those of the orders whose name and address a module still needs, for example for a parcel. It changes nothing.
pub type FindNeeded = for<'a> fn(&'a mut PgConnection, &'a [i64]) -> FindingOrders<'a>;

/// Is private, so that [`keep_address_of`] is the only way in.
pub(crate) const NEEDED: AdjustPlace<(), Finders> = AdjustPlace::new(
    "sales.needed_addresses",
    "Names old orders whose name and address a module still needs",
    |(), _| true,
);

#[derive(Default)]
pub(crate) struct Finders(Vec<FindNeeded>);

/// The name and the address of these orders stay when staff clean old orders. Put the result in the list of
/// [`Module::hooks`](ecomminux_kernel::Module::hooks).
pub fn keep_address_of(function: FindNeeded) -> Hook {
    Hook::adjust(&NEEDED, move |(), mut all: Finders| {
        all.0.push(function);
        Ok(all)
    })
}

fn finders(hooks: &Hooks) -> Result<Vec<FindNeeded>, CommandError> {
    Ok(NEEDED.run(hooks, &(), Finders::default())?.0)
}

async fn needed(
    finders: &[FindNeeded],
    db: &mut PgConnection,
    orders: &[i64],
) -> Result<HashSet<i64>, CommandError> {
    let mut needed = HashSet::new();
    for find in finders {
        needed.extend(find(&mut *db, orders).await?);
    }
    Ok(needed)
}

/// A larger number type would be a text in the answer.
fn count(orders: usize) -> u32 {
    u32::try_from(orders).unwrap_or(u32::MAX)
}

fn check_years(years: u32) -> Result<i32, CommandError> {
    let mut problems = Problems::default();
    let is_valid = (1..=100).contains(&years);
    problems.check(is_valid, "years", "invalid", "Enter 1 to 100 years");
    problems.into_result()?;
    Ok(i32::try_from(years).unwrap_or(i32::MAX))
}

/// Orders that are older than this and not cleaned yet, the oldest ID first: those that can be cleaned, and how many are still needed.
async fn find(
    finders: &[FindNeeded],
    db: &mut PgConnection,
    years: i32,
) -> Result<(Vec<i64>, usize), CommandError> {
    let old = store::old_tracked(&mut *db, years).await?;
    let finished = old.iter().filter(|(_, is_busy)| !is_busy);
    let mut orders: Vec<_> = finished.map(|(id, _)| *id).collect();
    let needed = needed(finders, db, &orders).await?;
    orders.retain(|order| !needed.contains(order));
    let kept = old.len() - orders.len();
    Ok((orders, kept))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct Age {
    /// Only orders that are older than this.
    #[schemars(range(min = 1, max = 100))]
    years: u32,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Preview {
    /// How many orders would be cleaned.
    orders: u32,
    /// Old ones that are still needed: pending, not sent, or without their invoice.
    needed: u32,
    /// So that staff do not promise a customer too much.
    note: &'static str,
}

/// Changes nothing.
pub(crate) async fn preview(read: Read<Age>) -> Result<Preview, CommandError> {
    let years = check_years(read.input.years)?;
    let finders = finders(read.database.hooks())?;
    let mut db = read.database.read().acquire().await?;
    let (orders, needed) = find(&finders, &mut db, years).await?;
    Ok(Preview {
        orders: count(orders.len()),
        needed: count(needed),
        note: "Invoices and credit notes keep the name and the address. Nobody can undo the cleaning",
    })
}

/// Removes the name, the address, the email address and the phone number from the orders of deleted customers that are older than this.
/// It cleans up to 200 at once, so send it again until nothing is left.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CleanOldOrders {
    pub years: u32,
    /// How many staff have seen in the preview, or in `left` of the last answer. If it is another number now, nothing is cleaned.
    pub orders: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub struct CleanedOrders {
    pub cleaned: u32,
    pub left: u32,
}

impl Command for CleanOldOrders {
    const NAME: &'static str = "sales.clean_old_orders";
    const ACCESS: Access = Access::Needs(&CLEAN);
    const LIMIT: Duration = Duration::from_secs(30);
    type Output = CleanedOrders;

    async fn run(&self, tx: &mut Tx) -> Result<CleanedOrders, CommandError> {
        let years = check_years(self.years)?;
        // Whoever cleans at the same moment waits here.
        store::lock_tracked(tx.db()).await?;
        let finders = finders(tx.hooks())?;
        let (mut orders, _) = find(&finders, tx.db(), years).await?;
        let found = count(orders.len());
        if found != self.orders {
            let mut problems = Problems::default();
            let message = format!("There are {found} orders now, so look at the preview again");
            problems.add("orders", "changed", &message);
            return Err(CommandError::Invalid(problems));
        }
        orders.truncate(MOST_AT_ONCE);
        if orders.is_empty() {
            tx.nothing_to_record();
            return Ok(CleanedOrders {
                cleaned: 0,
                left: 0,
            });
        }
        store::lock_all(tx.db(), &orders).await?;
        // Before the lock, a parcel could come back.
        if !needed(&finders, tx.db(), &orders).await?.is_empty() {
            return Err(CommandError::Conflict(
                "somebody is working on one of these orders, so try again",
            ));
        }
        store::clean(tx.db(), &orders).await?;
        for order in &orders {
            tx.record(DELETED_CUSTOMER_ORDER, *order, "cleaned");
        }
        Ok(CleanedOrders {
            cleaned: count(orders.len()),
            left: found - count(orders.len()),
        })
    }
}
