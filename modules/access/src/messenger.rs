//! How messages reach the staff.

use std::fmt;

use ecomminux_kernel::access::Answering;
use ecomminux_kernel::command::{CommandError, Database};
use ecomminux_kernel::service::Service;

/// Sends messages to staff, for example by email. It is used only in jobs, so it may ask another company. After an error, it is
/// asked again later.
pub trait StaffMessenger: Send + Sync {
    /// Sends a link with which a staff member can choose a password.
    fn send<'a>(&'a self, database: &'a Database, message: &'a StaffMessage) -> Answering<'a, ()>;
}

pub const MESSENGER: Service<dyn StaffMessenger> =
    Service::new("access.messenger", "Sends messages to staff");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StaffMessageKind {
    /// For somebody new. The code works for 3 days.
    Invitation,
    /// They have forgotten the password. The code works for an hour.
    Reset,
}

/// Do not write the address or the code to a log.
#[non_exhaustive]
pub struct StaffMessage {
    pub kind: StaffMessageKind,
    pub email: String,
    pub name: String,
    /// For `PUT /v1/admin/access/password`. Whoever has it can take the account.
    pub code: String,
}

impl StaffMessage {
    pub(crate) fn new(
        kind: StaffMessageKind,
        (email, name): (String, String),
        code: String,
    ) -> Self {
        Self {
            kind,
            email,
            name,
            code,
        }
    }
}

impl fmt::Debug for StaffMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "StaffMessage({:?}, hidden)", self.kind)
    }
}

/// A shop without a module for messages. The error is in the log and in the list of jobs, so that the operator sees it.
pub(crate) struct Nobody;

impl StaffMessenger for Nobody {
    fn send<'a>(&'a self, _: &'a Database, _: &'a StaffMessage) -> Answering<'a, ()> {
        let error = "no module replaces the service access.messenger, so nothing was sent";
        Box::pin(async move { Err(CommandError::internal(error)) })
    }
}
