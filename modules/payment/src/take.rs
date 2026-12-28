//! Takes held money before the goods leave.

use std::time::{Duration, Instant};

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::money::Amount;

use crate::api::{CAPTURE, move_state};
use crate::moves::{MoveKind, MoveState, Step, Sums, add, ask_once, lock};
use crate::store::{NewMove, State};

const CALLER: Caller = Caller::system("payment_take");

/// Somebody else may ask the provider at this moment. This waits for them for so long.
const WITHIN: Duration = Duration::from_secs(20);
const PAUSE: Duration = Duration::from_millis(200);

/// Starts a capture of everything that is held.
struct StartCapture {
    payment: i64,
}

impl Command for StartCapture {
    const NAME: &'static str = "payment.start_capture";
    const ACCESS: Access = Access::Needs(&CAPTURE);
    /// The capture that is open now, if there is one.
    type Output = Option<i64>;

    async fn run(&self, tx: &mut Tx) -> Result<Option<i64>, CommandError> {
        tx.nothing_to_record();
        let (known, moves) = lock(tx, self.payment).await?;
        let open = moves
            .iter()
            .find(|one| one.kind == MoveKind::Capture && !one.state.is_final());
        if let Some(open) = open {
            return Ok(Some(open.id));
        }
        let held = Sums::new(&known, &moves).held;
        if held == 0 || known.payment.cancelled_at.is_some() {
            return Ok(None);
        }
        let capture = NewMove {
            payment: self.payment,
            kind: MoveKind::Capture,
            amount: Amount::from_minor(held, known.payment.amount.currency()),
            state: MoveState::New,
            reference: None,
            note: None,
        };
        Ok(Some(add(tx, &capture).await?.id))
    }
}

pub(crate) async fn take(database: &Database, payment: i64) -> Result<(), CommandError> {
    let start = StartCapture { payment };
    let Some(id) = database.execute(&CALLER, &start).await? else {
        return Ok(());
    };
    let begin = Instant::now();
    loop {
        // Without an answer, the job goes on asking.
        if ask_once(database, id).await? != Step::Busy || begin.elapsed() > WITHIN {
            return Ok(());
        }
        tokio::time::sleep(PAUSE).await;
        if move_state(database, id).await?.is_final() {
            return Ok(());
        }
    }
}

pub(crate) async fn has_money(tx: &mut Tx, payment: i64) -> Result<bool, CommandError> {
    let (known, moves) = lock(tx, payment).await?;
    let is_wanted = known.payment.cancelled_at.is_none();
    let is_there = Sums::new(&known, &moves).taken > 0;
    Ok(is_wanted && (is_there || known.payment.state == State::ToCollect))
}
