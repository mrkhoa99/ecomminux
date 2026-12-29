use std::io::{self, ErrorKind, SeekFrom};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use futures_util::stream::try_unfold;
use tokio::fs::{self, File};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

use crate::storage::{ByteStream, StorageError, TEST};

/// How much is read at once.
const PIECE: usize = 64 * 1024;

/// A folder on this computer. Files are in 256 folders, so that no folder gets too long.
#[derive(Clone, Debug)]
pub(crate) struct Folder {
    root: PathBuf,
    /// All files are in one folder, because people look for them.
    flat: bool,
}

impl Folder {
    pub(crate) fn new(root: PathBuf) -> Self {
        Self { root, flat: false }
    }

    pub(crate) fn flat(root: PathBuf) -> Self {
        Self { root, flat: true }
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    fn path(&self, key: &str) -> PathBuf {
        if self.flat {
            return self.root.join(key);
        }
        self.root.join(key.get(..2).unwrap_or_default()).join(key)
    }

    /// Where the bytes are until all have arrived. The name comes from the key, so a clean-up finds it.
    fn part(&self, key: &str) -> PathBuf {
        self.path(key).with_extension("part")
    }

    pub(crate) async fn write(&self, key: &str) -> Result<FolderWriter, StorageError> {
        let (part, path) = (self.part(key), self.path(key));
        if let Some(folder) = path.parent().filter(|_| !self.flat) {
            match fs::create_dir(folder).await {
                // A new folder is lost with the power, unless the one above is saved too.
                Ok(()) => File::open(&self.root).await?.sync_all().await?,
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error.into()),
            }
        }
        let file = File::create(&part).await?;
        Ok(FolderWriter { file, part, path })
    }

    pub(crate) async fn read(
        &self,
        key: &str,
        range: Range<u64>,
    ) -> Result<ByteStream, StorageError> {
        let mut file = File::open(self.path(key)).await?;
        file.seek(SeekFrom::Start(range.start)).await?;
        let file = file.take(range.end - range.start);
        let bytes = try_unfold(file, |mut file| async move {
            let mut piece = BytesMut::with_capacity(PIECE);
            file.read_buf(&mut piece).await?;
            Ok((!piece.is_empty()).then(|| (piece.freeze(), file)))
        });
        Ok(bytes.boxed())
    }

    pub(crate) async fn size(&self, key: &str) -> Result<Option<u64>, StorageError> {
        match fs::metadata(self.path(key)).await {
            Ok(found) => Ok(Some(found.len())),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub(crate) async fn remove(&self, key: &str) -> Result<(), StorageError> {
        for path in [self.part(key), self.path(key)] {
            match fs::remove_file(path).await {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
                _ => {}
            }
        }
        Ok(())
    }

    pub(crate) async fn remove_tests(&self, before: SystemTime) -> Result<(), StorageError> {
        let path = self.path(TEST);
        let Some(folder) = path.parent() else {
            return Ok(());
        };
        let mut entries = match fs::read_dir(folder).await {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            entries => entries?,
        };
        while let Some(entry) = entries.next_entry().await? {
            if entry.file_name().to_string_lossy().starts_with(TEST)
                && entry.metadata().await?.modified()? < before
            {
                fs::remove_file(entry.path()).await?;
            }
        }
        Ok(())
    }
}

pub(crate) struct FolderWriter {
    file: File,
    part: PathBuf,
    path: PathBuf,
}

impl FolderWriter {
    pub(crate) async fn write(&mut self, bytes: &Bytes) -> Result<(), StorageError> {
        Ok(self.file.write_all(bytes).await?)
    }

    /// Returns when the file is safe on the disk, also if the power fails now.
    pub(crate) async fn finish(mut self) -> Result<(), StorageError> {
        self.file.flush().await?;
        self.file.sync_all().await?;
        fs::rename(&self.part, &self.path).await?;
        if let Some(folder) = self.path.parent() {
            File::open(folder).await?.sync_all().await?;
        }
        Ok(())
    }
}

impl From<io::Error> for StorageError {
    fn from(error: io::Error) -> Self {
        if error.kind() == ErrorKind::NotFound {
            Self::Missing
        } else {
            Self::Failed(error.to_string())
        }
    }
}
