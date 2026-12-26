//! What an operator can do with all files.

use std::fmt;
use std::time::SystemTime;

use ecomminux_kernel::command::Database;
use ecomminux_kernel::file::{KEEP_UNUSED, StoredFile};
use futures_util::StreamExt;
use sha2::{Digest, Sha256};

use crate::Files;
use crate::storage::{ByteStream, Nowhere, Storage, StorageError};

/// A file that is not as the database says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub id: i64,
    /// Such as `people.photo`.
    pub kind: String,
    pub key: String,
    /// `missing` or `damaged`.
    pub what: &'static str,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            id,
            kind,
            key,
            what,
        } = self;
        write!(f, "{what}  {kind}  file {id}  {key}")
    }
}

/// The result of [`Files::copy`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Copied {
    pub copied: u64,
    /// The other storage already had them.
    pub skipped: u64,
    /// These are missing or damaged here, so they were not copied.
    pub problems: Vec<Problem>,
}

impl Files {
    /// Removes the files that nothing has used for a day, and tells how many. It can run at any time,
    /// also twice at once, and after one that was stopped.
    pub async fn clean(&self, database: &Database) -> Result<u64, StorageError> {
        // Not important enough to stop the rest, for example if S3 does not allow to list files.
        if let Err(cause) = self
            .storage
            .remove_tests(SystemTime::now() - KEEP_UNUSED)
            .await
        {
            tracing::warn!(%cause, "small test files may be left in the file storage");
        }
        let mut total = 0;
        loop {
            let files = database.take_unused_files().await?;
            if files.is_empty() {
                return Ok(total);
            }
            self.remove(database, &files).await?;
            total += files.len() as u64;
        }
    }

    /// Reads every file, and calls `found` for each one that is missing or damaged. Returns how many
    /// files there are.
    pub async fn check(
        &self,
        database: &Database,
        mut found: impl FnMut(&Problem),
    ) -> Result<u64, StorageError> {
        let (mut total, mut after) = (0, 0);
        loop {
            let files = database.stored_files(after).await?;
            let Some(last) = files.last() else {
                return Ok(total);
            };
            after = last.id;
            for file in &files {
                let what = match self.read_all(file).await? {
                    Some(true) => None,
                    Some(false) => Some("damaged"),
                    None => Some("missing"),
                };
                if let Some(what) = what
                    && let Some(problem) = problem(database, file, what).await?
                {
                    found(&problem);
                }
                total += 1;
            }
        }
    }

    /// Is it the same file as before? `None` if it is missing.
    async fn read_all(&self, file: &StoredFile) -> Result<Option<bool>, StorageError> {
        let Some(mut bytes) = open(&self.storage, file).await? else {
            return Ok(None);
        };
        let mut fingerprint = Sha256::new();
        while let Some(piece) = bytes.next().await {
            fingerprint.update(&piece?);
        }
        Ok(Some(fingerprint.finalize()[..] == file.fingerprint[..]))
    }

    /// Copies the files that the other storage does not have yet. The shop can run meanwhile. Run it
    /// again after the change, for the files that arrived in between.
    pub async fn copy(&self, database: &Database, to: &Storage) -> Result<Copied, StorageError> {
        let mut result = Copied::default();
        let mut after = 0;
        loop {
            let files = database.stored_files(after).await?;
            let Some(last) = files.last() else {
                return Ok(result);
            };
            after = last.id;
            for file in &files {
                // A file is only visible in a storage when it is complete.
                if to.size(&file.key).await? == u64::try_from(file.size).ok() {
                    result.skipped += 1;
                    continue;
                }
                match self.copy_one(file, to).await? {
                    None => result.copied += 1,
                    Some(what) => {
                        let found = problem(database, file, what).await?;
                        result.problems.extend(found);
                    }
                }
            }
        }
    }

    /// Returns what is wrong with the file, if anything. Then nothing is left in the other storage.
    async fn copy_one(
        &self,
        file: &StoredFile,
        to: &Storage,
    ) -> Result<Option<&'static str>, StorageError> {
        let Some(mut bytes) = open(&self.storage, file).await? else {
            return Ok(Some("missing"));
        };
        let mut writer = to.write(&file.key).await?;
        let mut fingerprint = Sha256::new();
        while let Some(piece) = bytes.next().await {
            let piece = piece?;
            fingerprint.update(&piece);
            writer.write(piece, &Nowhere).await?;
        }
        writer.finish(&Nowhere).await?;
        if fingerprint.finalize()[..] != file.fingerprint[..] {
            to.remove(&file.key, None).await?;
            return Ok(Some("damaged"));
        }
        Ok(None)
    }
}

/// `None` if the storage does not have the file. A file that is too short is opened, and then its
/// fingerprint is wrong.
async fn open(storage: &Storage, file: &StoredFile) -> Result<Option<ByteStream>, StorageError> {
    let Some(size) = storage.size(&file.key).await? else {
        return Ok(None);
    };
    if size == 0 {
        return Ok(Some(futures_util::stream::empty().boxed()));
    }
    match storage.read(&file.key, 0..size).await {
        Ok(bytes) => Ok(Some(bytes)),
        Err(StorageError::Missing) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Nothing is wrong if a clean-up has removed the file in the meantime.
async fn problem(
    database: &Database,
    file: &StoredFile,
    what: &'static str,
) -> Result<Option<Problem>, StorageError> {
    let still_there = database.stored_file(&file.key).await?.is_some();
    Ok(still_there.then(|| Problem {
        id: file.id,
        kind: file.kind.clone(),
        key: file.key.clone(),
        what,
    }))
}
