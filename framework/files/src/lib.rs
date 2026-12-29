//! Keeps the files of the modules in a folder or in S3-compatible storage. PostgreSQL knows every file:
//! its row is saved before the first byte is sent, and removed after the bytes are gone. So after a
//! crash, the clean-up finds everything in the table.

mod copies;
mod fetch;
mod folder;
mod image;
mod operate;
mod resize;
mod s3;
mod storage;

use std::fmt::Display;
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use ecomminux_kernel::Registry;
use ecomminux_kernel::access::Caller;
use ecomminux_kernel::api::Read;
use ecomminux_kernel::command::{CommandError, Database, Problems, Temporary};
use ecomminux_kernel::file::{
    Accept, Doing, Fetched, File, FileKind, FileType, FileWork, StoredFile, Unfinished, Unused,
};
use ecomminux_kernel::job::Work;
use futures_util::{Stream, StreamExt};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use tokio::time::timeout;

pub use operate::{Copied, Problem};
pub use storage::{InvalidStorage, Storage, StorageError};

use fetch::Web;
use image::ImageStart;
use storage::{ByteStream, InRow};

/// A client that sends nothing for this long is gone.
const NEXT_BYTES_WITHIN: Duration = Duration::from_secs(30);

/// The clean-up takes files that were not finished for a day, so an upload must end long before.
const SEND_WITHIN: Duration = Duration::from_secs(60 * 60);

/// How many files one copy of the program receives at the same time. Each needs up to 6 MB of memory.
const AT_ONCE: usize = 32;

/// How long a file waits for its turn.
const WAIT_FOR_TURN: Duration = Duration::from_secs(5);

/// The files of a project. Clones share the same limits.
#[derive(Clone, Debug)]
pub struct Files {
    storage: Storage,
    kinds: Arc<[Accept]>,
    turns: Arc<Semaphore>,
    web: Arc<Web>,
}

/// Why a file was not accepted. Nothing of it is kept.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SendError {
    #[error(transparent)]
    Command(#[from] CommandError),
    #[error("the file has more than {largest} bytes")]
    TooLarge { largest: u64 },
    #[error("the file did not arrive in time")]
    TooSlow,
    #[error("the connection ended before the whole file arrived")]
    Broken,
}

impl From<StorageError> for SendError {
    fn from(error: StorageError) -> Self {
        Self::Command(error.into_command_error())
    }
}

/// What the file is, when all bytes are saved.
struct Sent {
    file_type: FileType,
    size: u64,
    fingerprint: Vec<u8>,
    width_and_height: Option<(i32, i32)>,
}

impl Files {
    pub fn new(registry: &Registry, storage: Storage) -> Self {
        Self {
            storage,
            kinds: registry.file_kinds().into(),
            turns: Arc::new(Semaphore::new(AT_ONCE)),
            web: Arc::new(Web::new(&[])),
        }
    }

    /// Lets jobs fetch files from these machines, although they are not public. Each is a name or an IP
    /// address.
    #[must_use]
    pub fn fetch_also_from(self, machines: &[String]) -> Self {
        let web = Arc::new(Web::new(machines));
        Self { web, ..self }
    }

    pub fn storage(&self) -> &Storage {
        &self.storage
    }

    fn kind(&self, name: &str) -> Option<&Accept> {
        self.kinds.iter().find(|kind| kind.kind().name() == name)
    }

    /// Accepts a file. `length` is what the client says, if it does. A command can then use the ID.
    pub async fn send<B, E>(
        &self,
        database: &Database,
        caller: &Caller,
        kind: &FileKind,
        name: &str,
        length: Option<u64>,
        body: B,
    ) -> Result<File, SendError>
    where
        B: Stream<Item = Result<Bytes, E>> + Send + Unpin,
        E: Display + Send,
    {
        let unfinished = database.begin_file(caller, kind, name).await?;
        let received = async {
            if length.is_some_and(|length| length > kind.largest()) {
                let largest = kind.largest();
                return Err(SendError::TooLarge { largest });
            }
            let turn = timeout(WAIT_FOR_TURN, self.turns.acquire()).await;
            let Ok(Ok(_turn)) = turn else {
                let busy = CommandError::Temporary(Temporary::TooManyFiles);
                return Err(busy.into());
            };
            timeout(SEND_WITHIN, self.receive(database, &unfinished, kind, body))
                .await
                .unwrap_or(Err(SendError::TooSlow))
        };
        let result = match received.await {
            Ok(sent) => {
                let media_type = sent.file_type.media_type();
                let size = i64::try_from(sent.size).unwrap_or(i64::MAX);
                database
                    .finish_file(
                        caller,
                        unfinished.id,
                        media_type,
                        size,
                        &sent.fingerprint,
                        sent.width_and_height,
                    )
                    .await
                    .map_err(SendError::from)
            }
            Err(error) => Err(error),
        };
        if result.is_err() {
            self.give_up(database, unfinished.id).await;
        }
        result
    }

    async fn receive<B, E>(
        &self,
        database: &Database,
        file: &Unfinished,
        kind: &FileKind,
        mut body: B,
    ) -> Result<Sent, SendError>
    where
        B: Stream<Item = Result<Bytes, E>> + Send + Unpin,
        E: Display + Send,
    {
        let mut size = 0;
        let mut next = async || match timeout(NEXT_BYTES_WITHIN, body.next()).await {
            Err(_) => Err(SendError::TooSlow),
            Ok(Some(Err(_))) => Err(SendError::Broken),
            Ok(None) => Ok(None),
            Ok(Some(Ok(bytes))) => {
                size += bytes.len() as u64;
                if size > kind.largest() {
                    let largest = kind.largest();
                    return Err(SendError::TooLarge { largest });
                }
                Ok(Some(bytes))
            }
        };

        // The type is known before anything goes to the storage.
        let mut start = BytesMut::new();
        while start.len() < FileType::START {
            let Some(bytes) = next().await? else { break };
            start.extend_from_slice(&bytes);
        }
        let look_at = &start[..start.len().min(FileType::START)];
        let file_type = check_start(kind, look_at)?;

        let save = InRow(database, file.id);
        let mut writer = self.storage.write(&file.key).await?;
        let mut fingerprint = Sha256::new();
        let mut image = ImageStart::new(file_type);
        let mut piece = Some(start.freeze());
        while let Some(bytes) = piece {
            fingerprint.update(&bytes);
            if let Some(image) = &mut image {
                image.add(&bytes);
            }
            writer.write(bytes, &save).await?;
            piece = next().await?;
        }
        writer.finish(&save).await?;
        Ok(Sent {
            file_type,
            size,
            fingerprint: fingerprint.finalize().to_vec(),
            width_and_height: image.and_then(|image| image.size()),
        })
    }

    /// Removes what has arrived. If this fails too, the clean-up does it later.
    async fn give_up(&self, database: &Database, id: i64) {
        let removed = async {
            // Nothing, if the file was saved but the answer of the database was lost.
            if let Some(file) = database.give_up_file(id).await? {
                self.remove(database, &[file]).await?;
            }
            Ok::<_, StorageError>(())
        };
        if let Err(cause) = removed.await {
            tracing::warn!(%cause, file = id, "an unfinished file is left for the clean-up");
        }
    }

    /// First the bytes, then the rows.
    async fn remove(&self, database: &Database, files: &[Unused]) -> Result<(), StorageError> {
        for file in files {
            self.storage
                .remove(&file.key, file.upload.as_deref())
                .await?;
        }
        let ids: Vec<_> = files.iter().map(|file| file.id).collect();
        Ok(database.forget_files(&ids).await?)
    }

    /// A public file that a command has used. `key` is the last part of its address.
    pub async fn find_public(
        &self,
        database: &Database,
        key: &str,
    ) -> Result<Option<StoredFile>, CommandError> {
        let found = self.find(database, key).await?;
        Ok(found.and_then(|(accept, file)| (accept.is_public() && file.was_used).then_some(file)))
    }

    /// A private file, if its module allows the caller to read it.
    pub async fn find_private(
        &self,
        database: &Database,
        caller: &Caller,
        key: &str,
    ) -> Result<Option<StoredFile>, CommandError> {
        let Some((accept, file)) = self.find(database, key).await? else {
            return Ok(None);
        };
        if accept.is_public() {
            return Ok(None);
        }
        let read = Read {
            database: database.clone(),
            caller: caller.clone(),
            input: file.id,
        };
        Ok(accept.allows(read).await?.then_some(file))
    }

    async fn find(
        &self,
        database: &Database,
        key: &str,
    ) -> Result<Option<(&Accept, StoredFile)>, CommandError> {
        let is_key = key.len() == 32 && key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if !is_key {
            return Ok(None);
        }
        let file = database.stored_file(key).await?;
        // Without its module, nobody can say who may read it.
        Ok(file.and_then(|file| Some((self.kind(&file.kind)?, file))))
    }

    /// The bytes of a file that was found before. Errors in the middle end the stream.
    pub async fn read(
        &self,
        file: &StoredFile,
        range: Range<u64>,
    ) -> Result<impl Stream<Item = Result<Bytes, StorageError>> + Send + 'static, CommandError>
    {
        let bytes: ByteStream = self
            .storage
            .read(&file.key, range)
            .await
            .map_err(StorageError::into_command_error)?;
        let id = file.id;
        Ok(bytes.inspect(move |piece| {
            if let Err(cause) = piece {
                tracing::error!(%cause, file = id, "the file storage failed while a file was read");
            }
        }))
    }
}

impl FileWork for Files {
    fn read_part<'a>(
        &'a self,
        database: &'a Database,
        kind: &'a FileKind,
        file: i64,
        part: Range<u64>,
    ) -> Doing<'a, Option<Vec<u8>>> {
        Box::pin(async move {
            let Some(file) = database.stored_file_by_id(kind, file).await? else {
                return Ok(None);
            };
            let end = part.end.min(file.size.unsigned_abs());
            let mut bytes = Vec::new();
            if part.start < end {
                let mut pieces = self.read(&file, part.start..end).await?;
                while let Some(piece) = pieces.next().await {
                    bytes.extend_from_slice(&piece.map_err(StorageError::into_command_error)?);
                }
            }
            Ok(Some(bytes))
        })
    }

    fn make_copies<'a>(
        &'a self,
        work: &'a Work,
        kind: &'a FileKind,
        file: i64,
        widths: &'a [u32],
    ) -> Doing<'a, Vec<i64>> {
        Box::pin(self.make_copies_of(work, kind, file, widths))
    }

    fn fetch<'a>(
        &'a self,
        work: &'a Work,
        kind: &'a FileKind,
        address: &'a str,
    ) -> Doing<'a, Fetched> {
        Box::pin(self.fetch_from(work, kind, address))
    }

    fn clean<'a>(&'a self, database: &'a Database) -> Doing<'a, u64> {
        Box::pin(async move {
            let removed = Self::clean(self, database).await;
            removed.map_err(StorageError::into_command_error)
        })
    }
}

fn check_start(kind: &FileKind, start: &[u8]) -> Result<FileType, CommandError> {
    let mut problems = Problems::default();
    if start.is_empty() {
        problems.add("file", "required", "The file is empty");
        return Err(CommandError::Invalid(problems));
    }
    kind.accepts(start).ok_or_else(|| {
        let types: Vec<_> = kind.types().iter().map(ToString::to_string).collect();
        let message = format!("Send one of these types: {}", types.join(", "));
        problems.add("file", "wrong_type", message);
        CommandError::Invalid(problems)
    })
}
