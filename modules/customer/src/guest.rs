//! What other modules do when a guest signs in.

use std::pin::Pin;

use ecomminux_kernel::command::{CommandError, Tx};
use ecomminux_kernel::hook::{AdjustPlace, Hook};

/// A guest who is a customer from now on.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct GuestSignedIn {
    pub customer: i64,
    /// The caller until now as text, as modules save it for an owner.
    pub guest: String,
    /// The same for the customer.
    pub owner: String,
}

pub type Moving<'a> = Pin<Box<dyn Future<Output = Result<(), CommandError>> + Send + 'a>>;

/// Moves what belongs to the guest, in the transaction of the sign-in. After an error, nobody can sign in. So never fail because of
/// what the guest has done.
pub type Move = for<'a> fn(&'a mut Tx, &'a GuestSignedIn) -> Moving<'a>;

/// Is private, so that [`when_guest_signs_in`] is the only way in.
pub(crate) const MOVES: AdjustPlace<(), Moves> = AdjustPlace::new(
    "customer.guest_signs_in",
    "Moves what belongs to a guest who signs in or registers",
    |(), _| true,
);

#[derive(Default)]
pub(crate) struct Moves(Vec<Move>);

/// Runs a function when a guest signs in, registers or chooses a new password. Put the result in the list of
/// [`Module::hooks`](ecomminux_kernel::Module::hooks).
pub fn when_guest_signs_in(function: Move) -> Hook {
    Hook::adjust(&MOVES, move |(), mut all: Moves| {
        all.0.push(function);
        Ok(all)
    })
}

/// Only for a guest. Somebody who was signed in already keeps what they have.
pub(crate) async fn move_all(tx: &mut Tx, customer: i64) -> Result<(), CommandError> {
    if !tx.caller().is_visitor() {
        return Ok(());
    }
    let signed_in = GuestSignedIn {
        customer,
        guest: tx.caller().to_string(),
        owner: format!("customer {customer}"),
    };
    let moves = MOVES.run(tx.hooks(), &(), Moves::default())?;
    for function in moves.0 {
        function(tx, &signed_in).await?;
    }
    Ok(())
}
