//! Copies finished log files to another place, and only then removes old ones here. Without such a place, nothing is removed.

use std::collections::HashMap;
use std::fs::{File, TryLockError};
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use ecomminux_files::{Storage, StorageError};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use tokio::task::spawn_blocking;

use crate::log_file::{Age, DAY, MB, Names, day};

const ROUND_EVERY: Duration = Duration::from_secs(30);
/// Another copy of the program writes to a file for a second after it is full.
const QUIET: Duration = Duration::from_secs(10);
const COMPLAIN_EVERY: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, thiserror::Error)]
enum BackupError {
    #[error(transparent)]
    File(#[from] io::Error),
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error("{0} in the backup is damaged, or has other lines. Move it away")]
    Damaged(String),
}

/// How much may stay here.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub(crate) days: u32,
    pub(crate) megabytes: u32,
}

pub(crate) struct Backup {
    names: Names,
    limits: Limits,
    place: Option<Storage>,
    /// Files whose backup this copy of the program has read back, with their size then.
    safe: HashMap<Age, u64>,
    complained: Option<Instant>,
    warned: Option<Instant>,
}

impl Backup {
    pub(crate) fn new(names: Names, limits: Limits, place: Option<Storage>) -> Self {
        Self {
            names,
            limits,
            place,
            safe: HashMap::new(),
            complained: None,
            warned: None,
        }
    }

    /// Until the program ends.
    pub(crate) async fn run(mut self) {
        loop {
            if let Err(error) = self.round(SystemTime::now()).await
                && self
                    .complained
                    .is_none_or(|last| last.elapsed() >= COMPLAIN_EVERY)
            {
                self.complained = Some(Instant::now());
                tracing::error!(%error, "log files are not backed up, so they stay here");
            }
            tokio::time::sleep(ROUND_EVERY).await;
        }
    }

    async fn round(&mut self, now: SystemTime) -> Result<(), BackupError> {
        let files = self.names.all()?;
        let result = match self.place.clone() {
            Some(place) => self.copy(&place, &files, now).await,
            None => Ok(()),
        };
        // Also if one file has a problem, the others can go.
        self.remove(files, now)?;
        result
    }

    async fn copy(
        &mut self,
        place: &Storage,
        files: &[(Age, u64)],
        now: SystemTime,
    ) -> Result<(), BackupError> {
        let today = day(now);
        let newest = files.last().map(|(age, _)| age);
        let mut result = Ok(());
        for (age, size) in files {
            let is_current = age.0 >= today && Some(age) == newest;
            if is_current || self.safe.get(age) == Some(size) {
                continue;
            }
            match copy_one(place, &self.names, age, now).await {
                Ok(Some(size)) => {
                    self.safe.insert(age.clone(), size);
                }
                Ok(None) => {}
                Err(error) => result = Err(error),
            }
        }
        result
    }

    fn remove(&mut self, files: Vec<(Age, u64)>, now: SystemTime) -> io::Result<()> {
        let days = DAY * self.limits.days.saturating_sub(1);
        let first = now.checked_sub(days).map(day).unwrap_or_default();
        let most = u64::from(self.limits.megabytes) * MB;
        let mut size: u64 = files.iter().map(|(_, size)| size).sum();
        for (age, own) in &files {
            let is_safe = self.safe.get(age) == Some(own);
            if !is_safe || age.0 >= first && size <= most {
                continue;
            }
            let path = self.names.path(age);
            // Somebody may have added a line meanwhile.
            if std::fs::metadata(&path).is_ok_and(|about| about.len() != *own) {
                continue;
            }
            match std::fs::remove_file(path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => size -= own,
            }
            self.safe.remove(age);
        }
        if size > most && self.warned.is_none_or(|last| last.elapsed() >= DAY) {
            self.warned = Some(Instant::now());
            let megabytes = size / MB;
            tracing::warn!(
                megabytes,
                has_backup = self.place.is_some(),
                "the log files need more space than allowed, and stay until they are backed up"
            );
        }
        Ok(())
    }
}

/// Gives the size of what is safe now, or nothing if it is not the time for it.
async fn copy_one(
    place: &Storage,
    names: &Names,
    age: &Age,
    now: SystemTime,
) -> Result<Option<u64>, BackupError> {
    let path = names.path(age);
    let read = spawn_blocking(move || read(path, now)).await;
    let Some(found) = read.map_err(io::Error::other)?? else {
        return Ok(None);
    };
    let name = names.in_backup(age, &found.fingerprint[..12]);
    if place.read_backup(&name).await?.is_none() {
        place.write_backup(&name, found.compressed).await?;
    }
    // What was written is not always what is there.
    let saved = place.read_backup(&name).await?;
    let saved = saved.ok_or(StorageError::Missing)?;
    let same = spawn_blocking(move || fingerprint(GzDecoder::new(&*saved)));
    match same.await.map_err(io::Error::other)? {
        Ok((saved, _)) if saved == found.fingerprint => Ok(Some(found.size)),
        _ => Err(BackupError::Damaged(name)),
    }
}

struct Found {
    size: u64,
    /// Of the lines, not of the compressed bytes: another version may compress in another way.
    fingerprint: String,
    compressed: Vec<u8>,
    /// Another copy of the program leaves the file alone until this is dropped.
    _lock: File,
}

fn read(path: PathBuf, now: SystemTime) -> io::Result<Option<Found>> {
    let file = match File::open(path) {
        // Another copy has removed it.
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        file => file?,
    };
    match file.try_lock() {
        Err(TryLockError::WouldBlock) => return Ok(None),
        Err(TryLockError::Error(error)) => return Err(error),
        Ok(()) => {}
    }
    let changed = file.metadata()?.modified()?;
    if now.duration_since(changed).is_ok_and(|since| since < QUIET) {
        return Ok(None);
    }
    let mut zipped = GzEncoder::new(Vec::new(), Compression::default());
    let (fingerprint, size) = fingerprint(Both(&file, &mut zipped))?;
    Ok(Some(Found {
        size,
        fingerprint,
        compressed: zipped.finish()?,
        _lock: file,
    }))
}

/// Gives what it reads to the writer, too.
struct Both<R, W>(R, W);

impl<R: Read, W: Write> Read for Both<R, W> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let count = self.0.read(bytes)?;
        self.1.write_all(&bytes[..count])?;
        Ok(count)
    }
}

/// SHA-256 as text, and the number of bytes.
fn fingerprint(mut from: impl Read) -> io::Result<(String, u64)> {
    let mut hash = Sha256::new();
    let mut piece = vec![0; 64 * 1024];
    let mut size = 0;
    loop {
        let count = from.read(&mut piece)?;
        if count == 0 {
            break;
        }
        hash.update(&piece[..count]);
        size += count as u64;
    }
    let text = hash
        .finalize()
        .into_iter()
        .map(|byte| format!("{byte:02x}"));
    Ok((text.collect(), size))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// It is removed when the test ends.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let next = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!("ecomminux-backup-{}-{next}", std::process::id());
            let folder = Self(std::env::temp_dir().join(name));
            std::fs::create_dir_all(folder.0.join("logs")).unwrap();
            std::fs::create_dir(folder.0.join("backup")).unwrap();
            folder
        }

        /// Its last change was an hour ago.
        fn add(&self, days_ago: u32, number: u32, text: &str) -> PathBuf {
            let now = SystemTime::now();
            let path = self.names().path(&(day(now - DAY * days_ago), number));
            std::fs::write(&path, text).unwrap();
            let file = File::options().append(true).open(&path).unwrap();
            file.set_modified(now - Duration::from_secs(3600)).unwrap();
            path
        }

        fn names(&self) -> Names {
            Names::new(&self.0.join("logs/shop.log")).unwrap()
        }

        fn backup(&self, days: u32, megabytes: u32, has_place: bool) -> Backup {
            let place = self.0.join("backup");
            let place = Storage::for_backups(place.to_str().unwrap(), None).unwrap();
            let limits = Limits { days, megabytes };
            Backup::new(self.names(), limits, has_place.then_some(place))
        }

        fn list(&self, folder: &str) -> Vec<PathBuf> {
            let files = std::fs::read_dir(self.0.join(folder)).unwrap();
            let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
            files.sort_unstable();
            files
        }

        /// The lines of all backups.
        fn saved(&self) -> Vec<String> {
            let mut texts = Vec::new();
            for path in self.list("backup") {
                let mut text = String::new();
                let file = File::open(path).unwrap();
                GzDecoder::new(file).read_to_string(&mut text).unwrap();
                texts.push(text);
            }
            texts.sort_unstable();
            texts
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn round(backup: &mut Backup) -> Result<(), BackupError> {
        backup.round(SystemTime::now()).await
    }

    #[tokio::test]
    async fn finished_files_are_backed_up_and_only_old_ones_removed() {
        let folder = Folder::new();
        let old = folder.add(14, 1, "old\n");
        let last = folder.add(13, 1, "last\n");
        let first = folder.add(0, 1, "first of today\n");
        let current = folder.add(0, 2, "current\n");
        let foreign = folder.0.join("logs/shop.log");
        std::fs::write(&foreign, "foreign").unwrap();
        let mut backup = folder.backup(14, 1000, true);
        round(&mut backup).await.unwrap();
        assert_eq!(folder.saved(), ["first of today\n", "last\n", "old\n"]);
        assert!(!old.exists());
        let mut left = vec![last, first, current, foreign];
        left.sort_unstable();
        assert_eq!(folder.list("logs"), left);
        // After a new start, too, nothing is there twice.
        round(&mut folder.backup(14, 1000, true)).await.unwrap();
        assert_eq!(folder.saved().len(), 3);
    }

    #[tokio::test]
    async fn too_much_removes_the_oldest_first() {
        let folder = Folder::new();
        let large = "x".repeat(usize::try_from(4 * MB).unwrap());
        let gone = folder.add(2, 9, &large);
        let kept = folder.add(2, 10, &(large.clone() + "b"));
        let current = folder.add(0, 1, &(large + "c"));
        round(&mut folder.backup(14, 10, true)).await.unwrap();
        assert!(!gone.exists() && kept.exists() && current.exists());
        assert_eq!(folder.saved().len(), 2);
    }

    #[tokio::test]
    async fn without_a_backup_nothing_is_removed() {
        let folder = Folder::new();
        let large = "x".repeat(usize::try_from(11 * MB).unwrap());
        folder.add(30, 1, &large);
        folder.add(0, 1, "current\n");
        let mut nowhere = folder.backup(14, 10, false);
        round(&mut nowhere).await.unwrap();
        assert!(nowhere.warned.is_some());
        // The place is named, but the disk is not connected.
        let mut broken = folder.backup(14, 10, true);
        std::fs::remove_dir(folder.0.join("backup")).unwrap();
        round(&mut broken).await.unwrap_err();
        assert_eq!(folder.list("logs").len(), 2);
        assert!(!folder.0.join("backup").exists());
        std::fs::create_dir(folder.0.join("backup")).unwrap();
        round(&mut broken).await.unwrap();
        assert_eq!(folder.list("logs").len(), 1);
        assert_eq!(folder.saved(), [large]);
    }

    #[tokio::test]
    async fn a_damaged_backup_keeps_the_file_here_and_stays_as_it_is() {
        let folder = Folder::new();
        let old = folder.add(20, 1, "old\n");
        let other = folder.add(19, 1, "other\n");
        let mut backup = folder.backup(30, 1000, true);
        round(&mut backup).await.unwrap();
        let first = folder.list("backup").remove(0);
        std::fs::write(&first, "damaged").unwrap();
        let error = round(&mut folder.backup(14, 1000, true)).await.unwrap_err();
        assert!(
            error.to_string().contains("in the backup is damaged"),
            "{error}"
        );
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "damaged");
        assert!(old.exists() && !other.exists());
    }

    #[tokio::test]
    async fn a_file_that_is_still_written_waits() {
        let folder = Folder::new();
        let old = folder.add(20, 1, "old\n");
        let mut file = File::options().append(true).open(&old).unwrap();
        file.write_all(b"just now\n").unwrap();
        let mut backup = folder.backup(14, 1000, true);
        round(&mut backup).await.unwrap();
        assert!(old.exists() && folder.saved().is_empty());
        file.set_modified(SystemTime::now() - DAY).unwrap();
        // A later line is not lost, although the file was backed up before.
        let files = folder.names().all().unwrap();
        let place = backup.place.clone().unwrap();
        backup
            .copy(&place, &files, SystemTime::now())
            .await
            .unwrap();
        file.write_all(b"late\n").unwrap();
        backup.remove(files, SystemTime::now()).unwrap();
        assert!(old.exists());
        file.set_modified(SystemTime::now() - DAY).unwrap();
        round(&mut backup).await.unwrap();
        assert!(!old.exists());
        let all = ["old\njust now\n", "old\njust now\nlate\n"];
        assert_eq!(folder.saved(), all);
    }

    #[tokio::test]
    async fn two_servers_and_two_copies_share_a_backup() {
        let (one, two) = (Folder::new(), Folder::new());
        one.add(1, 1, "server one\n");
        two.add(1, 1, "server two\n");
        let place = one.backup(14, 1000, true).place;
        let mut copies = [one.backup(14, 1000, true), one.backup(14, 1000, true)];
        let [first, second] = &mut copies;
        let (first, second) = tokio::join!(round(first), round(second));
        first.unwrap();
        second.unwrap();
        let mut other = Backup::new(two.names(), two.backup(14, 1000, true).limits, place);
        round(&mut other).await.unwrap();
        assert_eq!(one.saved(), ["server one\n", "server two\n"]);
    }
}
