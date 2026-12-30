//! Staff see at once whether the settings work.

use catalog::api::{ChannelCode, open_market};
use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Problems, Tx};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::SEND_TRIAL;
use crate::send::{Failure, To, places, send_message};

/// Sends the email for a new password to the sender, with a link that does not work. Nobody can choose another address, so it cannot
/// be used to write to strangers.
#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct SendTrial {
    /// With the settings of this channel. `None` for those of the whole shop.
    channel: Option<ChannelCode>,
}

impl Prepare for SendTrial {
    type Command = TrialSent;

    async fn prepare(&self, database: &Database, _: &Caller) -> Result<TrialSent, CommandError> {
        let places = match &self.channel {
            Some(channel) => places(open_market(database.read(), channel).await?),
            None => Vec::new(),
        };
        match send_message(database, &places, To::Trial).await {
            Ok(()) => Ok(TrialSent),
            Err(Failure::Other(error)) => Err(error),
            Err(failure) => {
                let (field, code) = match failure {
                    Failure::NotSet(name) => (name, "required"),
                    _ => ("email.server", "failed"),
                };
                let mut problems = Problems::default();
                problems.add(field, code, failure.text());
                Err(CommandError::Invalid(problems))
            }
        }
    }
}

/// Only for the audit record.
pub(crate) struct TrialSent;

impl Command for TrialSent {
    const NAME: &'static str = "email.send_trial";
    const ACCESS: Access = Access::Needs(&SEND_TRIAL);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        Ok(())
    }
}
