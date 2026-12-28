//! The orders that still have something to send.

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::change::{Change, Follow};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use inventory::api::reserved_stock;
use sales::api::{ORDER, State, confirmed_orders, lock_order};

use crate::store;

const CALLER: Caller = Caller::system("open_orders");

const PAGE: i64 = 500;

/// Remembers whether a locked order has something to send.
pub(crate) async fn look_at(
    tx: &mut Tx,
    order: i64,
    is_confirmed: bool,
) -> Result<(), CommandError> {
    let is_open = is_confirmed && !reserved_stock(tx.db(), order).await?.is_empty();
    store::set_open(tx.db(), order, is_open).await
}

pub(crate) struct FollowOrders;

impl Follow for FollowOrders {
    const NAME: &'static str = "fulfilment.orders";
    const KINDS: &'static [&'static str] = &[ORDER];
    type Update = LookAtOrders;

    fn update(changes: &[Change]) -> LookAtOrders {
        let changed = changes.iter().filter(|change| change.action != "created");
        LookAtOrders::new(changed.map(|change| change.record_id).collect())
    }

    async fn build(database: &Database) -> Result<(), CommandError> {
        let mut after = 0;
        loop {
            let orders = confirmed_orders(database, after, PAGE).await?;
            let Some(last) = orders.last() else {
                return Ok(());
            };
            after = *last;
            database
                .execute(&CALLER, &LookAtOrders::new(orders))
                .await?;
        }
    }
}

pub(crate) struct LookAtOrders {
    /// Sorted, so that nobody waits for each other.
    orders: Vec<i64>,
}

impl LookAtOrders {
    fn new(mut orders: Vec<i64>) -> Self {
        orders.sort_unstable();
        orders.dedup();
        Self { orders }
    }
}

impl Command for LookAtOrders {
    const NAME: &'static str = "fulfilment.look_at_orders";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        for order in &self.orders {
            // Without the lock, an order that is sent at this moment could stay in the list.
            let state = lock_order(tx, *order).await?.state;
            look_at(tx, *order, state == State::Confirmed).await?;
        }
        Ok(())
    }
}
