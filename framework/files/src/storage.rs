use std::ops::Range;
use std::path::PathBuf;
use std::time::SystemTime;

use bytes::Bytes;
use ecomminux_kernel::command::{CommandError, Database, Temporary};
use futures_util::TryStreamExt;
use futures_util::stream::BoxStream;

use crate::folder::{Folder, FolderWriter};
use crate::s3::{S3, S3Writer};

pub(crate) type ByteStream = BoxStream<'static, Result<Bytes, StorageError>>;

/// The start of the names that [`Storage::test`] uses. No other file has it, because their names only have
/// the digits 0 to 9 and a to f.
pub(crate) const TEST: &str = "test-";

/// Where the bytes are. Modules never see it.
#[derive(Clone, Debug)]
pub struct Storage(Place);

#[derive(Clone, Debug)]
enum Place {
    Folder(Folder),
    S3(S3),
}

/// A mistake in the settings. It never repeats a value that could have a password.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InvalidStorage {
    #[error(
        "the file storage is not valid. Expected a folder such as /var/lib/ecomminux/files, or \
         s3://bucket/folder"
    )]
    Address,
    #[error("the settings for the S3 storage are not valid. Check the AWS_ variables")]
    Settings,
}

/// The storage did not do what it should. The text is for the log and the operator.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StorageError {
    #[error("the storage does not have it")]
    Missing,
    #[error("{0}")]
    Failed(String),
    /// Not the storage, but the database.
    #[error(transparent)]
    Database(#[from] CommandError),
}

impl StorageError {
    /// Writes the cause to the log. The client only hears that it can try again.
    pub(crate) fn into_command_error(self) -> CommandError {
        match self {
            Self::Database(error) => error,
            Self::Missing | Self::Failed(_) => {
                tracing::error!(cause = %self, "the file storage failed");
                CommandError::Temporary(Temporary::Storage)
            }
        }
    }
}

/// Remembers the ID of an upload to S3.
pub(crate) trait SaveUpload: Sync {
    fn save(&self, upload: &str) -> impl Future<Output = Result<(), CommandError>> + Send;
}

/// For a file that is being sent.
pub(crate) struct InRow<'a>(pub(crate) &'a Database, pub(crate) i64);

impl SaveUpload for InRow<'_> {
    async fn save(&self, upload: &str) -> Result<(), CommandError> {
        self.0.save_upload(self.1, upload).await
    }
}

/// For a copy to another storage, which the database does not know.
pub(crate) struct Nowhere;

impl SaveUpload for Nowhere {
    async fn save(&self, _: &str) -> Result<(), CommandError> {
        Ok(())
    }
}

impl Storage {
    /// `address` is a folder, or `s3://bucket/folder`. `endpoint` is for S3 that is not Amazon's. This
    /// does not contact the storage, see [`test`](Self::test).
    pub fn new(address: &str, endpoint: Option<&str>) -> Result<Self, InvalidStorage> {
        if let Some(address) = address.strip_prefix("s3://") {
            return S3::new(address, endpoint).map(|s3| Self(Place::S3(s3)));
        }
        if address.trim().is_empty() || address.contains("://") {
            return Err(InvalidStorage::Address);
        }
        Ok(Self(Place::Folder(Folder::new(PathBuf::from(address)))))
    }

    /// The same for copies of log files. Those in a folder keep their names there.
    pub fn for_backups(address: &str, endpoint: Option<&str>) -> Result<Self, InvalidStorage> {
        let Self(place) = Self::new(address, endpoint)?;
        Ok(Self(match place {
            Place::Folder(folder) => Place::Folder(Folder::flat(folder.root().to_owned())),
            s3 @ Place::S3(_) => s3,
        }))
    }

    /// Replaces a file with this name, so look first. Nobody can read a half one.
    pub async fn write_backup(&self, name: &str, bytes: Vec<u8>) -> Result<(), StorageError> {
        let mut writer = self.write(name).await?;
        writer.write(Bytes::from(bytes), &Nowhere).await?;
        writer.finish(&Nowhere).await
    }

    /// `None` if there is none with this name.
    pub async fn read_backup(&self, name: &str) -> Result<Option<Vec<u8>>, StorageError> {
        let Some(size) = self.size(name).await? else {
            return Ok(None);
        };
        if size == 0 {
            return Ok(Some(Vec::new()));
        }
        let read: Vec<Bytes> = self.read(name, 0..size).await?.try_collect().await?;
        Ok(Some(read.concat()))
    }

    /// For messages to the operator.
    pub fn name(&self) -> String {
        match &self.0 {
            Place::Folder(folder) => folder.root().display().to_string(),
            Place::S3(s3) => s3.name().to_owned(),
        }
    }

    /// Writes, reads and removes a small file.
    pub async fn test(&self) -> Result<(), StorageError> {
        // A missing folder is not created. It may be a disk that is not connected.
        if let Place::Folder(folder) = &self.0
            && !folder.root().is_dir()
        {
            return Err(StorageError::Failed("the folder does not exist".to_owned()));
        }
        let mut random = [0; 8];
        getrandom::fill(&mut random).map_err(|error| StorageError::Failed(error.to_string()))?;
        let key = format!("{TEST}{:016x}", u64::from_le_bytes(random));
        let text = Bytes::from(key.clone());
        let written = async {
            let mut writer = self.write(&key).await?;
            writer.write(text.clone(), &Nowhere).await?;
            writer.finish(&Nowhere).await?;
            let read = self.read(&key, 0..text.len() as u64).await?;
            let read: Vec<Bytes> = read.try_collect().await?;
            if read.concat() != text {
                let cause = "a file has other bytes after it was written";
                return Err(StorageError::Failed(cause.to_owned()));
            }
            Ok(())
        }
        .await;
        let removed = self.remove(&key, None).await;
        written.and(removed)
    }

    /// Removes what [`test`](Self::test) has left when the program was killed. The database does not know
    /// these files. Later ones than `before` may still be in use.
    pub(crate) async fn remove_tests(&self, before: SystemTime) -> Result<(), StorageError> {
        match &self.0 {
            Place::Folder(folder) => folder.remove_tests(before).await,
            Place::S3(s3) => s3.remove_tests(before).await,
        }
    }

    pub(crate) async fn write(&self, key: &str) -> Result<Writer, StorageError> {
        Ok(match &self.0 {
            Place::Folder(folder) => Writer::Folder(folder.write(key).await?),
            Place::S3(s3) => Writer::S3(s3.write(key)),
        })
    }

    pub(crate) async fn read(
        &self,
        key: &str,
        range: Range<u64>,
    ) -> Result<ByteStream, StorageError> {
        match &self.0 {
            Place::Folder(folder) => folder.read(key, range).await,
            Place::S3(s3) => s3.read(key, range).await,
        }
    }

    /// `None` if the storage does not have it.
    pub(crate) async fn size(&self, key: &str) -> Result<Option<u64>, StorageError> {
        match &self.0 {
            Place::Folder(folder) => folder.size(key).await,
            Place::S3(s3) => s3.size(key).await,
        }
    }

    /// Also removes what an unfinished upload has left. It is fine if there is nothing.
    pub(crate) async fn remove(&self, key: &str, upload: Option<&str>) -> Result<(), StorageError> {
        match &self.0 {
            Place::Folder(folder) => folder.remove(key).await,
            Place::S3(s3) => s3.remove(key, upload).await,
        }
    }
}

/// A file that arrives. Nobody can read it before `finish`.
pub(crate) enum Writer {
    Folder(FolderWriter),
    S3(S3Writer),
}

impl Writer {
    pub(crate) async fn write(
        &mut self,
        bytes: Bytes,
        save: &impl SaveUpload,
    ) -> Result<(), StorageError> {
        match self {
            Self::Folder(writer) => writer.write(&bytes).await,
            Self::S3(writer) => writer.write(bytes, save).await,
        }
    }

    pub(crate) async fn finish(self, save: &impl SaveUpload) -> Result<(), StorageError> {
        match self {
            Self::Folder(writer) => writer.finish().await,
            Self::S3(writer) => writer.finish(save).await,
        }
    }
}
