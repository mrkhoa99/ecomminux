//! What other modules can use. Declare a [`Setting`] or a [`Secret`] as a constant, and put [`add_settings`] in the list of
//! [`Module::hooks`](ecomminux_kernel::Module::hooks).

use ecomminux_kernel::access::Permission;

pub use crate::declare::{Declared, Secret, Setting, add_settings};
pub use crate::manage::{
    EncryptAgain, EncryptedAgain, ResetSetting, SavedSetting, SetSecret, SetSetting,
};
pub use crate::read::{SecretText, SettingValue};

/// A record for which a setting can have another value, such as `catalog.channel` and 1.
pub type PlaceOf = (&'static str, i64);

/// The kind in the change log for a saved value.
pub const VALUE: &str = "setting.value";

pub const VIEW: Permission = Permission::new("setting.view", "See all settings, but no passwords");

/// Some settings say where links in emails go, or to which server a password is sent.
pub const EDIT: Permission = Permission::new(
    "setting.edit",
    "Change all settings and passwords. Only for people whom you trust with the whole shop",
);
