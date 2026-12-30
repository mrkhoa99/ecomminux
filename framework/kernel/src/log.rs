//! Logs of modules that have their own files.

#[doc(hidden)]
pub use tracing;

/// The name of these lines for `tracing`. The program finds them by it.
#[doc(hidden)]
pub const OWN_LOG: &str = "ecomminux own log";

const LONGEST: usize = 64;

/// A log with its own files, next to the log of the shop. It can be opened at any time, also with a name that is only
/// known while the shop runs. Write to it with [`own_log!`](crate::own_log).
///
/// It is only the name, so it can be made again for each use. Two modules with the same name share the files, so begin
/// it with the name of the module. Files show their name to everybody, so it must not be private.
///
/// ```
/// use ecomminux_kernel::log::{InvalidLogName, OwnLog};
/// use ecomminux_kernel::own_log;
///
/// fn loaded(supplier: i64, lines: usize) -> Result<(), InvalidLogName> {
///     let log = OwnLog::new(format!("prices-{supplier}"))?;
///     own_log!(log, INFO, lines, "the price list was loaded");
///     Ok(())
/// }
/// # loaded(12, 3).unwrap();
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OwnLog(String);

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error(
    "the name of a log has 1 to 64 small letters, digits, _ and -, and begins with a letter or digit"
)]
pub struct InvalidLogName;

impl OwnLog {
    pub fn new(name: impl Into<String>) -> Result<Self, InvalidLogName> {
        let name = name.into();
        let is_plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
        let is_valid = name.len() <= LONGEST
            && name.bytes().next().is_some_and(is_plain)
            && name
                .bytes()
                .all(|byte| is_plain(byte) || matches!(byte, b'_' | b'-'));
        is_valid.then_some(Self(name)).ok_or(InvalidLogName)
    }

    pub fn name(&self) -> &str {
        &self.0
    }
}

/// Writes a line to an [`OwnLog`](crate::log::OwnLog). After the level, everything is the same as in `tracing::info!`.
/// The field `log` is taken.
///
/// `WARN` and `ERROR` are in the usual log too. Without files for the log, every line is there.
#[macro_export]
macro_rules! own_log {
    ($log:expr, $level:ident, $($line:tt)+) => {
        $crate::log::tracing::event!(
            name: $crate::log::OWN_LOG,
            $crate::log::tracing::Level::$level,
            log = $log.name(),
            $($line)+
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_never_a_path() {
        let longest = "a".repeat(LONGEST);
        for good in ["prices", "prices-12", "7_b", &longest] {
            assert_eq!(OwnLog::new(good).as_ref().map(OwnLog::name), Ok(good));
        }
        let too_long = "a".repeat(LONGEST + 1);
        for wrong in [
            "", "-a", "_a", ".", "..", "../x", "a/b", "a\\b", "a.b", "A", "ä", "a b", "a\n", "a\0",
            &too_long,
        ] {
            assert_eq!(OwnLog::new(wrong), Err(InvalidLogName), "{wrong:?}");
        }
    }
}
