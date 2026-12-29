use std::fmt;

/// Helps tools that search for leaked keys.
pub(crate) const START: &str = "ecomminux_";

/// A new access key. This is the only time that it can be seen, because only its fingerprint is saved.
///
/// It cannot be turned into JSON, so [`Database::execute_once`](ecomminux_kernel::command::Database::execute_once) refuses to save it as an answer:
///
/// ```compile_fail
/// fn can_be_saved<T: serde::Serialize>() {}
/// can_be_saved::<access::api::AccessKey>();
/// ```
pub struct AccessKey {
    id: i64,
    text: String,
}

impl AccessKey {
    pub(crate) const fn new(id: i64, text: String) -> Self {
        Self { id, text }
    }

    /// For [`CancelKey`](crate::api::CancelKey). It is not secret.
    pub const fn id(&self) -> i64 {
        self.id
    }

    /// The secret text. Show it once, and never log or save it.
    pub fn reveal(&self) -> &str {
        &self.text
    }
}

impl fmt::Debug for AccessKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AccessKey({}, hidden)", self.id)
    }
}
