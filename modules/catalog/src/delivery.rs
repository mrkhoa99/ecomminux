use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::hook::{AdjustPlace, Hook, Hooks};

/// Is private, so that [`add_delivery_kind`] is the only way in.
pub(crate) const DELIVERY_KINDS: AdjustPlace<(), DeliveryKinds> = AdjustPlace::new(
    "catalog.delivery_kinds",
    "Adds ways in which a buyer can get a product",
    |(), _| true,
);

/// The kind of a variant if the caller gives none.
pub(crate) const DEFAULT: &str = "shipped";

/// Does somebody have to send a parcel?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shipped {
    Yes,
    No,
}

/// How a buyer gets a variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeliveryKind {
    name: &'static str,
    description: &'static str,
    shipped: Shipped,
}

impl DeliveryKind {
    /// `name` is 1 to 40 lowercase letters, digits or underscores. `description` is for staff.
    pub const fn new(name: &'static str, description: &'static str, shipped: Shipped) -> Self {
        Self {
            name,
            description,
            shipped,
        }
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }

    pub const fn description(&self) -> &'static str {
        self.description
    }

    pub const fn is_shipped(&self) -> bool {
        matches!(self.shipped, Shipped::Yes)
    }
}

/// All delivery kinds of the project.
#[derive(Clone, Debug)]
pub struct DeliveryKinds(Vec<DeliveryKind>);

impl DeliveryKinds {
    pub fn find(&self, name: &str) -> Option<&DeliveryKind> {
        self.iter().find(|kind| kind.name == name)
    }

    pub fn iter(&self) -> impl Iterator<Item = &DeliveryKind> {
        self.0.iter()
    }

    fn add(mut self, kind: DeliveryKind) -> Result<Self, CommandError> {
        let name = kind.name;
        if !is_name(name) {
            let text = format!("the delivery kind {name:?} has a wrong name");
            return Err(CommandError::internal(text));
        }
        if self.find(name).is_some() {
            let text = format!("the delivery kind {name:?} exists already");
            return Err(CommandError::internal(text));
        }
        self.0.push(kind);
        Ok(self)
    }
}

pub(crate) fn is_name(text: &str) -> bool {
    let is_allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    (1..=40).contains(&text.len()) && text.chars().all(is_allowed)
}

/// Adds a delivery kind to the project. Put the result in the list of [`Module::hooks`].
///
/// [`Module::hooks`]: ecomminux_kernel::Module::hooks
pub fn add_delivery_kind(kind: DeliveryKind) -> Hook {
    Hook::adjust(&DELIVERY_KINDS, move |(), kinds: DeliveryKinds| {
        kinds.add(kind)
    })
}

/// The built-in delivery kinds and those of other modules. `hooks` comes from a command or a read.
pub fn delivery_kinds(hooks: &Hooks) -> Result<DeliveryKinds, CommandError> {
    let built_in = vec![
        DeliveryKind::new(DEFAULT, "Sent in a parcel", Shipped::Yes),
        DeliveryKind::new("virtual", "Nothing is sent, such as a service", Shipped::No),
    ];
    DELIVERY_KINDS.run(hooks, &(), DeliveryKinds(built_in))
}
