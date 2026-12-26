//! Makes the smaller copies of an image for a job.

use std::convert::Infallible;

use bytes::Bytes;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::file::{FileKind, MakeCopies, Making, StoredFile};
use ecomminux_kernel::job::Work;
use futures_util::{TryStreamExt, stream};
use tokio::task::spawn_blocking;

use crate::resize::{self, Smaller};
use crate::storage::StorageError;
use crate::{Files, SendError};

/// The longest part of a name, so that the new end always fits.
const LONGEST_NAME: usize = 200;

impl MakeCopies for Files {
    /// Returns nothing if the original is gone or cannot have copies.
    fn make<'a>(
        &'a self,
        work: &'a Work,
        kind: &'a FileKind,
        file: i64,
        widths: &'a [u32],
    ) -> Making<'a> {
        Box::pin(async move {
            let Some(original) = work.database().stored_file_of(kind, file).await? else {
                return Ok(Vec::new());
            };
            let bytes = self
                .read_all_bytes(&original)
                .await
                .map_err(StorageError::into_command_error)?;
            let widths = widths.to_vec();
            // It keeps a processor busy, and nobody can stop it in the middle.
            let copies = spawn_blocking(move || resize::make_copies(&bytes, &widths)).await;
            let copies =
                copies.map_err(|_| CommandError::internal("the image broke the program"))?;
            let copies = copies.unwrap_or_else(|reason| {
                tracing::info!(file, %reason, "an image gets no copies");
                Vec::new()
            });
            let mut ids = Vec::new();
            for copy in copies {
                ids.push(self.send_copy(work, kind, &original.name, copy).await?);
            }
            Ok(ids)
        })
    }
}

impl Files {
    async fn read_all_bytes(&self, file: &StoredFile) -> Result<Vec<u8>, StorageError> {
        let size = u64::try_from(file.size).unwrap_or_default();
        let mut pieces = self.storage.read(&file.key, 0..size).await?;
        let mut all = Vec::with_capacity(usize::try_from(size).unwrap_or_default());
        while let Some(piece) = pieces.try_next().await? {
            all.extend_from_slice(&piece);
        }
        Ok(all)
    }

    /// Until a command connects it with the original, it is an unused file that the clean-up removes.
    async fn send_copy(
        &self,
        work: &Work,
        kind: &FileKind,
        original: &str,
        copy: Smaller,
    ) -> Result<i64, CommandError> {
        let start = original
            .rsplit_once('.')
            .map_or(original, |(start, _)| start);
        let start: String = start.chars().take(LONGEST_NAME).collect();
        let name = format!("{start}-{}.webp", copy.width);
        let length = Some(copy.bytes.len() as u64);
        let body = stream::iter([Ok::<Bytes, Infallible>(copy.bytes)]);
        let caller = work.caller();
        let sent = self.send(work.database(), &caller, kind, &name, length, body);
        match sent.await {
            Ok(file) => Ok(file.id),
            Err(SendError::Command(error)) => Err(error),
            Err(error) => Err(CommandError::internal(format!(
                "cannot save a copy: {error}"
            ))),
        }
    }
}
