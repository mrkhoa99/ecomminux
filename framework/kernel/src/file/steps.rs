//! The steps of sending and removing a file, for the crate that keeps the bytes. Bytes are sent and
//! removed between these steps, never while a transaction is open.

use std::time::Duration;

use super::{File, FileKind, Row, copies};
use crate::access::{Access, Caller, MAINTAIN};
use crate::command::{Command, CommandError, Database, Problems, Tx};

/// How long a file without any use is kept.
pub const KEEP_UNUSED: Duration = Duration::from_secs(24 * 60 * 60);

const CLEAN_UP: Caller = Caller::system("clean_up");

/// How many files one step takes, so that no step is long.
const AT_ONCE: i64 = 100;

/// A file whose bytes can now be sent.
#[derive(Clone, Debug)]
pub struct Unfinished {
    pub id: i64,
    /// The name in the storage.
    pub key: String,
}

/// A file that no command can use any more. Its bytes can be removed.
#[derive(Clone, Debug, sqlx::FromRow)]
pub struct Unused {
    pub id: i64,
    pub key: String,
    /// An upload to S3 that may not be finished.
    pub upload: Option<String>,
}

/// Everything about a file that was sent completely.
#[derive(Clone, Debug, sqlx::FromRow)]
pub struct StoredFile {
    pub id: i64,
    pub key: String,
    pub kind: String,
    pub name: String,
    #[sqlx(rename = "type")]
    pub media_type: String,
    pub size: i64,
    /// SHA-256.
    pub fingerprint: Vec<u8>,
    pub was_used: bool,
}

impl Database {
    /// The first step of sending. It checks the permission of the kind.
    pub async fn begin_file(
        &self,
        caller: &Caller,
        kind: &FileKind,
        name: &str,
    ) -> Result<Unfinished, CommandError> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes)
            .map_err(|_| CommandError::internal("the operating system gave no random bytes"))?;
        let key: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let begin = BeginFile { kind, name, key };
        let id = self.execute(caller, &begin).await?;
        Ok(Unfinished { id, key: begin.key })
    }

    /// Remembers an upload to S3, before the first part is sent.
    pub async fn save_upload(&self, id: i64, upload: &str) -> Result<(), CommandError> {
        self.execute(&CLEAN_UP, &SaveUpload { id, upload }).await
    }

    /// The last step of sending, when the storage has all bytes.
    pub async fn finish_file(
        &self,
        caller: &Caller,
        id: i64,
        media_type: &str,
        size: i64,
        fingerprint: &[u8],
        width_and_height: Option<(i32, i32)>,
    ) -> Result<File, CommandError> {
        let finish = FinishFile {
            id,
            media_type,
            size,
            fingerprint,
            width_and_height,
        };
        self.execute(caller, &finish).await
    }

    /// Gives up sending. `None` if the file is not being sent, and then its bytes must stay.
    pub async fn give_up_file(&self, id: i64) -> Result<Option<Unused>, CommandError> {
        self.execute(&CLEAN_UP, &GiveUpFile { id }).await
    }

    /// Some files that nothing has used for a day. An empty list means that there are no more.
    pub async fn take_unused_files(&self) -> Result<Vec<Unused>, CommandError> {
        self.execute(&CLEAN_UP, &TakeUnusedFiles).await
    }

    /// The last step of removing, when the storage no longer has the bytes.
    pub async fn forget_files(&self, ids: &[i64]) -> Result<(), CommandError> {
        self.execute(&CLEAN_UP, &ForgetFiles { ids }).await
    }

    pub async fn stored_file(&self, key: &str) -> Result<Option<StoredFile>, CommandError> {
        let file = sqlx::query_as("SELECT * FROM kernel.file WHERE key = $1 AND state = 'sent'")
            .bind(key)
            .fetch_optional(self.read())
            .await?;
        Ok(file)
    }

    pub async fn stored_file_by_id(
        &self,
        kind: &FileKind,
        id: i64,
    ) -> Result<Option<StoredFile>, CommandError> {
        let sql = "SELECT * FROM kernel.file WHERE id = $1 AND kind = $2 AND state = 'sent'";
        let file = sqlx::query_as(sql).bind(id).bind(kind.name());
        Ok(file.fetch_optional(self.read()).await?)
    }

    /// Some files with an ID after this one. An empty list means that there are no more.
    pub async fn stored_files(&self, after: i64) -> Result<Vec<StoredFile>, CommandError> {
        let files = sqlx::query_as(
            "SELECT * FROM kernel.file WHERE id > $1 AND state = 'sent' ORDER BY id LIMIT $2",
        )
        .bind(after)
        .bind(AT_ONCE)
        .fetch_all(self.read())
        .await?;
        Ok(files)
    }
}

struct BeginFile<'a> {
    kind: &'a FileKind,
    name: &'a str,
    key: String,
}

impl Command for BeginFile<'_> {
    const NAME: &'static str = "kernel.begin_file";
    /// Each kind has its own permission, so `run` checks it.
    const ACCESS: Access = Access::Public;
    type Output = i64;

    fn validate(&self, problems: &mut Problems) {
        let length = self.name.chars().count();
        let valid = (1..=255).contains(&length) && !self.name.contains(char::is_control);
        let message = "Enter a name with 1 to 255 characters";
        problems.check(valid, "name", "invalid", message);
    }

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        tx.nothing_to_record();
        let caller = tx.caller().clone();
        let access = Access::Needs(self.kind.permission());
        tx.check_caller(access, Self::NAME, Self::LIMIT).await?;
        let id = sqlx::query_scalar(
            "INSERT INTO kernel.file (key, kind, sender, name) VALUES ($1, $2, $3, $4) RETURNING id",
        )
        .bind(&self.key)
        .bind(self.kind.name())
        .bind(caller.to_string())
        .bind(self.name)
        .fetch_one(tx.db())
        .await?;
        Ok(id)
    }
}

struct SaveUpload<'a> {
    id: i64,
    upload: &'a str,
}

impl Command for SaveUpload<'_> {
    const NAME: &'static str = "kernel.save_upload";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let done =
            sqlx::query("UPDATE kernel.file SET upload = $2 WHERE id = $1 AND state = 'sending'")
                .bind(self.id)
                .bind(self.upload)
                .execute(tx.db())
                .await?;
        found(done.rows_affected())
    }
}

struct FinishFile<'a> {
    id: i64,
    media_type: &'a str,
    size: i64,
    fingerprint: &'a [u8],
    /// Only for an image.
    width_and_height: Option<(i32, i32)>,
}

impl Command for FinishFile<'_> {
    const NAME: &'static str = "kernel.finish_file";
    /// Only the caller who began can finish.
    const ACCESS: Access = Access::Public;
    type Output = File;

    async fn run(&self, tx: &mut Tx) -> Result<File, CommandError> {
        let sender = tx.caller().to_string();
        let row: Option<Row> = sqlx::query_as(
            "UPDATE kernel.file SET state = 'sent', upload = NULL, type = $3, size = $4,
                 fingerprint = $5, width = $6, height = $7, unused_since = clock_timestamp()
             WHERE id = $1 AND sender = $2 AND state = 'sending'
             RETURNING id, key, name, type, size, width, height",
        )
        .bind(self.id)
        .bind(sender)
        .bind(self.media_type)
        .bind(self.size)
        .bind(self.fingerprint)
        .bind(self.width_and_height.map(|(width, _)| width))
        .bind(self.width_and_height.map(|(_, height)| height))
        .fetch_optional(tx.db())
        .await?;
        tx.record("kernel.file", self.id, "sent");
        row.map(File::from).ok_or(CommandError::NotFound("file"))
    }
}

struct GiveUpFile {
    id: i64,
}

impl Command for GiveUpFile {
    const NAME: &'static str = "kernel.give_up_file";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = Option<Unused>;

    async fn run(&self, tx: &mut Tx) -> Result<Option<Unused>, CommandError> {
        tx.nothing_to_record();
        let file = sqlx::query_as(
            "UPDATE kernel.file SET state = 'removing' WHERE id = $1 AND state = 'sending'
             RETURNING id, key, upload",
        )
        .bind(self.id)
        .fetch_optional(tx.db())
        .await?;
        Ok(file)
    }
}

struct TakeUnusedFiles;

impl Command for TakeUnusedFiles {
    const NAME: &'static str = "kernel.take_unused_files";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = Vec<Unused>;

    async fn run(&self, tx: &mut Tx) -> Result<Vec<Unused>, CommandError> {
        tx.nothing_to_record();
        // It also takes the files that a stopped clean-up has marked. A row that a command holds is
        // skipped, and one that a command has just used no longer has a time.
        let files: Vec<Unused> = sqlx::query_as(
            "UPDATE kernel.file SET state = 'removing' WHERE id IN (
                 SELECT id FROM kernel.file
                 WHERE unused_since < clock_timestamp() - make_interval(secs => $1)
                 ORDER BY unused_since LIMIT $2 FOR UPDATE SKIP LOCKED)
             RETURNING id, key, upload",
        )
        .bind(KEEP_UNUSED.as_secs_f64())
        .bind(AT_ONCE)
        .fetch_all(tx.db())
        .await?;
        let ids: Vec<_> = files.iter().map(|file| file.id).collect();
        copies::release(tx.db(), &ids).await?;
        Ok(files)
    }
}

struct ForgetFiles<'a> {
    ids: &'a [i64],
}

impl Command for ForgetFiles<'_> {
    const NAME: &'static str = "kernel.forget_files";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let removed: Vec<i64> = sqlx::query_scalar(
            "DELETE FROM kernel.file WHERE id = ANY ($1) AND state = 'removing' RETURNING id",
        )
        .bind(self.ids)
        .fetch_all(tx.db())
        .await?;
        for id in removed {
            tx.record("kernel.file", id, "removed");
        }
        Ok(())
    }
}

fn found(rows: u64) -> Result<(), CommandError> {
    if rows == 0 {
        return Err(CommandError::NotFound("file"));
    }
    Ok(())
}
