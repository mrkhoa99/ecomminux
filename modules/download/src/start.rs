//! A buyer downloads a file. Starting is counted, and reading is not, so that a broken download can go on.

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::{LocalTime, Read, Time};
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Tx};
use ecomminux_kernel::file::File;
use payment::api::{State as Paid, has_money, payment, refunds, take};
use sales::api::{Order, State, lock_order, order as sales_order, own_order};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{EDIT, RENEW, RENEWAL, START};
use crate::store::{self, OrderFile};

const NO_FILE: CommandError = CommandError::NotFound("file");
const NOT_CONFIRMED: CommandError =
    CommandError::Conflict("only the files of a confirmed order can be downloaded");
const NOT_PAID: CommandError =
    CommandError::Conflict("the shop does not have the money of this order yet");

/// Starts the download of a file of an own order, or goes on with one that is still open. Only a new one counts.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct StartDownload {
    /// For people, such as `K7M-2QX-94T`.
    pub number: String,
    pub file: i64,
}

/// A download whose money was asked for. It comes only from [`StartDownload`].
pub struct SaveDownload {
    order: Order,
    file: File,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartedDownload {
    /// Such as `/files/3f0c...`. Only this buyer can read it.
    pub address: String,
    pub name: String,
    /// In bytes.
    pub size: i64,
    /// Until then, the buyer can read it again, or go on after a broken connection.
    pub open_until: Time,
    /// In the time zone of the order.
    pub open_until_local: LocalTime,
}

/// The file, if the buyer may download it.
fn allowed(files: Vec<OrderFile>, id: i64) -> Result<OrderFile, CommandError> {
    let found = files.into_iter().find(|one| one.file == id);
    let file = found.ok_or(NO_FILE)?;
    if file.open_until.is_some() {
        return Ok(file);
    }
    if file.is_over {
        return Err(CommandError::Conflict(
            "the time to download this file is over",
        ));
    }
    if file.left() == Some(0) {
        return Err(CommandError::Conflict(
            "this file was downloaded as often as allowed",
        ));
    }
    Ok(file)
}

impl Prepare for StartDownload {
    type Command = SaveDownload;

    /// Finds mistakes before it takes any money.
    async fn prepare(
        &self,
        database: &Database,
        caller: &Caller,
    ) -> Result<SaveDownload, CommandError> {
        let order = own_order(database, caller, &self.number).await?;
        if order.summary.state != State::Confirmed {
            return Err(NOT_CONFIRMED);
        }
        let files = store::of_order(&mut *database.read().acquire().await?, &order).await?;
        allowed(files, self.file)?;
        let file = database.files(&[self.file]).await?.pop();
        let file = file.ok_or(NO_FILE)?;
        if let Some(id) = order.summary.payment {
            // Goods can leave now, but nobody has paid for a file. Received money never goes back to this state.
            if payment(database, id).await?.state == Paid::ToCollect {
                return Err(NOT_PAID);
            }
            take(database, id).await?;
        }
        Ok(SaveDownload { order, file })
    }
}

/// Is there money, and is not all of it given back?
async fn is_paid(tx: &mut Tx, order: &Order, id: i64) -> Result<bool, CommandError> {
    if !has_money(tx, id).await? {
        return Ok(false);
    }
    let back = refunds(tx.db(), id).await?;
    let back: i64 = back.iter().map(|one| one.amount.minor()).sum();
    Ok(back < order.summary.total.minor())
}

impl Command for SaveDownload {
    const NAME: &'static str = "download.start";
    const ACCESS: Access = Access::Public;
    type Output = StartedDownload;

    async fn run(&self, tx: &mut Tx) -> Result<StartedDownload, CommandError> {
        let id = self.order.summary.id;
        // All downloads of an order wait here, so none is counted wrongly. Cancelling needs the same lock.
        let locked = lock_order(tx, id).await?;
        if locked.state != State::Confirmed {
            return Err(NOT_CONFIRMED);
        }
        if let Some(payment) = locked.payment
            && !is_paid(tx, &self.order, payment).await?
        {
            return Err(NOT_PAID);
        }
        let file = &self.file;
        let found = allowed(store::of_order(tx.db(), &self.order).await?, file.id)?;
        let open_until = match found.open_until {
            Some(until) => {
                tx.nothing_to_record();
                until
            }
            None => {
                let owner = tx.caller().to_string();
                let (start, until) = store::add_start(tx.db(), id, file.id, &owner).await?;
                tx.record(START, start, "started");
                until
            }
        };
        Ok(StartedDownload {
            address: file.address.clone(),
            name: file.name.clone(),
            size: file.size,
            open_until,
            open_until_local: open_until.local(&self.order.summary.time_zone),
        })
    }
}

/// Is asked for each part of a file. It does not count anything.
pub(crate) async fn may_read(read: Read<i64>) -> Result<bool, CommandError> {
    let owner = read.caller.to_string();
    for order in store::open_orders(read.database.read(), read.input, &owner).await? {
        if sales_order(&read.database, order).await?.summary.state == State::Confirmed {
            return Ok(true);
        }
    }
    read.database.check(&read.caller, &EDIT).await?;
    Ok(true)
}

/// The limits of an order begin again now, for all its files.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RenewDownloads {
    pub order: i64,
}

impl Command for RenewDownloads {
    const NAME: &'static str = "download.renew";
    const ACCESS: Access = Access::Needs(&RENEW);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        if lock_order(tx, self.order).await?.state != State::Confirmed {
            return Err(NOT_CONFIRMED);
        }
        store::renew(tx.db(), self.order).await?;
        tx.record(RENEWAL, self.order, "renewed");
        Ok(())
    }
}
