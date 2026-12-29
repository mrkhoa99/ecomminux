//! What jobs can do with files. It needs the bytes or the network, so the crate `ecomminux-files` does it.

use std::fmt;
use std::ops::Range;
use std::pin::Pin;

use super::FileKind;
use crate::command::{CommandError, Database};
use crate::job::Work;

/// A file from the web, or why there is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fetched {
    /// The ID of the new file. Only a command of the same job can use it.
    File(i64),
    Failed(FetchFailure),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchFailure {
    /// Such as `not_public`.
    pub code: &'static str,
    /// For the people who gave the address.
    pub message: String,
    /// Can it be better later?
    pub can_pass: bool,
}

pub type Doing<'a, T> = Pin<Box<dyn Future<Output = Result<T, CommandError>> + Send + 'a>>;

/// Jobs use it through [`Work`].
pub trait FileWork: fmt::Debug + Send + Sync {
    /// See [`Work::make_copies`].
    fn make_copies<'a>(
        &'a self,
        work: &'a Work,
        kind: &'a FileKind,
        file: i64,
        widths: &'a [u32],
    ) -> Doing<'a, Vec<i64>>;

    /// See [`Work::fetch_file`].
    fn fetch<'a>(
        &'a self,
        work: &'a Work,
        kind: &'a FileKind,
        address: &'a str,
    ) -> Doing<'a, Fetched>;

    /// See [`Work::read_file`].
    fn read_part<'a>(
        &'a self,
        database: &'a Database,
        kind: &'a FileKind,
        file: i64,
        part: Range<u64>,
    ) -> Doing<'a, Option<Vec<u8>>>;

    /// See [`Work::remove_unused_files`].
    fn clean<'a>(&'a self, database: &'a Database) -> Doing<'a, u64>;
}
