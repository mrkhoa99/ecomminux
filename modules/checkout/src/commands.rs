//! What buyers choose for their cart.

use catalog::api::{ChannelCode, markets, open_market};
use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx};
use promotion::api::read_codes;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use shipping::api::{is_method_code, is_postcode};

use crate::api::CHOICE;
use crate::store::{self, Choice};

/// Says where the goods go. It replaces the country and the postcode together.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetAddress {
    pub channel: ChannelCode,
    /// Such as `FR`. It must be one of the market.
    pub country: String,
    /// Up to 12 letters and digits, with spaces and hyphens. Not every country has them.
    pub postcode: Option<String>,
}

/// Chooses a shipping method. Whether it fits is checked at each look, because that can change at any time.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetShippingMethod {
    pub channel: ChannelCode,
    /// The code of the method. `None` takes the choice back.
    pub method: Option<String>,
}

/// Replaces the coupon codes. Whether they count is checked at each look.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetCodes {
    pub channel: ChannelCode,
    /// Up to 10, each once. Large and small letters are the same.
    pub codes: Vec<String>,
}

/// Deletes everything that the caller has chosen in a channel, for example after an order. The cart stays.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ForgetChoices {
    pub channel: ChannelCode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangedChoice {
    /// `false` if it was so before.
    pub changed: bool,
}

/// Changes the choices of the caller, and leaves alone what `edit` does not touch.
async fn change(
    tx: &mut Tx,
    channel: i64,
    edit: impl Fn(&mut Choice),
) -> Result<ChangedChoice, CommandError> {
    let owner = tx.caller().to_string();
    let edited = |old: &Choice| {
        let mut new = old.clone();
        edit(&mut new);
        Some(new).filter(|new| new != old)
    };
    let old = match store::lock(tx.db(), &owner, channel).await? {
        Some(old) => old,
        // To choose nothing needs no row.
        None if edited(&Choice::default()).is_none() => {
            tx.nothing_to_record();
            return Ok(ChangedChoice { changed: false });
        }
        None => {
            for old in store::delete_old(tx.db()).await? {
                tx.record(CHOICE, old, "deleted");
            }
            store::add_or_lock(tx.db(), &owner, channel).await?
        }
    };
    let Some(new) = edited(&old.choice) else {
        tx.nothing_to_record();
        return Ok(ChangedChoice { changed: false });
    };
    store::save(tx.db(), old.id, &new).await?;
    tx.record(CHOICE, old.id, "changed");
    Ok(ChangedChoice { changed: true })
}

impl Command for SetAddress {
    const NAME: &'static str = "checkout.set_address";
    const ACCESS: Access = Access::Public;
    type Output = ChangedChoice;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedChoice, CommandError> {
        let open = open_market(tx.db(), &self.channel).await?;
        let all = markets(tx.db()).await?;
        let market = all.iter().find(|known| known.id == open.id);
        let mut problems = Problems::default();
        let is_known = market.is_some_and(|market| market.countries.contains(&self.country));
        let message = "This shop does not sell to this country";
        problems.check(is_known, "country", "unknown", message);
        let postcode = self.postcode.as_deref().map(str::trim);
        let postcode = postcode.filter(|text| !text.is_empty());
        let message = "Enter up to 12 letters and digits";
        let is_valid = postcode.is_none_or(is_postcode);
        problems.check(is_valid, "postcode", "invalid", message);
        problems.into_result()?;
        change(tx, open.channel, |choice| {
            choice.country = Some(self.country.clone());
            choice.postcode = postcode.map(str::to_owned);
        })
        .await
    }
}

impl Command for SetShippingMethod {
    const NAME: &'static str = "checkout.set_shipping_method";
    const ACCESS: Access = Access::Public;
    type Output = ChangedChoice;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedChoice, CommandError> {
        let open = open_market(tx.db(), &self.channel).await?;
        let mut problems = Problems::default();
        let is_valid = self.method.as_deref().is_none_or(is_method_code);
        let message = "Enter the code of a shipping method";
        problems.check(is_valid, "method", "invalid", message);
        problems.into_result()?;
        change(tx, open.channel, |choice| {
            choice.method.clone_from(&self.method);
        })
        .await
    }
}

impl Command for SetCodes {
    const NAME: &'static str = "checkout.set_codes";
    const ACCESS: Access = Access::Public;
    type Output = ChangedChoice;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedChoice, CommandError> {
        let open = open_market(tx.db(), &self.channel).await?;
        let codes: Vec<_> = self.codes.iter().map(String::as_str).collect();
        let codes = read_codes(&codes)?;
        change(tx, open.channel, |choice| choice.codes.clone_from(&codes)).await
    }
}

impl Command for ForgetChoices {
    const NAME: &'static str = "checkout.forget_choices";
    const ACCESS: Access = Access::Public;
    type Output = ChangedChoice;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedChoice, CommandError> {
        let open = open_market(tx.db(), &self.channel).await?;
        let owner = tx.caller().to_string();
        let old = store::lock(tx.db(), &owner, open.channel).await?;
        let Some(old) = old else {
            tx.nothing_to_record();
            return Ok(ChangedChoice { changed: false });
        };
        store::delete(tx.db(), old.id).await?;
        tx.record(CHOICE, old.id, "deleted");
        Ok(ChangedChoice { changed: true })
    }
}
