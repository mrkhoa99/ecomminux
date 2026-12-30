//! What buyers do with their cart.

use catalog::api::{ChannelCode, OpenMarket, delivery_kinds, open_market, variants_of_channel};
use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{BEFORE_CHANGE_LINE, CART};
use crate::store::{self, CartLine};

pub(crate) const MOST_LINES: usize = 100;
const MOST_PIECES: i64 = 100_000;

/// Adds pieces to the cart of the caller. A variant that is there already gets more.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddLine {
    pub channel: ChannelCode,
    pub variant: i64,
    /// 1 to 100,000.
    pub quantity: i32,
}

/// Sets the pieces of a line that is in the cart of the caller.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetLine {
    pub channel: ChannelCode,
    pub variant: i64,
    /// 1 to 100,000. To have none, use [`RemoveLine`].
    pub quantity: i32,
}

/// Removes a line from the cart of the caller. A second time does nothing.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RemoveLine {
    pub channel: ChannelCode,
    pub variant: i64,
}

/// Removes all lines from the cart of the caller, for example after an order.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EmptyCart {
    pub channel: ChannelCode,
}

/// What is in the cart after a change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangedCart {
    pub lines: u32,
    /// Of all lines together.
    pub pieces: u32,
}

/// What a rule at [`BEFORE_CHANGE_LINE`] gets.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct LineChange {
    pub cart: i64,
    pub channel: i64,
    pub market: i64,
    pub variant: i64,
    /// All pieces that the line would have.
    pub quantity: i64,
}

fn refuse(field: &str, code: &'static str, message: &str) -> CommandError {
    let mut problems = Problems::default();
    problems.add(field, code, message);
    CommandError::Invalid(problems)
}

fn check_quantity(quantity: i32) -> Result<i64, CommandError> {
    let quantity = i64::from(quantity);
    match (1..=MOST_PIECES).contains(&quantity) {
        true => Ok(quantity),
        false => Err(refuse("quantity", "invalid", "Enter 1 to 100000")),
    }
}

/// Counts what is in the cart now.
fn count(lines: &[CartLine]) -> ChangedCart {
    let number = |number: i64| u32::try_from(number).unwrap_or(u32::MAX);
    ChangedCart {
        lines: u32::try_from(lines.len()).unwrap_or(u32::MAX),
        pieces: number(lines.iter().map(|line| line.quantity).sum()),
    }
}

/// Saves a line of a locked cart, if the shop allows it.
async fn save(
    tx: &mut Tx,
    (cart, open): (i64, OpenMarket),
    mut lines: Vec<CartLine>,
    new: CartLine,
) -> Result<ChangedCart, CommandError> {
    let (variant, channel, market) = (new.variant, open.channel, open.id);
    let old = lines.iter_mut().find(|line| line.variant == variant);
    let before = old.as_ref().map_or(0, |line| line.quantity);
    if before == new.quantity {
        tx.nothing_to_record();
        return Ok(count(&lines));
    }
    match old {
        Some(old) => *old = new,
        None => lines.push(new),
    }
    if new.quantity > before {
        // Otherwise a buyer could not even take out some of them.
        let kinds = delivery_kinds(tx.hooks())?;
        let offered = variants_of_channel(tx.db(), &kinds, channel, &[variant]).await?;
        if offered.is_empty() {
            let message = "This cannot be bought here";
            return Err(refuse("variant", "unknown", message));
        }
        if lines.len() > MOST_LINES {
            let message = "A cart has at most 100 lines";
            return Err(refuse("lines", "too_many", message));
        }
        if new.quantity > MOST_PIECES {
            let message = "A line has at most 100000 pieces";
            return Err(refuse("quantity", "too_large", message));
        }
        let quantity = new.quantity;
        let change = LineChange {
            cart,
            channel,
            market,
            variant,
            quantity,
        };
        BEFORE_CHANGE_LINE.run(tx, &change).await?;
    }
    store::save_line(tx.db(), cart, new).await?;
    store::touch(tx.db(), cart).await?;
    tx.record(CART, cart, "changed");
    Ok(count(&lines))
}

impl Command for AddLine {
    const NAME: &'static str = "cart.add_line";
    const ACCESS: Access = Access::Public;
    type Output = ChangedCart;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedCart, CommandError> {
        let quantity = check_quantity(self.quantity)?;
        let variant = self.variant;
        let open = open_market(tx.db(), &self.channel).await?;
        let owner = tx.caller().to_string();
        let (cart, is_new) = store::lock_or_add(tx.db(), &owner, open.channel).await?;
        if is_new {
            for old in store::delete_old(tx.db()).await? {
                tx.record(CART, old, "deleted");
            }
        }
        let lines = store::lines(tx.db(), cart).await?;
        let before = lines.iter().find(|line| line.variant == variant);
        let quantity = quantity + before.map_or(0, |line| line.quantity);
        let new = CartLine { variant, quantity };
        save(tx, (cart, open), lines, new).await
    }
}

impl Command for SetLine {
    const NAME: &'static str = "cart.set_line";
    const ACCESS: Access = Access::Public;
    type Output = ChangedCart;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedCart, CommandError> {
        let quantity = check_quantity(self.quantity)?;
        let variant = self.variant;
        let open = open_market(tx.db(), &self.channel).await?;
        let own = store::lock_cart(tx, open.channel).await?;
        let own = own.filter(|own| own.lines.iter().any(|line| line.variant == variant));
        let own = own.ok_or(CommandError::NotFound("line"))?;
        let new = CartLine { variant, quantity };
        save(tx, (own.id, open), own.lines, new).await
    }
}

/// Removes one line, or all with `None`.
async fn remove(
    tx: &mut Tx,
    channel: &ChannelCode,
    variant: Option<i64>,
) -> Result<ChangedCart, CommandError> {
    let open = open_market(tx.db(), channel).await?;
    let own = store::lock_cart(tx, open.channel).await?;
    let Some(mut own) = own else {
        tx.nothing_to_record();
        return Ok(ChangedCart::default());
    };
    let before = own.lines.len();
    own.lines
        .retain(|line| variant.is_some_and(|variant| line.variant != variant));
    if own.lines.len() == before {
        tx.nothing_to_record();
        return Ok(count(&own.lines));
    }
    store::remove_lines(tx.db(), own.id, variant).await?;
    store::touch(tx.db(), own.id).await?;
    tx.record(CART, own.id, "changed");
    Ok(count(&own.lines))
}

impl Command for RemoveLine {
    const NAME: &'static str = "cart.remove_line";
    const ACCESS: Access = Access::Public;
    type Output = ChangedCart;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedCart, CommandError> {
        remove(tx, &self.channel, Some(self.variant)).await
    }
}

impl Command for EmptyCart {
    const NAME: &'static str = "cart.empty";
    const ACCESS: Access = Access::Public;
    type Output = ChangedCart;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedCart, CommandError> {
        remove(tx, &self.channel, None).await
    }
}
