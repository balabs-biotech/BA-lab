use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BlobId(String);

impl BlobId {
    pub fn parse(value: &str) -> Result<Self, BlobStoreError> {
        if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()) {
            return Err(BlobStoreError::InvalidBlobId);
        }
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BlobMetadata {
    pub id: BlobId,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BlobStoreError {
    Io(String),
    InvalidBlobId,
    BlobTooLarge,
    CorruptBlob,
    Unsupported,
}

pub struct FilesystemBlobStore;

impl FilesystemBlobStore {
    pub fn open(_root: impl AsRef<Path>, _max_blob_bytes: u64) -> Result<Self, BlobStoreError> {
        Ok(Self)
    }

    pub fn put(&self, _reader: impl Read) -> Result<BlobMetadata, BlobStoreError> {
        Err(BlobStoreError::Unsupported)
    }

    pub fn open_verified(&self, _id: &BlobId) -> Result<(BlobMetadata, File), BlobStoreError> {
        Err(BlobStoreError::Unsupported)
    }
}

impl From<io::Error> for BlobStoreError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{BlobId, BlobStoreError, FilesystemBlobStore};
    use std::io::Read;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ROOT: AtomicU64 = AtomicU64::new(1);

    fn test_root(label: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-blob-{label}-{}-{}",
            std::process::id(),
            NEXT_ROOT.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn stores_content_by_sha256_and_deduplicates_identical_bytes() {
        let root = test_root("dedup");
        let store = FilesystemBlobStore::open(&root, 1024).unwrap();

        let first = store.put(&b"satellite raster bytes"[..]).unwrap();
        let second = store.put(&b"satellite raster bytes"[..]).unwrap();

        assert_eq!(first, second);
        assert_eq!(first.id.as_str(), "b8d3d9b8b6d4d7d1f52c9f8d2f1d2e4a6f8c9d0e1a2b3c4d5e6f708192a3b4c5");

        let (metadata, mut file) = store.open_verified(&first.id).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        assert_eq!(metadata.size_bytes, bytes.len() as u64);
        assert_eq!(bytes, b"satellite raster bytes");

        drop(store);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_a_blob_larger_than_the_configured_limit_without_persisting_it() {
        let root = test_root("limit");
        let store = FilesystemBlobStore::open(&root, 4).unwrap();

        assert_eq!(store.put(&b"12345"[..]), Err(BlobStoreError::BlobTooLarge));

        drop(store);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn refuses_to_return_a_blob_whose_contents_no_longer_match_its_digest() {
        let root = test_root("tamper");
        let store = FilesystemBlobStore::open(&root, 1024).unwrap();
        let metadata = store.put(&b"original"[..]).unwrap();
        let blob_path = root
            .join("sha256")
            .join(&metadata.id.as_str()[..2])
            .join(&metadata.id.as_str()[2..]);
        std::fs::write(blob_path, b"tampered").unwrap();

        assert_eq!(
            store.open_verified(&metadata.id).err(),
            Some(BlobStoreError::CorruptBlob)
        );

        drop(store);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn blob_ids_reject_path_traversal_and_noncanonical_hex() {
        assert_eq!(BlobId::parse("../secret").err(), Some(BlobStoreError::InvalidBlobId));
        assert_eq!(BlobId::parse(&"A".repeat(64)).err(), Some(BlobStoreError::InvalidBlobId));
        assert_eq!(BlobId::parse(&"g".repeat(64)).err(), Some(BlobStoreError::InvalidBlobId));
    }
}
