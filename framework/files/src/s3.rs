use std::ops::Range;
use std::time::{Duration, SystemTime};

use bytes::{Bytes, BytesMut};
use futures_util::{StreamExt, TryStreamExt};
use object_store::aws::{AmazonS3, AmazonS3Builder};
use object_store::multipart::{MultipartStore, PartId};
use object_store::path::Path;
use object_store::{ClientOptions, Error, GetOptions, ObjectStore, ObjectStoreExt, RetryConfig};

use crate::storage::{ByteStream, InvalidStorage, SaveUpload, StorageError, TEST};

/// The smallest part that S3 allows. All parts except the last have this size, because Cloudflare R2
/// needs that. A file of 1 GB has 205 parts, and 10,000 are allowed.
const PART: usize = 5 * 1024 * 1024;

/// Storage that follows the rules of Amazon S3.
#[derive(Clone, Debug)]
pub(crate) struct S3 {
    client: AmazonS3,
    folder: Path,
    name: String,
}

impl S3 {
    /// `address` is the part after `s3://`. The password and the region come from the environment.
    pub(crate) fn new(address: &str, endpoint: Option<&str>) -> Result<Self, InvalidStorage> {
        let (bucket, folder) = address.split_once('/').unwrap_or((address, ""));
        let allowed = |c: char| c.is_ascii_alphanumeric() || "-._".contains(c);
        // Somebody may write the password into the address, so the message does not repeat it.
        if bucket.is_empty() || !bucket.chars().all(allowed) {
            return Err(InvalidStorage::Address);
        }
        let folder = Path::parse(folder.trim_end_matches('/'));
        let folder = folder.map_err(|_| InvalidStorage::Address)?;
        use_ring();
        let options = ClientOptions::new()
            .with_connect_timeout(Duration::from_secs(5))
            .with_timeout(Duration::from_secs(60 * 60))
            .with_read_timeout(Duration::from_secs(30))
            .with_allow_http(endpoint.is_some_and(|endpoint| endpoint.starts_with("http://")));
        let retry = RetryConfig {
            max_retries: 3,
            retry_timeout: Duration::from_secs(20),
            ..RetryConfig::default()
        };
        let mut builder = AmazonS3Builder::from_env()
            .with_bucket_name(bucket)
            // Not every provider can remove many files with one request, and we remove one at a time.
            .with_disable_bulk_delete(true)
            .with_client_options(options)
            .with_retry(retry);
        if let Some(endpoint) = endpoint {
            builder = builder.with_endpoint(endpoint);
        }
        let client = builder.build().map_err(|_| InvalidStorage::Settings)?;
        Ok(Self {
            client,
            folder,
            name: format!("s3://{address}"),
        })
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    fn path(&self, key: &str) -> Path {
        self.folder.clone().join(key)
    }

    pub(crate) fn write(&self, key: &str) -> S3Writer {
        S3Writer {
            client: self.client.clone(),
            path: self.path(key),
            part: new_part(),
            upload: None,
        }
    }

    pub(crate) async fn read(
        &self,
        key: &str,
        range: Range<u64>,
    ) -> Result<ByteStream, StorageError> {
        let options = GetOptions::new().with_range(Some(range));
        let found = self.client.get_opts(&self.path(key), options).await?;
        Ok(found.into_stream().map_err(StorageError::from).boxed())
    }

    pub(crate) async fn size(&self, key: &str) -> Result<Option<u64>, StorageError> {
        match self.client.head(&self.path(key)).await {
            Ok(found) => Ok(Some(found.size)),
            Err(Error::NotFound { .. }) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// First the unfinished upload, so that it cannot be finished afterwards.
    pub(crate) async fn remove(&self, key: &str, upload: Option<&str>) -> Result<(), StorageError> {
        let path = self.path(key);
        if let Some(upload) = upload {
            let cancelled = self.client.abort_multipart(&path, &upload.to_owned()).await;
            ignore_missing(cancelled)?;
        }
        ignore_missing(self.client.delete(&path).await)
    }

    pub(crate) async fn remove_tests(&self, before: SystemTime) -> Result<(), StorageError> {
        // The names of all other files come before these, so it does not go through the whole storage.
        let mut files = self
            .client
            .list_with_offset(Some(&self.folder), &self.path(TEST));
        while let Some(file) = files.try_next().await? {
            let is_test = file
                .location
                .filename()
                .is_some_and(|name| name.starts_with(TEST));
            if is_test && SystemTime::from(file.last_modified) < before {
                ignore_missing(self.client.delete(&file.location).await)?;
            }
        }
        Ok(())
    }
}

/// The library for HTTPS needs a choice. An error means that somebody has chosen before.
#[allow(
    deprecated,
    reason = "it has no post-quantum encryption, but the connection to PostgreSQL uses it too, and a \
              second library for encryption would be large. Change both together"
)]
pub(crate) fn use_ring() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

fn ignore_missing(result: Result<(), Error>) -> Result<(), StorageError> {
    match result {
        Ok(()) | Err(Error::NotFound { .. }) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// Collects one part and sends it before the next, so that many uploads need little memory.
pub(crate) struct S3Writer {
    client: AmazonS3,
    path: Path,
    part: BytesMut,
    upload: Option<(String, Vec<PartId>)>,
}

/// All of it at once, because growing step by step needs many times more memory. A small file does not
/// use the rest, and the operating system gives memory only when it is used.
fn new_part() -> BytesMut {
    BytesMut::with_capacity(PART)
}

impl S3Writer {
    pub(crate) async fn write(
        &mut self,
        mut bytes: Bytes,
        save: &impl SaveUpload,
    ) -> Result<(), StorageError> {
        while self.part.len() + bytes.len() > PART {
            let rest = bytes.split_off(PART - self.part.len());
            self.part.extend_from_slice(&bytes);
            self.send_part(save).await?;
            bytes = rest;
        }
        self.part.extend_from_slice(&bytes);
        Ok(())
    }

    async fn send_part(&mut self, save: &impl SaveUpload) -> Result<(), StorageError> {
        let part = std::mem::take(&mut self.part).freeze();
        let (upload, parts) = match &mut self.upload {
            Some(upload) => upload,
            none => {
                let id = self.client.create_multipart(&self.path).await?;
                // Before the first part, so that a clean-up can cancel it after a crash.
                save.save(&id).await?;
                none.insert((id, Vec::new()))
            }
        };
        let sent = self
            .client
            .put_part(&self.path, upload, parts.len(), part.clone().into())
            .await?;
        parts.push(sent);
        // The same memory for the next part. If the client still holds it, a new one.
        self.part = part.try_into_mut().unwrap_or_else(|_| new_part());
        self.part.clear();
        Ok(())
    }

    pub(crate) async fn finish(mut self, save: &impl SaveUpload) -> Result<(), StorageError> {
        if self.upload.is_none() {
            let part = self.part.freeze();
            self.client.put(&self.path, part.into()).await?;
            return Ok(());
        }
        self.send_part(save).await?;
        if let Some((upload, parts)) = self.upload {
            self.client
                .complete_multipart(&self.path, &upload, parts)
                .await?;
        }
        Ok(())
    }
}

impl From<Error> for StorageError {
    fn from(error: Error) -> Self {
        match error {
            Error::NotFound { .. } => Self::Missing,
            // It has the address and the answer of the storage, but no password.
            other => Self::Failed(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Nowhere;

    #[tokio::test]
    async fn only_old_tests_are_removed() {
        let endpoint = std::env::var("ECOMMINUX_TEST_S3").expect("these tests need an S3 server");
        let time = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let s3 = S3::new(&format!("test/old-tests-{time}"), Some(&endpoint)).unwrap();
        let (test, file) = ("test-0123456789abcdef", "0123456789abcdef0123456789abcdef");
        for key in [test, file] {
            let mut writer = s3.write(key);
            writer.write(Bytes::from("x"), &Nowhere).await.unwrap();
            writer.finish(&Nowhere).await.unwrap();
        }
        let hour = Duration::from_secs(3600);
        s3.remove_tests(SystemTime::now() - hour).await.unwrap();
        assert_eq!(s3.size(test).await.unwrap(), Some(1));
        s3.remove_tests(SystemTime::now() + hour).await.unwrap();
        assert_eq!(s3.size(test).await.unwrap(), None);
        assert_eq!(s3.size(file).await.unwrap(), Some(1));
    }
}
