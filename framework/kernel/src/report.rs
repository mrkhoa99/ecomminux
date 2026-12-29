//! Tells one module about errors and warnings of the running program, so that it can send them to another service. The
//! framework itself only writes the log.

use std::collections::BTreeMap;
use std::pin::Pin;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportLevel {
    Error,
    Warning,
}

/// An error or a warning, with less than the log has, because it leaves the shop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub level: ReportLevel,
    /// The part of the program, such as `ecomminux_kernel::command::database`, or the name of a library.
    pub source: String,
    /// File and line. `None` for a library from outside.
    pub place: Option<String>,
    /// Our sentence. `None` for a library from outside, because nobody knows what is in it.
    pub message: Option<String>,
    /// Numbers, yes/no, and texts whose name is in [`SENT_TEXTS`]. Of the newest one.
    pub fields: BTreeMap<&'static str, String>,
    /// The ID that the client also got. Of the newest one.
    pub request: Option<String>,
    /// How many there were since the last time that it was sent.
    pub count: u64,
    pub first_at: SystemTime,
    pub last_at: SystemTime,
}

/// Fields of the log whose text is sent. Never give one of these names to a text that can have private data, such as a name
/// or an email address. All other texts stay in the log.
pub const SENT_TEXTS: &[&str] = &[
    "cause", "command", "follower", "index", "job", "module", "place", "provider", "result",
    "service",
];

/// The error is a text for the log.
pub type Sending<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

/// Sends reports to another service. A project has one at most, see [`Module::reporter`](crate::Module::reporter).
pub trait Reporter: Send + Sync + 'static {
    /// It has 10 seconds. After an error, the same reports come again later, with higher counts.
    ///
    /// It runs on a thread of its own, so it must not use the database of the shop. What it logs is not reported.
    fn send<'a>(&'a self, reports: &'a [Report]) -> Sending<'a>;
}
