//! Who may do what. Each command names the permission it needs, and each request names its
//! [`Caller`]. The platform compares them before the command runs. A module knows staff, apps and agents, see
//! [`Gatekeeper`], and one knows which customers are signed in, see [`Sessions`].

mod caller;
mod check;
mod gatekeeper;
mod session;

pub use caller::Caller;
pub(crate) use check::{Guards, check};
pub use gatekeeper::{Answering, Decision, Gatekeeper, KeyKind, KeyOwner, Question};
pub use session::{SESSION_START, SessionOwner, Sessions};

/// For commands that only the platform itself runs, such as the removal of old records.
pub const MAINTAIN: Permission =
    Permission::new("kernel.maintain", "Remove old records of the platform");

pub(crate) const KERNEL_PERMISSIONS: &[Permission] = &[MAINTAIN];

/// A named right, such as `catalog.edit`. A module lists its permissions in
/// [`Module::permissions`](crate::Module::permissions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Permission {
    name: &'static str,
    description: &'static str,
}

impl Permission {
    /// `name` is `<module>.<right>`, in lowercase letters, digits and underscores. `description` is a
    /// short text for the shop owner.
    pub const fn new(name: &'static str, description: &'static str) -> Self {
        Self { name, description }
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }

    pub const fn description(&self) -> &'static str {
        self.description
    }
}

/// What a caller needs to run a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Needs(&'static Permission),
    /// Anyone may run it, also a visitor who has not signed in.
    Public,
}
