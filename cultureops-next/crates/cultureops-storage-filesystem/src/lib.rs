use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct BlobId(String);

impl BlobId {
    pub fn parse(value: &str) -> Result<Self, BlobStoreError> {
        if value.len() != 64
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        {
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
    InvalidSizeLimit,
    BlobTooLarge,
    SizeOverflow,
    UnsafeDirectory,
    CorruptBlob,
}

impl From<std::io::Error> for BlobStoreError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

pub struct FilesystemBlobStore {
    root: PathBuf,
    max_blob_bytes: u64,
}

impl FilesystemBlobStore {
    /// Opens a blob store under an application-private directory supplied by the host.
    pub fn open(root: impl AsRef<Path>, max_blob_bytes: u64) -> Result<Self, BlobStoreError> {
        if max_blob_bytes == 0 {
            return Err(BlobStoreError::InvalidSizeLimit);
        }
        fs::create_dir_all(root.as_ref())?;
        let root = fs::canonicalize(root.as_ref())?;
        ensure_real_directory(&root)?;

        let store = Self {
            root,
            max_blob_bytes,
        };
        ensure_child_directory(&store.root, ".staging")?;
        ensure_child_directory(&store.root, "sha256")?;
        Ok(store)
    }

    pub fn max_blob_bytes(&self) -> u64 {
        self.max_blob_bytes
    }

    /// Streams bytes to a temporary file, hashes them, then links the completed
    /// file into its immutable content-addressed location.
    pub fn put(&self, mut reader: impl Read) -> Result<BlobMetadata, BlobStoreError> {
        let staging = self.root.join(".staging");
        ensure_real_directory(&staging)?;
        let (temporary_path, mut temporary_file) = create_temporary_file(&staging)?;
        let mut temporary = TemporaryFile::new(temporary_path);
        let mut hasher = Sha256::new();
        let mut size_bytes = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];

        loop {
            let read = reader.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            size_bytes = size_bytes
                .checked_add(read as u64)
                .ok_or(BlobStoreError::SizeOverflow)?;
            if size_bytes > self.max_blob_bytes {
                return Err(BlobStoreError::BlobTooLarge);
            }
            hasher.update(&buffer[..read]);
            temporary.write_all(&buffer[..read])?;
        }

        temporary.sync_all()?;
        temporary.close();

        let digest = format!("{:x}", hasher.finalize());
        let id = BlobId::parse(&digest)?;
        let shard = self.shard_directory(&id)?;
        let destination = shard.join(&id.0[2..]);

        match fs::hard_link(temporary.path(), &destination) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let (existing, _) = self.open_verified(&id)?;
                if existing.size_bytes != size_bytes {
                    return Err(BlobStoreError::CorruptBlob);
                }
            }
            Err(error) => return Err(error.into()),
        }

        temporary.remove_now()?;
        Ok(BlobMetadata { id, size_bytes })
    }

    /// Verifies the complete file against its digest before exposing the file handle.
    pub fn open_verified(&self, id: &BlobId) -> Result<(BlobMetadata, File), BlobStoreError> {
        let shard = self.shard_directory(id)?;
        let path = shard.join(&id.0[2..]);
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(BlobStoreError::CorruptBlob);
        }
        if metadata.len() > self.max_blob_bytes {
            return Err(BlobStoreError::BlobTooLarge);
        }

        let mut file = File::open(path)?;
        let mut hasher = Sha256::new();
        let mut size_bytes = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let read = file.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            size_bytes = size_bytes
                .checked_add(read as u64)
                .ok_or(BlobStoreError::SizeOverflow)?;
            if size_bytes > self.max_blob_bytes {
                return Err(BlobStoreError::BlobTooLarge);
            }
            hasher.update(&buffer[..read]);
        }

        let digest = format!("{:x}", hasher.finalize());
        if digest != id.0 || size_bytes != metadata.len() {
            return Err(BlobStoreError::CorruptBlob);
        }
        file.seek(SeekFrom::Start(0))?;
        Ok((
            BlobMetadata {
                id: id.clone(),
                size_bytes,
            },
            file,
        ))
    }

    fn shard_directory(&self, id: &BlobId) -> Result<PathBuf, BlobStoreError> {
        let sha_root = self.root.join("sha256");
        ensure_real_directory(&sha_root)?;
        let shard = sha_root.join(&id.0[..2]);
        ensure_child_directory(&sha_root, &id.0[..2])?;
        Ok(shard)
    }
}

struct TemporaryFile {
    path: PathBuf,
    file: Option<File>,
    exists: bool,
}

impl TemporaryFile {
    fn path(&self) -> &Path {
        &self.path
    }

    fn write_all(&mut self, bytes: &[u8]) -> Result<(), BlobStoreError> {
        self.file
            .as_mut()
            .ok_or_else(|| BlobStoreError::Io("staging file is closed".to_owned()))?
            .write_all(bytes)?;
        Ok(())
    }

    fn sync_all(&self) -> Result<(), BlobStoreError> {
        self.file
            .as_ref()
            .ok_or_else(|| BlobStoreError::Io("staging file is closed".to_owned()))?
            .sync_all()?;
        Ok(())
    }

    fn close(&mut self) {
        self.file.take();
    }

    fn remove_now(&mut self) -> Result<(), BlobStoreError> {
        self.close();
        if self.exists {
            fs::remove_file(&self.path)?;
            self.exists = false;
        }
        Ok(())
    }
}

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        self.close();
        if self.exists {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn create_temporary_file(directory: &Path) -> Result<TemporaryFile, BlobStoreError> {
    for _ in 0..32 {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path = directory.join(format!(".blob-{}-{id}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => {
                return Ok(TemporaryFile {
                    path,
                    file: Some(file),
                    exists: true,
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(BlobStoreError::Io(
        "could not allocate a unique staging file".to_owned(),
    ))
}

fn ensure_child_directory(parent: &Path, child: &str) -> Result<PathBuf, BlobStoreError> {
    let path = parent.join(child);
    match fs::symlink_metadata(&path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(BlobStoreError::UnsafeDirectory);
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            match fs::create_dir(&path) {
                Ok(()) => {}
                Err(create_error) if create_error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(create_error) => return Err(create_error.into()),
            }
            let metadata = fs::symlink_metadata(&path)?;
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(BlobStoreError::UnsafeDirectory);
            }
        }
        Err(error) => return Err(error.into()),
    }
    Ok(path)
}

fn ensure_real_directory(path: &Path) -> Result<(), BlobStoreError> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(BlobStoreError::UnsafeDirectory);
    }
    Ok(())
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
        assert_eq!(
            first.id.as_str(),
            "d66c913eea2a6da7ac575b61cb0710f06e2d53a2842d3dcb052d9bf6e5cfbb3b"
        );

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

        let staging = std::fs::read_dir(root.join(".staging")).unwrap();
        assert_eq!(staging.count(), 0);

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
        assert_eq!(
            BlobId::parse("../secret").err(),
            Some(BlobStoreError::InvalidBlobId)
        );
        assert_eq!(
            BlobId::parse(&"A".repeat(64)).err(),
            Some(BlobStoreError::InvalidBlobId)
        );
        assert_eq!(
            BlobId::parse(&"g".repeat(64)).err(),
            Some(BlobStoreError::InvalidBlobId)
        );
    }

    #[test]
    fn refuses_symlinked_shard_directories() {
        let root = test_root("symlink");
        let outside = test_root("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let store = FilesystemBlobStore::open(&root, 1024).unwrap();
        let metadata = store.put(&b"symlink guard"[..]).unwrap();
        let shard = root.join("sha256").join(&metadata.id.as_str()[..2]);
        std::fs::remove_dir_all(&shard).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &shard).unwrap();

        #[cfg(unix)]
        assert_eq!(
            store.open_verified(&metadata.id).err(),
            Some(BlobStoreError::UnsafeDirectory)
        );

        drop(store);
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(outside);
    }
}
