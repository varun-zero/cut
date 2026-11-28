//! S3-compatible object storage trait with local filesystem, in-memory mock S3, and
//! AWS SigV4 HTTP PUT backends.

use crate::crypto::{sign_s3_put_v4, S3SigV4Params};
use cut_media::sha256_hex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::future::Future;
use std::path::{Component, Path, PathBuf};
use std::pin::Pin;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Errors returned by [`ObjectStorage`] backends.
#[derive(Debug, Error)]
pub enum StorageError {
    #[error("Invalid object key '{key}': {reason}")]
    InvalidKey { key: String, reason: String },
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("S3 upload error: {0}")]
    Remote(String),
}

/// Metadata for an uploaded render artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadedObject {
    pub bucket: String,
    pub key: String,
    pub url: String,
    pub content_type: String,
    pub size_bytes: u64,
    pub sha256: String,
}

/// Boxed async future alias for [`ObjectStorage`].
pub type StorageFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, StorageError>> + Send + 'a>>;

/// Pluggable S3-compatible object upload backend for `cut-server`.
pub trait ObjectStorage: Send + Sync {
    fn put_object<'a>(
        &'a self,
        key: &'a str,
        content_type: &'a str,
        bytes: Vec<u8>,
    ) -> StorageFuture<'a, UploadedObject>;
}

/// Validates and sanitizes an object key so path traversal (`..`, NUL, backslashes, leading `/`)
/// is unconditionally blocked.
pub fn validate_object_key(key: &str) -> Result<String, StorageError> {
    if key.is_empty() || key.len() > 512 {
        return Err(StorageError::InvalidKey {
            key: key.to_string(),
            reason: "key must be 1..=512 bytes".into(),
        });
    }
    if key.starts_with('/') || key.contains('\\') || key.contains('\0') {
        return Err(StorageError::InvalidKey {
            key: key.to_string(),
            reason: "leading slash, backslash, and NUL bytes are forbidden".into(),
        });
    }
    let path = Path::new(key);
    for comp in path.components() {
        match comp {
            Component::Normal(_) => {}
            _ => {
                return Err(StorageError::InvalidKey {
                    key: key.to_string(),
                    reason: "path traversal or root component is forbidden".into(),
                });
            }
        }
    }
    Ok(key.to_string())
}

/// Local filesystem object storage with strict directory confinement.
pub struct LocalFsObjectStorage {
    root_dir: PathBuf,
    bucket: String,
    public_base_url: String,
}

impl LocalFsObjectStorage {
    pub fn new(
        root_dir: impl Into<PathBuf>,
        bucket: impl Into<String>,
        public_base_url: impl Into<String>,
    ) -> Result<Self, StorageError> {
        let root_dir = root_dir.into();
        std::fs::create_dir_all(&root_dir)?;
        Ok(Self {
            root_dir,
            bucket: bucket.into(),
            public_base_url: public_base_url.into(),
        })
    }

    #[must_use]
    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }
}

impl ObjectStorage for LocalFsObjectStorage {
    fn put_object<'a>(
        &'a self,
        key: &'a str,
        content_type: &'a str,
        bytes: Vec<u8>,
    ) -> StorageFuture<'a, UploadedObject> {
        Box::pin(async move {
            let safe_key = validate_object_key(key)?;
            let target = self.root_dir.join(&safe_key);
            if let Some(parent) = target.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            let sha256 = sha256_hex(&bytes);
            let size_bytes = bytes.len() as u64;
            tokio::fs::write(&target, &bytes).await?;
            let url = format!(
                "{}/{}/{}",
                self.public_base_url.trim_end_matches('/'),
                self.bucket,
                safe_key
            );
            Ok(UploadedObject {
                bucket: self.bucket.clone(),
                key: safe_key,
                url,
                content_type: content_type.to_string(),
                size_bytes,
                sha256,
            })
        })
    }
}

/// Deterministic in-memory mock S3 backend for integration testing without external cloud creds.
pub struct InMemoryMockS3Storage {
    bucket: String,
    objects: Mutex<BTreeMap<String, (String, Vec<u8>)>>,
}

impl InMemoryMockS3Storage {
    #[must_use]
    pub fn new(bucket: impl Into<String>) -> Self {
        Self {
            bucket: bucket.into(),
            objects: Mutex::new(BTreeMap::new()),
        }
    }

    /// Reads back an uploaded object's `(content_type, bytes)` for verification in tests.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<(String, Vec<u8>)> {
        self.objects
            .lock()
            .expect("mock s3 lock poisoned")
            .get(key)
            .cloned()
    }

    /// Lists all keys stored in the mock bucket.
    #[must_use]
    pub fn list_keys(&self) -> Vec<String> {
        self.objects
            .lock()
            .expect("mock s3 lock poisoned")
            .keys()
            .cloned()
            .collect()
    }
}

impl ObjectStorage for InMemoryMockS3Storage {
    fn put_object<'a>(
        &'a self,
        key: &'a str,
        content_type: &'a str,
        bytes: Vec<u8>,
    ) -> StorageFuture<'a, UploadedObject> {
        Box::pin(async move {
            let safe_key = validate_object_key(key)?;
            let sha256 = sha256_hex(&bytes);
            let size_bytes = bytes.len() as u64;
            self.objects
                .lock()
                .expect("mock s3 lock poisoned")
                .insert(safe_key.clone(), (content_type.to_string(), bytes));
            Ok(UploadedObject {
                bucket: self.bucket.clone(),
                key: safe_key.clone(),
                url: format!("s3://{}/{}", self.bucket, safe_key),
                content_type: content_type.to_string(),
                size_bytes,
                sha256,
            })
        })
    }
}

/// Real S3-compatible HTTP PUT storage backend using AWS Signature Version 4 (e.g. MinIO,
/// LocalStack, Ceph RGW, or an internal TLS-terminating S3 proxy).
#[derive(Debug, Clone)]
pub struct S3HttpObjectStorage {
    pub endpoint_host_port: String,
    pub bucket: String,
    pub region: String,
    pub access_key_id: String,
    pub secret_access_key: String,
}

impl ObjectStorage for S3HttpObjectStorage {
    fn put_object<'a>(
        &'a self,
        key: &'a str,
        content_type: &'a str,
        bytes: Vec<u8>,
    ) -> StorageFuture<'a, UploadedObject> {
        Box::pin(async move {
            let safe_key = validate_object_key(key)?;
            let canonical_uri = format!("/{}/{}", self.bucket, safe_key);
            let (amz_date, date_stamp) = current_amz_timestamps();
            let sig = sign_s3_put_v4(&S3SigV4Params {
                access_key_id: &self.access_key_id,
                secret_access_key: &self.secret_access_key,
                region: &self.region,
                host: &self.endpoint_host_port,
                canonical_uri: &canonical_uri,
                amz_date: &amz_date,
                date_stamp: &date_stamp,
                payload: &bytes,
            });

            let mut stream = TcpStream::connect(&self.endpoint_host_port)
                .await
                .map_err(|e| StorageError::Remote(format!("Connect failed: {e}")))?;

            let req_head = format!(
                "PUT {canonical_uri} HTTP/1.1\r\n\
                 Host: {}\r\n\
                 Content-Type: {content_type}\r\n\
                 Content-Length: {}\r\n\
                 x-amz-content-sha256: {}\r\n\
                 x-amz-date: {}\r\n\
                 Authorization: {}\r\n\
                 Connection: close\r\n\r\n",
                self.endpoint_host_port,
                bytes.len(),
                sig.payload_sha256,
                sig.amz_date,
                sig.authorization
            );
            stream.write_all(req_head.as_bytes()).await?;
            stream.write_all(&bytes).await?;
            stream.flush().await?;

            let mut resp = Vec::new();
            stream.read_to_end(&mut resp).await?;
            let resp_text = String::from_utf8_lossy(&resp);
            let status_line = resp_text.lines().next().unwrap_or("");
            if !status_line.contains(" 200 ")
                && !status_line.contains(" 201 ")
                && !status_line.contains(" 204 ")
            {
                return Err(StorageError::Remote(format!(
                    "S3 PUT failed with status: {status_line}"
                )));
            }

            Ok(UploadedObject {
                bucket: self.bucket.clone(),
                key: safe_key.clone(),
                url: format!("http://{}{}", self.endpoint_host_port, canonical_uri),
                content_type: content_type.to_string(),
                size_bytes: bytes.len() as u64,
                sha256: sig.payload_sha256,
            })
        })
    }
}

fn current_amz_timestamps() -> (String, String) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Civil date conversion from UNIX epoch days (Howard Hinnant algorithm)
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    let date_stamp = format!("{year:04}{m:02}{d:02}");
    let amz_date = format!("{date_stamp}T{hh:02}{mm:02}{ss:02}Z");
    (amz_date, date_stamp)
}
