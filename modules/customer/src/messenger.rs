//! How messages reach a customer.

use std::fmt;
use std::pin::Pin;

use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::service::Service;

pub type Sending<'a> = Pin<Box<dyn Future<Output = Result<(), CommandError>> + Send + 'a>>;

/// Sends messages to customers, for example by email. It is used only in jobs, so it may ask another company. After an error, it is
/// asked again later. If the company does not answer, the error is
/// [`Temporary::Outside`](ecomminux_kernel::command::Temporary::Outside).
pub trait Messenger: Send + Sync {
    /// Sends a link with which a customer can choose a new password. The code in it works once and for an hour.
    fn reset_password<'a>(
        &'a self,
        database: &'a Database,
        message: &'a ResetMessage,
    ) -> Sending<'a>;

    /// Sends a link to a new email address, with which the customer shows that it is theirs. The code in it works once and for an hour.
    fn confirm_email<'a>(
        &'a self,
        database: &'a Database,
        message: &'a ConfirmMessage,
    ) -> Sending<'a>;

    /// Tells the old address that somebody with the password wants another one. If it was not the customer, a new password stops it.
    fn warn_old_email<'a>(
        &'a self,
        database: &'a Database,
        message: &'a WarnMessage,
    ) -> Sending<'a>;
}

pub const MESSENGER: Service<dyn Messenger> =
    Service::new("customer.messenger", "Sends messages to customers");

/// What is in the message. Do not write any of it to a log.
#[non_exhaustive]
pub struct ResetMessage {
    pub email: String,
    pub name: String,
    /// The channel in which the customer has asked. It says which website, and which language.
    pub channel: i64,
    /// For `PUT /v1/customer/password`. Whoever has it can take the account.
    pub code: String,
}

impl ResetMessage {
    pub(crate) fn new(to: (String, String), channel: i64, code: String) -> Self {
        let (email, name) = to;
        Self {
            email,
            name,
            channel,
            code,
        }
    }
}

/// What is in the message to a new address. Do not write any of it to a log.
#[non_exhaustive]
pub struct ConfirmMessage {
    /// The new one. Perhaps it belongs to a stranger, so the message must not say anything about the customer.
    pub email: String,
    pub channel: i64,
    /// For `PUT /v1/customer/me/email`, while the customer is signed in.
    pub code: String,
}

/// What is in the warning to the old address. Do not write any of it to a log.
#[non_exhaustive]
pub struct WarnMessage {
    pub email: String,
    pub channel: i64,
}

impl fmt::Debug for ConfirmMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ConfirmMessage(hidden)")
    }
}

impl fmt::Debug for WarnMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WarnMessage(hidden)")
    }
}

impl fmt::Debug for ResetMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ResetMessage(hidden)")
    }
}

/// A shop without a module for messages. The error is in the log and in the list of jobs, so that the operator sees it.
pub(crate) struct Nobody;

impl Nobody {
    fn fails<'a>() -> Sending<'a> {
        let error = "no module replaces the service customer.messenger, so nothing was sent";
        Box::pin(async move { Err(CommandError::internal(error)) })
    }
}

impl Messenger for Nobody {
    fn reset_password<'a>(&'a self, _: &'a Database, _: &'a ResetMessage) -> Sending<'a> {
        Self::fails()
    }
    fn confirm_email<'a>(&'a self, _: &'a Database, _: &'a ConfirmMessage) -> Sending<'a> {
        Self::fails()
    }
    fn warn_old_email<'a>(&'a self, _: &'a Database, _: &'a WarnMessage) -> Sending<'a> {
        Self::fails()
    }
}
