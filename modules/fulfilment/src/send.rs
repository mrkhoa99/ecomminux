//! A parcel leaves. Held money is taken first, so that no goods leave without it.

use std::collections::{HashMap, HashSet};

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Problems, Tx};
use inventory::api::{ReservedStock, ShipStock, StockLine, reserved_stock};
use payment::api::{has_money, take};
use sales::api::{State, lock_order, order};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{PARCEL, SEND};
use crate::{open, store};

const LONGEST_TEXT: usize = 200;

const NOT_CONFIRMED: CommandError = CommandError::Conflict("only a confirmed order can be sent");

/// Sends pieces of an order from one location.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SendParcel {
    pub order: i64,
    pub location: i64,
    /// Everything that the order still holds at the location if it is left out.
    pub lines: Option<Vec<StockLine>>,
    /// Who brings it.
    pub carrier: Option<String>,
    /// Its number there.
    pub tracking: Option<String>,
}

/// A parcel whose money was asked for. It comes only from [`SendParcel`].
pub struct SaveParcel(SendParcel);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedParcel {
    pub id: i64,
}

/// A text without spaces around it. An empty one is a mistake.
pub(crate) fn text(field: &str, text: Option<&String>, problems: &mut Problems) -> Option<String> {
    let text = text?.trim().to_owned();
    let is_valid =
        (1..=LONGEST_TEXT).contains(&text.chars().count()) && !text.contains(char::is_control);
    problems.check(is_valid, field, "invalid", "Enter 1 to 200 characters");
    Some(text)
}

impl SendParcel {
    /// The lines of the parcel, if the order holds all of them. The shelf is checked later.
    fn lines(&self, held: &[ReservedStock]) -> Result<Vec<StockLine>, CommandError> {
        let held: HashMap<_, _> = held
            .iter()
            .filter(|one| one.location == self.location)
            .map(|one| (one.variant, one.quantity))
            .collect();
        let mut problems = Problems::default();
        let lines = match &self.lines {
            Some(lines) => lines.clone(),
            None => {
                let all = held.iter().map(|(variant, quantity)| {
                    let quantity = i32::try_from(*quantity);
                    let quantity =
                        quantity.map_err(|_| CommandError::internal("too many pieces"))?;
                    Ok(StockLine {
                        variant: *variant,
                        quantity,
                    })
                });
                let mut all = all.collect::<Result<Vec<_>, CommandError>>()?;
                all.sort_by_key(|line| line.variant);
                let message = "The order holds nothing at this location";
                problems.check(!all.is_empty(), "lines", "nothing_left", message);
                all
            }
        };
        // `ShipStock` finds these too, but only after the money was taken.
        if self.lines.is_some() {
            let message = "Send at least one variant";
            problems.check(!lines.is_empty(), "lines", "required", message);
        }
        let mut named = HashSet::new();
        for (place, line) in lines.iter().enumerate() {
            let field = format!("lines[{place}].variant");
            let is_new = named.insert(line.variant);
            problems.check(is_new, &field, "repeated", "Name each variant once");
            if line.quantity < 1 {
                let field = format!("lines[{place}].quantity");
                problems.add(field, "invalid", "Enter a number above zero");
                continue;
            }
            let held = held.get(&line.variant).copied().unwrap_or(0);
            let message = format!("The order has only {held} here");
            let is_held = i64::from(line.quantity) <= held;
            let field = format!("lines[{place}].quantity");
            problems.check(is_held, &field, "not_reserved", &message);
        }
        text("carrier", self.carrier.as_ref(), &mut problems);
        text("tracking", self.tracking.as_ref(), &mut problems);
        problems.into_result()?;
        Ok(lines)
    }
}

impl Prepare for SendParcel {
    type Command = SaveParcel;

    /// Finds mistakes before it takes any money.
    async fn prepare(&self, database: &Database, _: &Caller) -> Result<SaveParcel, CommandError> {
        let order = order(database, self.order).await?.summary;
        if order.state != State::Confirmed {
            return Err(NOT_CONFIRMED);
        }
        self.lines(&reserved_stock(database.read(), self.order).await?)?;
        if let Some(payment) = order.payment {
            take(database, payment).await?;
        }
        Ok(SaveParcel(self.clone()))
    }
}

impl Command for SaveParcel {
    const NAME: &'static str = "fulfilment.send";
    const ACCESS: Access = Access::Needs(&SEND);
    type Output = SavedParcel;

    async fn run(&self, tx: &mut Tx) -> Result<SavedParcel, CommandError> {
        let new = &self.0;
        // Cancelling needs the same lock, so only one of the two happens.
        let order = lock_order(tx, new.order).await?;
        if order.state != State::Confirmed {
            return Err(NOT_CONFIRMED);
        }
        let held = reserved_stock(tx.db(), new.order).await?;
        let lines = new.lines(&held)?;
        // Stock comes before the payment, as when an order is cancelled.
        let ship = ShipStock {
            order: new.order,
            location: new.location,
            lines,
        };
        tx.run(&ship).await?;
        if let Some(payment) = order.payment
            && !has_money(tx, payment).await?
        {
            let problem = "the shop does not have the money of this order, so look at its payment";
            return Err(CommandError::Conflict(problem));
        }
        let mut problems = Problems::default();
        let carrier = text("carrier", new.carrier.as_ref(), &mut problems);
        let tracking = text("tracking", new.tracking.as_ref(), &mut problems);
        let id = store::add(
            tx.db(),
            (new.order, new.location),
            carrier.as_deref(),
            tracking.as_deref(),
            &ship.lines,
        )
        .await?;
        open::look_at(tx, new.order, true).await?;
        tx.record(PARCEL, id, "sent");
        Ok(SavedParcel { id })
    }
}
