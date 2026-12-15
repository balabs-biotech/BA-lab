//! Bridges freshly downloaded satellite bytes to device-local content-addressed storage.
//!
//! The returned reference contains only a scene ID, provider asset key, SHA-256
//! digest and byte length. It never contains a filesystem path or signed URL.

use cultureops_storage_filesystem::{BlobId, BlobMetadata, BlobStoreError, FilesystemBlobStore};
use std::fs::File;
use std::io::Read;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoredSatelliteAsset {
    scene_id: String,
    asset_key: String,
    blob_id: BlobId,
    size_bytes: u64,
}

impl StoredSatelliteAsset {
    pub fn scene_id(&self) -> &str {
        &self.scene_id
    }

    pub fn asset_key(&self) -> &str {
        &self.asset_key
    }

    pub fn blob_id(&self) -> &BlobId {
        &self.blob_id
    }

    pub fn size_bytes(&self) -> u64 {
        self.size_bytes
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SatelliteAssetStorageError {
    InvalidSceneId,
    InvalidAssetKey,
    InvalidBlobReference,
    BlobSizeMismatch,
    BlobStore(BlobStoreError),
}

impl From<BlobStoreError> for SatelliteAssetStorageError {
    fn from(error: BlobStoreError) -> Self {
        Self::BlobStore(error)
    }
}

/// Opens a previously referenced blob only after rechecking its SHA-256 and size.
pub fn open_verified_satellite_asset(
    store: &FilesystemBlobStore,
    sha256: &str,
    expected_size_bytes: u64,
) -> Result<(BlobMetadata, File), SatelliteAssetStorageError> {
    let id = BlobId::parse(sha256)
        .map_err(|_| SatelliteAssetStorageError::InvalidBlobReference)?;
    let (metadata, file) = store.open_verified(&id)?;
    if metadata.size_bytes != expected_size_bytes {
        return Err(SatelliteAssetStorageError::BlobSizeMismatch);
    }
    Ok((metadata, file))
}

/// Persists bytes from a completed STAC download and returns a path-free reference.
///
/// SQLite association is intentionally a separate step: a crash after this
/// operation can leave an orphan blob, which must be handled by later GC.
pub fn store_satellite_asset(
    store: &FilesystemBlobStore,
    scene_id: &str,
    asset_key: &str,
    bytes: impl Read,
) -> Result<StoredSatelliteAsset, SatelliteAssetStorageError> {
    if scene_id.trim().is_empty() || scene_id.chars().any(char::is_control) {
        return Err(SatelliteAssetStorageError::InvalidSceneId);
    }
    if asset_key.trim().is_empty() || asset_key.chars().any(char::is_control) {
        return Err(SatelliteAssetStorageError::InvalidAssetKey);
    }

    let metadata = store.put(bytes)?;
    Ok(StoredSatelliteAsset {
        scene_id: scene_id.to_owned(),
        asset_key: asset_key.to_owned(),
        blob_id: metadata.id,
        size_bytes: metadata.size_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ROOT: AtomicU64 = AtomicU64::new(1);

    fn store() -> (FilesystemBlobStore, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "cultureops-satellite-asset-{}-{}",
            std::process::id(),
            NEXT_ROOT.fetch_add(1, Ordering::Relaxed)
        ));
        let store = FilesystemBlobStore::open(&root, 1024).unwrap();
        (store, root)
    }

    #[test]
    fn stores_downloaded_bytes_and_returns_a_stable_path_free_scene_reference() {
        let (store, root) = store();
        let reference = store_satellite_asset(
            &store,
            "sentinel-scene-42",
            "B04",
            Cursor::new(b"raster tile bytes"),
        )
        .unwrap();

        assert_eq!(reference.scene_id(), "sentinel-scene-42");
        assert_eq!(reference.asset_key(), "B04");
        assert_eq!(reference.size_bytes(), 17);
        assert_eq!(reference.blob_id().as_str().len(), 64);

        let (_, mut file) = store.open_verified(reference.blob_id()).unwrap();
        let mut contents = Vec::new();
        file.read_to_end(&mut contents).unwrap();
        assert_eq!(contents, b"raster tile bytes");

        drop(store);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn verified_open_checks_the_reference_size_as_well_as_digest() {
        let (store, root) = store();
        let stored = store_satellite_asset(
            &store,
            "scene-verify",
            "B04",
            Cursor::new(b"verified raster"),
        ).unwrap();

        let (metadata, mut file) = open_verified_satellite_asset(
            &store,
            stored.blob_id().as_str(),
            stored.size_bytes(),
        ).unwrap();
        assert_eq!(&metadata.id, stored.blob_id());
        let mut contents = Vec::new();
        file.read_to_end(&mut contents).unwrap();
        assert_eq!(contents, b"verified raster");

        assert_eq!(
            open_verified_satellite_asset(
                &store,
                stored.blob_id().as_str(),
                stored.size_bytes() + 1,
            ).err(),
            Some(SatelliteAssetStorageError::BlobSizeMismatch)
        );
        drop(store);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_invalid_scene_or_asset_identity_before_writing() {
        let (store, root) = store();
        assert_eq!(
            store_satellite_asset(&store, " ", "B04", Cursor::new(b"bytes")),
            Err(SatelliteAssetStorageError::InvalidSceneId)
        );
        assert_eq!(
            store_satellite_asset(&store, "scene-1", "B04\n", Cursor::new(b"bytes")),
            Err(SatelliteAssetStorageError::InvalidAssetKey)
        );
        assert_eq!(std::fs::read_dir(root.join(".staging")).unwrap().count(), 0);

        drop(store);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn propagates_blob_size_limit_failures() {
        let root =
            std::env::temp_dir().join(format!("cultureops-satellite-limit-{}", std::process::id()));
        let store = FilesystemBlobStore::open(&root, 2).unwrap();
        assert_eq!(
            store_satellite_asset(&store, "scene-1", "B04", Cursor::new(b"large")),
            Err(SatelliteAssetStorageError::BlobStore(
                BlobStoreError::BlobTooLarge
            ))
        );
        drop(store);
        let _ = std::fs::remove_dir_all(root);
    }
}
