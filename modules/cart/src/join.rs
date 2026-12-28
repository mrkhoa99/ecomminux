//! The cart of a guest who signs in.

use customer::api::{GuestSignedIn, Moving};
use ecomminux_kernel::command::{CommandError, Tx};

use crate::api::CART;
use crate::commands::MOST_LINES;
use crate::store;

pub(crate) fn join<'a>(tx: &'a mut Tx, signed_in: &'a GuestSignedIn) -> Moving<'a> {
    Box::pin(join_all(tx, signed_in))
}

async fn join_all(tx: &mut Tx, signed_in: &GuestSignedIn) -> Result<(), CommandError> {
    for (guest, channel) in store::lock_all(tx.db(), &signed_in.guest).await? {
        let lines = store::lines(tx.db(), guest).await?;
        if lines.is_empty() {
            continue;
        }
        let (cart, _) = store::lock_or_add(tx.db(), &signed_in.owner, channel).await?;
        let own = store::lines(tx.db(), cart).await?;
        let mut room = MOST_LINES.saturating_sub(own.len());
        let (mut is_changed, mut moved) = (false, Vec::new());
        for line in &lines {
            let before = own.iter().find(|own| own.variant == line.variant);
            match before {
                Some(own) if own.quantity >= line.quantity => {}
                None if room == 0 => continue,
                _ => {
                    // No rule is asked, because this line was allowed already with as many pieces.
                    store::save_line(tx.db(), cart, *line).await?;
                    is_changed = true;
                    room -= usize::from(before.is_none());
                }
            }
            moved.push(line.variant);
        }
        if is_changed {
            store::touch(tx.db(), cart).await?;
            tx.record(CART, cart, "changed");
        }
        if moved.len() == lines.len() {
            store::delete(tx.db(), guest).await?;
            tx.record(CART, guest, "deleted");
        } else if !moved.is_empty() {
            for variant in moved {
                store::remove_lines(tx.db(), guest, Some(variant)).await?;
            }
            tx.record(CART, guest, "changed");
        }
    }
    Ok(())
}
