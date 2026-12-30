//! Orders whose payment has no result for a long time. The shop keeps looking at them, and staff can see them.

use std::collections::HashMap;
use std::time::Duration;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::change::{Change, Follow};
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Temporary, Tx};
use ecomminux_kernel::job::{Job, Work};
use payment::api::{Payment, payments};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{EDIT, ORDER};
use crate::finish::{FinishOrder, PaidOrder, ask};
use crate::queries::NoInput;
use crate::store::{self, OrderSummary, State};

const CALLER: Caller = Caller::system("recover_orders");

/// Most orders are finished long before. The list for staff has the same limit.
const STUCK_AFTER: Duration = Duration::from_secs(60 * 60);

/// Gives each new order a job that looks at it later.
pub(crate) struct FollowOrders;

impl Follow for FollowOrders {
    const NAME: &'static str = "sales.open";
    const KINDS: &'static [&'static str] = &[ORDER];
    type Update = Watch;

    fn update(changes: &[Change]) -> Watch {
        let new = changes.iter().filter(|change| change.action == "created");
        Watch {
            orders: new.map(|change| change.record_id).collect(),
            pause: STUCK_AFTER,
        }
    }

    /// Orders from before may be old, so nobody waits for them.
    async fn build(database: &Database) -> Result<(), CommandError> {
        let mut after = 0;
        loop {
            let orders = store::open(database.read(), after).await?;
            let Some(last) = orders.last() else {
                return Ok(());
            };
            after = *last;
            let pause = Duration::ZERO;
            database.execute(&CALLER, &Watch { orders, pause }).await?;
        }
    }
}

pub(crate) struct Watch {
    orders: Vec<i64>,
    pause: Duration,
}

impl Command for Watch {
    const NAME: &'static str = "sales.watch";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        for (order, wait) in store::open_of(tx.db(), &self.orders).await? {
            // Nothing happens before the end of the time for a transfer.
            let pause = self.pause + wait;
            tx.add_job_after(&WatchJob { order }, pause).await?;
        }
        Ok(())
    }
}

/// It does not need the other jobs of the order, because they may be given up or gone.
#[derive(Serialize, Deserialize)]
pub(crate) struct WatchJob {
    order: i64,
}

impl Job for WatchJob {
    const NAME: &'static str = "sales.watch";

    /// About 40 days, because the pauses grow to an hour.
    const ATTEMPTS: u32 = 1000;

    /// Most of them only wait for a provider.
    const AT_ONCE: u32 = 16;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let order = self.order;
        let (state, payment) = store::state_of(work.database().read(), order).await?;
        if state != State::Pending {
            return Ok(());
        }
        let finish = ask(work.database(), order, payment).await?;
        let state = work.database().execute(&CALLER, &finish).await?.state;
        if state != State::Pending {
            return Ok(());
        }
        if work.is_last_attempt() {
            tracing::error!(
                order,
                "an order has no result of its payment, and the shop stops looking"
            );
        }
        Err(CommandError::Temporary(Temporary::Outside))
    }
}

/// Asks for the payment of any order, and finishes the order if there is a result.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RecoverOrder {
    pub order: i64,
}

/// [`FinishOrder`] for staff.
pub struct RecoverNow(FinishOrder);

impl Prepare for RecoverOrder {
    type Command = RecoverNow;

    async fn prepare(&self, database: &Database, _: &Caller) -> Result<RecoverNow, CommandError> {
        let (_, payment) = store::state_of(database.read(), self.order).await?;
        Ok(RecoverNow(ask(database, self.order, payment).await?))
    }
}

impl Command for RecoverNow {
    const NAME: &'static str = "sales.recover";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = PaidOrder;

    async fn run(&self, tx: &mut Tx) -> Result<PaidOrder, CommandError> {
        tx.run(&self.0).await
    }
}

/// A pending order that is older than an hour. For a transfer, the hour begins at the end of its time.
#[derive(Serialize, JsonSchema)]
pub(crate) struct StuckOrder {
    #[serde(flatten)]
    order: OrderSummary,
    /// `None` if it is gone.
    payment_now: Option<Payment>,
}

pub(crate) async fn list_stuck(
    read: Read<NoInput>,
    page: PageRequest,
) -> Result<Page<StuckOrder>, CommandError> {
    let (after, limit) = (page.after()?, page.one_more());
    let orders = store::stuck(read.database.read(), STUCK_AFTER, after, limit).await?;
    let ids: Vec<_> = orders.iter().filter_map(|order| order.payment).collect();
    let known = payments(&read.database, &ids).await?.into_iter();
    let mut known: HashMap<_, _> = known.map(|payment| (payment.id, payment)).collect();
    let found = orders.into_iter().map(|order| {
        let payment_now = order.payment.and_then(|id| known.remove(&id));
        StuckOrder { order, payment_now }
    });
    Ok(Page::new(found.collect(), &page, |stuck| stuck.order.id))
}
