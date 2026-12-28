//! What a guest who signs in has chosen.

use customer::api::{GuestSignedIn, Moving};
use ecomminux_kernel::command::{CommandError, Tx};

use crate::api::CHOICE;
use crate::store::{self, Choice};

pub(crate) fn join<'a>(tx: &'a mut Tx, signed_in: &'a GuestSignedIn) -> Moving<'a> {
    Box::pin(join_all(tx, signed_in))
}

async fn join_all(tx: &mut Tx, signed_in: &GuestSignedIn) -> Result<(), CommandError> {
    for (channel, guest) in store::lock_all(tx.db(), &signed_in.guest).await? {
        let own = store::add_or_lock(tx.db(), &signed_in.owner, channel).await?;
        let new = own.choice.clone().with(guest.choice);
        if new != own.choice {
            store::save(tx.db(), own.id, &new).await?;
            tx.record(CHOICE, own.id, "changed");
        }
        store::delete(tx.db(), guest.id).await?;
        tx.record(CHOICE, guest.id, "deleted");
    }
    Ok(())
}

impl Choice {
    /// The guest has chosen later. The country and the postcode belong together.
    fn with(mut self, guest: Self) -> Self {
        if guest.country.is_some() {
            (self.country, self.postcode) = (guest.country, guest.postcode);
        }
        if guest.method.is_some() {
            self.method = guest.method;
        }
        if !guest.codes.is_empty() {
            self.codes = guest.codes;
        }
        self
    }
}
