//! What a market offers.

use std::ops::RangeInclusive;

use catalog::api::markets;
use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{EDIT, MARKET};
use crate::later::Later;
use crate::provider::{Providers, providers};
use crate::store::{self, Methods};

/// Replaces the payment methods of a market, in the order for buyers.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetMethods {
    pub market: i64,
    /// The version that the caller read, or `None` if there were no methods.
    pub version: Option<Version>,
    /// Up to 20, each provider once.
    pub methods: Vec<NewMethod>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NewMethod {
    /// The code of a provider in the project.
    pub provider: String,
    /// For buyers. 1 to 100 characters.
    pub name: String,
    /// For buyers after the order, such as the bank account. Up to 1,000 characters. Only if the money comes later, and a transfer needs it.
    pub instructions: Option<String>,
    /// How long a transfer may take. 1 to 90, or 7 without it.
    pub days: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedMethods {
    /// Send it with the next change.
    pub version: Version,
}

const MOST_METHODS: usize = 20;
const LONGEST_NAME: usize = 100;
const LONGEST_INSTRUCTIONS: usize = 1000;
const DAYS: RangeInclusive<i32> = 1..=90;
const USUAL_DAYS: i32 = 7;

fn added_meanwhile() -> CommandError {
    CommandError::Conflict("somebody has set this already, so read it first")
}

/// Checks what only a payment that comes later has, and fills in the days.
fn check_later(
    method: &mut NewMethod,
    later: Option<Later>,
    place: usize,
    problems: &mut Problems,
) {
    let field = format!("methods[{place}].instructions");
    let text = method.instructions.take();
    let text = text.map(|text| text.trim().replace("\r\n", "\n"));
    let text = text.filter(|text| !text.is_empty());
    if let Some(text) = &text {
        let message = "Only for a payment that comes later";
        problems.check(later.is_some(), &field, "not_used", message);
        let is_valid = text.chars().count() <= LONGEST_INSTRUCTIONS
            && !text.contains(|c: char| c.is_control() && c != '\n');
        let message = "Enter up to 1,000 characters";
        problems.check(is_valid, &field, "invalid", message);
    } else if later == Some(Later::Transfer) {
        let message = "Enter the bank account, or nobody can pay";
        problems.add(field, "required", message);
    }
    method.instructions = text;
    let field = format!("methods[{place}].days");
    if later == Some(Later::Transfer) {
        let days = *method.days.get_or_insert(USUAL_DAYS);
        let message = "Enter 1 to 90";
        problems.check(DAYS.contains(&days), &field, "out_of_range", message);
    } else {
        let message = "Only for a bank transfer";
        problems.check(method.days.is_none(), &field, "not_used", message);
    }
}

impl SetMethods {
    /// `old` are the providers that the market has now. They can stay without their module, because staff could otherwise not
    /// change the other methods.
    fn check(&self, known: &Providers, old: &Methods) -> Result<Methods, CommandError> {
        let mut problems = Problems::default();
        if self.methods.len() > MOST_METHODS {
            problems.add("methods", "too_many", "Send up to 20 methods");
            return Err(CommandError::Invalid(problems));
        }
        let mut methods = Methods::new();
        for (place, new) in self.methods.iter().enumerate() {
            let field = format!("methods[{place}].provider");
            let is_old = old.iter().any(|one| one.provider == new.provider);
            if !is_old && known.find(&new.provider).is_none() {
                problems.add(field, "unknown", "The shop does not have this provider");
            } else if methods.iter().any(|one| one.provider == new.provider) {
                problems.add(field, "repeated", "Name each provider once");
            }
            let name = new.name.trim();
            let is_valid = (1..=LONGEST_NAME).contains(&name.chars().count())
                && !name.contains(char::is_control);
            let field = format!("methods[{place}].name");
            let message = "Enter 1 to 100 characters";
            problems.check(is_valid, &field, "invalid", message);
            let mut method = NewMethod {
                name: name.to_owned(),
                ..new.clone()
            };
            // Without its module, nobody knows what the provider needs.
            if let Some(provider) = known.find(&new.provider) {
                check_later(&mut method, provider.later(), place, &mut problems);
            }
            methods.push(method);
        }
        problems.into_result()?;
        Ok(methods)
    }
}

impl Command for SetMethods {
    const NAME: &'static str = "payment.set_methods";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedMethods;

    async fn run(&self, tx: &mut Tx) -> Result<SavedMethods, CommandError> {
        let all = markets(tx.db()).await?;
        if !all.iter().any(|market| market.id == self.market) {
            let mut problems = Problems::default();
            problems.add("market", "unknown", "This market does not exist");
            return Err(CommandError::Invalid(problems));
        }
        let known = providers(tx.hooks())?;
        let Some((version, old)) = store::lock_market(tx.db(), self.market).await? else {
            if self.version.is_some() {
                return Err(CommandError::NotFound("payment methods"));
            }
            let methods = self.check(&known, &Methods::new())?;
            let added = store::add_market(tx.db(), self.market, &methods).await?;
            let version = added.ok_or_else(added_meanwhile)?;
            tx.record(MARKET, self.market, "created");
            return Ok(SavedMethods { version });
        };
        let next = self.version.ok_or_else(added_meanwhile)?.check(version)?;
        let methods = self.check(&known, &old)?;
        if methods == old {
            tx.nothing_to_record();
            return Ok(SavedMethods { version });
        }
        store::save_market(tx.db(), self.market, next, &methods).await?;
        tx.record(MARKET, self.market, "edited");
        Ok(SavedMethods { version: next })
    }
}
