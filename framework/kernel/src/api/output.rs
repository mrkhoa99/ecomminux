//! Writes the answer of an endpoint.

use std::io;

use serde::Serialize;
use serde_json::ser::{Formatter, Serializer};

use crate::command::CommandError;

/// Writes JSON with every 64-bit number as text, because JavaScript rounds large numbers. The type
/// decides, so nobody can forget it for an ID.
pub(super) fn write<T: Serialize>(value: &T) -> Result<Vec<u8>, CommandError> {
    let mut text = Vec::new();
    value
        .serialize(&mut Serializer::with_formatter(&mut text, LargeAsText))
        .map_err(|_| {
            // The command itself was fine, so its own line in the log does not have this.
            tracing::error!("cannot turn an answer into JSON");
            CommandError::internal("cannot turn the answer into JSON")
        })?;
    Ok(text)
}

struct LargeAsText;

impl Formatter for LargeAsText {
    fn write_i64<W: ?Sized + io::Write>(&mut self, writer: &mut W, value: i64) -> io::Result<()> {
        write!(writer, "\"{value}\"")
    }

    fn write_u64<W: ?Sized + io::Write>(&mut self, writer: &mut W, value: u64) -> io::Result<()> {
        write!(writer, "\"{value}\"")
    }

    fn write_i128<W: ?Sized + io::Write>(&mut self, writer: &mut W, value: i128) -> io::Result<()> {
        write!(writer, "\"{value}\"")
    }

    fn write_u128<W: ?Sized + io::Write>(&mut self, writer: &mut W, value: u128) -> io::Result<()> {
        write!(writer, "\"{value}\"")
    }
}
