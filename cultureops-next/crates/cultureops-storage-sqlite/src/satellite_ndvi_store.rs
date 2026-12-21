//! Typed SQLite persistence for derived Sentinel-2 NDVI products.
use crate::{SqliteStorageError, SqliteTransaction};
use cultureops_green_tech::{
    summarize_ndvi_trend, SatelliteNdviChangeRecord, SatelliteNdviProduct, SatelliteNdviTrend,
    SATELLITE_NDVI_CHANGE_ALGORITHM_VERSION,
};
use serde_json::{json, Value};

const RECORD_TYPE: &str = "green-tech.satellite-ndvi.v1";
const CHANGE_RECORD_TYPE: &str = "green-tech.satellite-ndvi-change.v1";

fn satellite_ndvi_change_record_key(earlier_scene_id: &str, later_scene_id: &str) -> String {
    serde_json::to_string(&(earlier_scene_id, later_scene_id))
        .expect("serializing a pair of strings cannot fail")
}

impl SqliteTransaction {
    /// Persists an NDVI summary only when its referenced scene evidence exists
    /// in the same user/organization scope and both band assets belong to it.
    pub fn put_satellite_ndvi_product(
        &mut self,
        product: &SatelliteNdviProduct,
    ) -> Result<(), SqliteStorageError> {
        let evidence = self
            .load_satellite_scene_evidence(product.scene_id())?
            .ok_or(SqliteStorageError::InvalidStoredSatelliteNdvi)?;
        let validated = if product.red_asset_key() == product.nir_asset_key() {
            SatelliteNdviProduct::new_from_shared_asset(
                &evidence,
                product.red_asset_key(),
                product.red_band_id(),
                product.nir_band_id(),
                product.valid_pixels(),
                product.no_data_pixels(),
                product.zero_reflectance_pixels(),
                product.minimum(),
                product.maximum(),
                product.mean(),
            )
        } else {
            SatelliteNdviProduct::new(
                &evidence,
                product.red_asset_key(),
                product.nir_asset_key(),
                product.valid_pixels(),
                product.no_data_pixels(),
                product.zero_reflectance_pixels(),
                product.minimum(),
                product.maximum(),
                product.mean(),
            )
        }
        .map_err(|_| SqliteStorageError::InvalidStoredSatelliteNdvi)?;
        if validated.acquired_at() != product.acquired_at()
            || validated.algorithm_version() != product.algorithm_version()
        {
            return Err(SqliteStorageError::InvalidStoredSatelliteNdvi);
        }
        let payload = json!({
            "schema_version": 2,
            "scene_id": validated.scene_id(),
            "acquired_at": validated.acquired_at(),
            "red_asset_key": validated.red_asset_key(),
            "nir_asset_key": validated.nir_asset_key(),
            "red_band_id": validated.red_band_id(),
            "nir_band_id": validated.nir_band_id(),
            "valid_pixels": validated.valid_pixels(),
            "no_data_pixels": validated.no_data_pixels(),
            "zero_reflectance_pixels": validated.zero_reflectance_pixels(),
            "minimum": validated.minimum(),
            "maximum": validated.maximum(),
            "mean": validated.mean(),
            "algorithm_version": validated.algorithm_version(),
        })
        .to_string();
        // A replacement product must not inherit quality provenance from an older calculation.
        self.connection.execute(
            "DELETE FROM local_records WHERE user_id = ?1 AND organization_id = ?2 AND record_type = ?3 AND record_id = ?4",
            rusqlite::params![self.user_id, self.organization_id, "green-tech.modis-ndvi-quality.v1", validated.scene_id()],
        )?;
        self.upsert_record(RECORD_TYPE, validated.scene_id(), &payload)
    }

    /// Lists validated NDVI products in acquisition order within this transaction's scope.
    /// Every product is reloaded against its durable scene evidence before being returned.
    pub fn list_satellite_ndvi_products_chronological(
        &self,
    ) -> Result<Vec<SatelliteNdviProduct>, SqliteStorageError> {
        let records = self.list_records(RECORD_TYPE)?;
        let mut products = records
            .into_iter()
            .map(|(record_id, _)| {
                let product = self
                    .load_satellite_ndvi_product(&record_id)?
                    .ok_or(SqliteStorageError::InvalidStoredSatelliteNdvi)?;
                if product.scene_id() != record_id {
                    return Err(SqliteStorageError::InvalidStoredSatelliteNdvi);
                }
                Ok(product)
            })
            .collect::<Result<Vec<_>, SqliteStorageError>>()?;
        products.sort_by(|left, right| {
            left.acquired_at()
                .cmp(&right.acquired_at())
                .then_with(|| left.scene_id().cmp(right.scene_id()))
        });
        Ok(products)
    }

    /// Summarizes the scoped, provenance-validated NDVI history in acquisition order.
    /// Returns None until at least two compatible acquisitions are available.
    pub fn summarize_satellite_ndvi_trend_chronological(
        &self,
    ) -> Result<Option<SatelliteNdviTrend>, SqliteStorageError> {
        let products = self.list_satellite_ndvi_products_chronological()?;
        if products.len() < 2 {
            return Ok(None);
        }
        summarize_ndvi_trend(&products)
            .map(Some)
            .map_err(|_| SqliteStorageError::InvalidStoredSatelliteNdvi)
    }

    /// Loads and revalidates an NDVI summary against its durable scene evidence.
    pub fn load_satellite_ndvi_product(
        &self,
        scene_id: &str,
    ) -> Result<Option<SatelliteNdviProduct>, SqliteStorageError> {
        let Some(payload) = self.get_record(RECORD_TYPE, scene_id)? else {
            return Ok(None);
        };
        let value: Value = serde_json::from_str(&payload)
            .map_err(|_| SqliteStorageError::InvalidStoredSatelliteNdvi)?;
        let invalid = || SqliteStorageError::InvalidStoredSatelliteNdvi;
        let schema_version = value
            .get("schema_version")
            .and_then(Value::as_u64)
            .ok_or_else(invalid)?;
        if schema_version != 1 && schema_version != 2 {
            return Err(invalid());
        }
        let stored_scene_id = value
            .get("scene_id")
            .and_then(Value::as_str)
            .ok_or_else(invalid)?;
        if stored_scene_id != scene_id {
            return Err(invalid());
        }
        let evidence = self
            .load_satellite_scene_evidence(scene_id)?
            .ok_or_else(invalid)?;
        let acquired_at = value
            .get("acquired_at")
            .and_then(Value::as_i64)
            .ok_or_else(invalid)?;
        let red_asset_key = value
            .get("red_asset_key")
            .and_then(Value::as_str)
            .ok_or_else(invalid)?;
        let nir_asset_key = value
            .get("nir_asset_key")
            .and_then(Value::as_str)
            .ok_or_else(invalid)?;
        let count = |key: &str| -> Result<usize, SqliteStorageError> {
            let value = value.get(key).and_then(Value::as_u64).ok_or_else(invalid)?;
            usize::try_from(value).map_err(|_| invalid())
        };
        let number = |key: &str| -> Result<f64, SqliteStorageError> {
            value.get(key).and_then(Value::as_f64).ok_or_else(invalid)
        };
        let algorithm_version = value
            .get("algorithm_version")
            .and_then(Value::as_str)
            .ok_or_else(invalid)?;
        let valid_pixels = count("valid_pixels")?;
        let no_data_pixels = count("no_data_pixels")?;
        let zero_reflectance_pixels = count("zero_reflectance_pixels")?;
        let minimum = number("minimum")?;
        let maximum = number("maximum")?;
        let mean = number("mean")?;
        let product = if schema_version == 2 {
            let red_band_id = value
                .get("red_band_id")
                .and_then(Value::as_str)
                .ok_or_else(invalid)?;
            let nir_band_id = value
                .get("nir_band_id")
                .and_then(Value::as_str)
                .ok_or_else(invalid)?;
            if red_asset_key == nir_asset_key {
                SatelliteNdviProduct::new_from_shared_asset(
                    &evidence,
                    red_asset_key,
                    red_band_id,
                    nir_band_id,
                    valid_pixels,
                    no_data_pixels,
                    zero_reflectance_pixels,
                    minimum,
                    maximum,
                    mean,
                )
            } else {
                SatelliteNdviProduct::new(
                    &evidence,
                    red_asset_key,
                    nir_asset_key,
                    valid_pixels,
                    no_data_pixels,
                    zero_reflectance_pixels,
                    minimum,
                    maximum,
                    mean,
                )
            }
        } else {
            SatelliteNdviProduct::new(
                &evidence,
                red_asset_key,
                nir_asset_key,
                valid_pixels,
                no_data_pixels,
                zero_reflectance_pixels,
                minimum,
                maximum,
                mean,
            )
        }
        .map_err(|_| invalid())?;
        if product.acquired_at() != acquired_at
            || product.algorithm_version() != algorithm_version
            || (schema_version == 2
                && (value.get("red_band_id").and_then(Value::as_str)
                    != Some(product.red_band_id())
                    || value.get("nir_band_id").and_then(Value::as_str)
                        != Some(product.nir_band_id())))
        {
            return Err(invalid());
        }
        Ok(Some(product))
    }

    /// Stores only the geospatial grid and aggregate classifications, never raster samples.
    /// Both scene evidences must exist in this scoped transaction and match the timestamps.
    pub fn put_satellite_ndvi_change_record(
        &mut self,
        record: &SatelliteNdviChangeRecord,
    ) -> Result<(), SqliteStorageError> {
        let invalid = || SqliteStorageError::InvalidStoredSatelliteNdvi;
        let earlier = self
            .load_satellite_scene_evidence(record.earlier_scene_id())?
            .ok_or_else(invalid)?;
        let later = self
            .load_satellite_scene_evidence(record.later_scene_id())?
            .ok_or_else(invalid)?;
        if earlier.scene().acquired_at() != record.earlier_acquired_at()
            || later.scene().acquired_at() != record.later_acquired_at()
        {
            return Err(invalid());
        }
        let key =
            satellite_ndvi_change_record_key(record.earlier_scene_id(), record.later_scene_id());
        let payload = json!({
            "schema_version": 1,
            "earlier_scene_id": record.earlier_scene_id(),
            "earlier_acquired_at": record.earlier_acquired_at(),
            "later_scene_id": record.later_scene_id(),
            "later_acquired_at": record.later_acquired_at(),
            "crs": record.crs(),
            "width": record.width(),
            "height": record.height(),
            "affine_transform": record.affine_transform(),
            "stable_threshold": record.stable_threshold(),
            "algorithm_version": record.algorithm_version(),
            "improved_pixels": record.improved_pixels(),
            "degraded_pixels": record.degraded_pixels(),
            "stable_pixels": record.stable_pixels(),
            "no_data_pixels": record.no_data_pixels()
        })
        .to_string();
        self.put_record(CHANGE_RECORD_TYPE, &key, &payload)
    }

    /// Lists compact change records by later acquisition time, revalidating both scene proofs.
    pub fn list_satellite_ndvi_change_records_chronological(
        &self,
    ) -> Result<Vec<SatelliteNdviChangeRecord>, SqliteStorageError> {
        let invalid = || SqliteStorageError::InvalidStoredSatelliteNdvi;
        let stored = self.list_records(CHANGE_RECORD_TYPE)?;
        let mut records = stored
            .into_iter()
            .map(|(record_id, payload)| {
                let value: Value = serde_json::from_str(&payload).map_err(|_| invalid())?;
                let earlier_scene_id = value
                    .get("earlier_scene_id")
                    .and_then(Value::as_str)
                    .ok_or_else(invalid)?;
                let later_scene_id = value
                    .get("later_scene_id")
                    .and_then(Value::as_str)
                    .ok_or_else(invalid)?;
                let expected_id =
                    satellite_ndvi_change_record_key(earlier_scene_id, later_scene_id);
                let legacy_id = format!("{earlier_scene_id}::{later_scene_id}");
                if record_id != expected_id && record_id != legacy_id {
                    return Err(invalid());
                }
                self.load_satellite_ndvi_change_record(earlier_scene_id, later_scene_id)?
                    .ok_or_else(invalid)
            })
            .collect::<Result<Vec<_>, SqliteStorageError>>()?;
        records.sort_by(|left, right| {
            left.later_acquired_at()
                .cmp(&right.later_acquired_at())
                .then_with(|| left.earlier_scene_id().cmp(right.earlier_scene_id()))
                .then_with(|| left.later_scene_id().cmp(right.later_scene_id()))
        });
        Ok(records)
    }

    /// Loads a compact change record and revalidates both source scene proofs.
    pub fn load_satellite_ndvi_change_record(
        &self,
        earlier_scene_id: &str,
        later_scene_id: &str,
    ) -> Result<Option<SatelliteNdviChangeRecord>, SqliteStorageError> {
        let structured_key = satellite_ndvi_change_record_key(earlier_scene_id, later_scene_id);
        let legacy_key = format!("{earlier_scene_id}::{later_scene_id}");
        let payload = self
            .get_record(CHANGE_RECORD_TYPE, &structured_key)?
            .or(self.get_record(CHANGE_RECORD_TYPE, &legacy_key)?);
        let Some(payload) = payload else {
            return Ok(None);
        };
        let invalid = || SqliteStorageError::InvalidStoredSatelliteNdvi;
        let value: Value = serde_json::from_str(&payload)
            .map_err(|_| SqliteStorageError::InvalidStoredSatelliteNdvi)?;
        if value.get("schema_version").and_then(Value::as_u64) != Some(1)
            || value.get("earlier_scene_id").and_then(Value::as_str) != Some(earlier_scene_id)
            || value.get("later_scene_id").and_then(Value::as_str) != Some(later_scene_id)
        {
            return Err(invalid());
        }
        let earlier = self
            .load_satellite_scene_evidence(earlier_scene_id)?
            .ok_or_else(invalid)?;
        let later = self
            .load_satellite_scene_evidence(later_scene_id)?
            .ok_or_else(invalid)?;
        let earlier_acquired_at = value
            .get("earlier_acquired_at")
            .and_then(Value::as_i64)
            .ok_or_else(invalid)?;
        let later_acquired_at = value
            .get("later_acquired_at")
            .and_then(Value::as_i64)
            .ok_or_else(invalid)?;
        if earlier.scene().acquired_at() != earlier_acquired_at
            || later.scene().acquired_at() != later_acquired_at
        {
            return Err(invalid());
        }
        let string = |key: &str| value.get(key).and_then(Value::as_str).ok_or_else(invalid);
        let count = |key: &str| -> Result<usize, SqliteStorageError> {
            let raw = value.get(key).and_then(Value::as_u64).ok_or_else(invalid)?;
            usize::try_from(raw).map_err(|_| invalid())
        };
        let width = count("width")?;
        let height = count("height")?;
        let transform_values = value
            .get("affine_transform")
            .and_then(Value::as_array)
            .filter(|values| values.len() == 6)
            .ok_or_else(invalid)?;
        let mut transform = [0.0; 6];
        for (index, coordinate) in transform_values.iter().enumerate() {
            transform[index] = coordinate.as_f64().ok_or_else(invalid)?;
        }
        let stable_threshold = value
            .get("stable_threshold")
            .and_then(Value::as_f64)
            .ok_or_else(invalid)?;
        let algorithm_version = value
            .get("algorithm_version")
            .and_then(Value::as_str)
            .unwrap_or(SATELLITE_NDVI_CHANGE_ALGORITHM_VERSION);
        let record = SatelliteNdviChangeRecord::new(
            earlier_scene_id,
            earlier_acquired_at,
            later_scene_id,
            later_acquired_at,
            string("crs")?,
            width,
            height,
            transform,
            stable_threshold,
            count("improved_pixels")?,
            count("degraded_pixels")?,
            count("stable_pixels")?,
            count("no_data_pixels")?,
        )
        .map_err(|_| invalid())?;
        if record.algorithm_version() != algorithm_version {
            return Err(invalid());
        }
        Ok(Some(record))
    }
}

// Tests for scoped persistence of derived Sentinel-2 NDVI products.

#[cfg(test)]
mod tests {
    use crate::SqliteLocalStore;
    use cultureops_core::{
        ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId, RequestId,
        UserId,
    };
    use cultureops_green_tech::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteNdviProduct, SatelliteScene,
        SatelliteSceneEvidence,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    fn path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-satellite-ndvi-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn scope() -> LocalStorageScope {
        LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse("ndvi-user").unwrap(),
            OrganizationId::parse("ndvi-org").unwrap(),
            RequestId::parse("ndvi-test").unwrap(),
        ))
    }

    fn evidence() -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            "ndvi-scene-1",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_000_000,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/ndvi-scene-1",
        )
        .unwrap();
        SatelliteSceneEvidence::new(
            scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B04",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B08",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
            ],
        )
        .unwrap()
    }

    struct FixtureStacTransport {
        response: String,
    }

    impl cultureops_application_adapters::StacHttpTransport for FixtureStacTransport {
        fn post_json(&self, _url: &str, _body: &str) -> Result<String, String> {
            Ok(self.response.clone())
        }

        fn get_json(&self, _url: &str) -> Result<String, String> {
            Err("unexpected GET".to_owned())
        }
    }

    #[test]
    fn ndvi_product_round_trips_with_scene_provenance_in_scoped_sqlite() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let scope = scope();
        let evidence = evidence();
        let product =
            SatelliteNdviProduct::new(&evidence, "B04", "B08", 80, 10, 2, -0.2, 0.8, 0.35).unwrap();

        let mut write = store.begin_local(&scope).unwrap();
        write.put_satellite_scene_evidence(&evidence).unwrap();
        write.put_satellite_ndvi_product(&product).unwrap();
        write.commit().unwrap();

        let read = store.begin_local(&scope).unwrap();
        let restored = read
            .load_satellite_ndvi_product("ndvi-scene-1")
            .unwrap()
            .unwrap();
        assert_eq!(restored, product);
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[test]
    fn ndvi_product_is_not_visible_outside_its_user_organization_scope() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let owner = scope();
        let evidence = evidence();
        let product =
            SatelliteNdviProduct::new(&evidence, "B04", "B08", 1, 0, 0, 0.2, 0.2, 0.2).unwrap();
        let mut write = store.begin_local(&owner).unwrap();
        write.put_satellite_scene_evidence(&evidence).unwrap();
        write.put_satellite_ndvi_product(&product).unwrap();
        write.commit().unwrap();

        let other = LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse("other-ndvi-user").unwrap(),
            OrganizationId::parse("ndvi-org").unwrap(),
            RequestId::parse("other-ndvi-test").unwrap(),
        ));
        let read = store.begin_local(&other).unwrap();
        assert!(read
            .load_satellite_ndvi_product("ndvi-scene-1")
            .unwrap()
            .is_none());
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[test]
    fn ndvi_product_cannot_be_saved_without_its_source_scene_evidence() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let product =
            SatelliteNdviProduct::new(&evidence(), "B04", "B08", 1, 0, 0, 0.2, 0.2, 0.2).unwrap();
        let mut write = store.begin_local(&scope()).unwrap();

        assert!(matches!(
            write.put_satellite_ndvi_product(&product),
            Err(crate::SqliteStorageError::InvalidStoredSatelliteNdvi)
        ));
        write.commit().unwrap();
        let read = store.begin_local(&scope()).unwrap();
        assert!(read
            .load_satellite_ndvi_product("ndvi-scene-1")
            .unwrap()
            .is_none());
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[test]
    fn stac_search_persists_complete_evidence_through_the_canonical_scoped_store() {
        let response = r#"{
            "type":"FeatureCollection",
            "features":[{
                "type":"Feature",
                "id":"S2A_20260101T103421",
                "collection":"sentinel-2-l2a",
                "bbox":[1.0,35.0,2.0,36.0],
                "properties":{"datetime":"2026-01-01T10:34:21Z","eo:cloud_cover":12.5},
                "assets":{
                    "B04":{
                        "href":"https://assets.example.com/B04.tif?token=ephemeral",
                        "type":"image/tiff",
                        "roles":["data"]
                    },
                    "B08":{
                        "href":"https://assets.example.com/B08.tif?token=ephemeral",
                        "type":"image/tiff",
                        "roles":["data"]
                    }
                },
                "links":[{"rel":"self","href":"https://catalogue.example/items/S2A_20260101T103421"}]
            }]
        }"#;
        let client = cultureops_application_adapters::StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            FixtureStacTransport {
                response: response.to_owned(),
            },
        )
        .unwrap();
        let query =
            cultureops_green_tech::SatelliteSceneQuery::new(None, None, None, None).unwrap();
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let scope = scope();

        let persisted = cultureops_application_adapters::search_and_persist_satellite_evidence(
            &client,
            &query,
            10,
            |batch| {
                let mut transaction = store
                    .begin_local(&scope)
                    .map_err(|error| error.to_string())?;
                transaction
                    .put_satellite_scene_evidence_batch(batch)
                    .map_err(|error| error.to_string())?;
                transaction.commit().map_err(|error| error.to_string())
            },
        )
        .unwrap();

        assert_eq!(persisted.len(), 1);
        let samples = [(Some(0.2), Some(0.6)), (Some(0.1), Some(0.3))];
        let ndvi = cultureops_application_adapters::calculate_sentinel2_ndvi_product(
            &persisted[0],
            "B04",
            "B08",
            &samples,
        )
        .unwrap();
        let mut write_ndvi = store.begin_local(&scope).unwrap();
        write_ndvi.put_satellite_ndvi_product(&ndvi).unwrap();
        write_ndvi.commit().unwrap();

        let read = store.begin_local(&scope).unwrap();
        let restored = read
            .load_satellite_scene_evidence("S2A_20260101T103421")
            .unwrap()
            .unwrap();
        assert_eq!(restored, persisted[0]);
        assert!(!format!("{restored:?}").contains("ephemeral"));
        let restored_ndvi = read
            .load_satellite_ndvi_product("S2A_20260101T103421")
            .unwrap()
            .unwrap();
        assert_eq!(restored_ndvi, ndvi);
        assert_eq!(restored_ndvi.red_asset_key(), "B04");
        assert_eq!(restored_ndvi.nir_asset_key(), "B08");
        assert!((restored_ndvi.mean() - 0.5).abs() < 1e-12);
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(database);
    }
    #[test]
    fn satellite_scene_listing_is_newest_first_and_keeps_scene_evidence() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let mut write = store.begin_local(&scope()).unwrap();
        let older_scene = SatelliteScene::new(
            "ndvi-scene-older",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_700_000_000,
            Some(2.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/ndvi-scene-older",
        )
        .unwrap();
        let newer_scene = SatelliteScene::new(
            "ndvi-scene-newer",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_000_000,
            Some(3.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/ndvi-scene-newer",
        )
        .unwrap();
        let assets = || {
            vec![
                SatelliteAssetDescriptor::new(
                    "B04",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B08",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
            ]
        };
        let older = SatelliteSceneEvidence::new(older_scene, assets()).unwrap();
        let newer = SatelliteSceneEvidence::new(newer_scene, assets()).unwrap();
        write.put_satellite_scene_evidence(&older).unwrap();
        write.put_satellite_scene_evidence(&newer).unwrap();
        let listed = write.list_satellite_scene_evidence().unwrap();
        assert_eq!(
            listed
                .iter()
                .map(|item| item.scene().id().as_str())
                .collect::<Vec<_>>(),
            vec!["ndvi-scene-newer", "ndvi-scene-older"]
        );
        write.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[test]
    fn ndvi_product_listing_is_chronological_and_revalidates_scene_provenance() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let mut write = store.begin_local(&scope()).unwrap();
        let make_evidence = |id: &str, acquired_at: i64| {
            let scene = SatelliteScene::new(
                id,
                EnvironmentalProvider::CopernicusSentinel2,
                "sentinel-2-l2a",
                acquired_at,
                Some(5.0),
                [-1.0, 35.0, 2.0, 37.0],
                format!("https://catalogue.example/items/{id}"),
            )
            .unwrap();
            SatelliteSceneEvidence::new(
                scene,
                vec![
                    SatelliteAssetDescriptor::new(
                        "B04",
                        Some("image/tiff".to_owned()),
                        vec!["data".to_owned()],
                    )
                    .unwrap(),
                    SatelliteAssetDescriptor::new(
                        "B08",
                        Some("image/tiff".to_owned()),
                        vec!["data".to_owned()],
                    )
                    .unwrap(),
                ],
            )
            .unwrap()
        };
        let evidence_z = make_evidence("ndvi-scene-z", 1_700_000_000);
        let evidence_a = make_evidence("ndvi-scene-a", 1_700_000_000);
        let evidence_new = make_evidence("ndvi-scene-new", 1_800_000_000);
        for evidence in [&evidence_new, &evidence_z, &evidence_a] {
            write.put_satellite_scene_evidence(evidence).unwrap();
            let product =
                SatelliteNdviProduct::new(evidence, "B04", "B08", 10, 0, 0, 0.1, 0.8, 0.4).unwrap();
            write.put_satellite_ndvi_product(&product).unwrap();
        }

        let listed = write.list_satellite_ndvi_products_chronological().unwrap();

        assert_eq!(
            listed
                .iter()
                .map(|product| product.scene_id())
                .collect::<Vec<_>>(),
            vec!["ndvi-scene-a", "ndvi-scene-z", "ndvi-scene-new"]
        );
        assert_eq!(
            listed
                .iter()
                .map(|product| product.acquired_at())
                .collect::<Vec<_>>(),
            vec![1_700_000_000, 1_700_000_000, 1_800_000_000]
        );

        write.commit().unwrap();
        let other_scope = LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse("other-ndvi-history-user").unwrap(),
            OrganizationId::parse("ndvi-history-org").unwrap(),
            RequestId::parse("other-ndvi-history-read").unwrap(),
        ));
        let other_read = store.begin_local(&other_scope).unwrap();
        assert!(other_read
            .list_satellite_ndvi_products_chronological()
            .unwrap()
            .is_empty());
        other_read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[test]
    fn persisted_ndvi_history_can_be_summarized_as_a_validated_chronological_trend() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let scope = scope();
        let make_evidence = |id: &str, acquired_at: i64| {
            let scene = SatelliteScene::new(
                id,
                EnvironmentalProvider::CopernicusSentinel2,
                "sentinel-2-l2a",
                acquired_at,
                Some(3.0),
                [-1.0, 35.0, 2.0, 37.0],
                format!("https://catalogue.example/items/{id}"),
            )
            .unwrap();
            SatelliteSceneEvidence::new(
                scene,
                vec![
                    SatelliteAssetDescriptor::new(
                        "B04",
                        Some("image/tiff".to_owned()),
                        vec!["data".to_owned()],
                    )
                    .unwrap(),
                    SatelliteAssetDescriptor::new(
                        "B08",
                        Some("image/tiff".to_owned()),
                        vec!["data".to_owned()],
                    )
                    .unwrap(),
                ],
            )
            .unwrap()
        };
        let mut write = store.begin_local(&scope).unwrap();
        for (id, timestamp, mean) in [
            ("trend-history-0", 1_700_000_000, 0.2),
            ("trend-history-10", 1_700_864_000, 0.4),
            ("trend-history-30", 1_702_592_000, 0.3),
        ] {
            let evidence = make_evidence(id, timestamp);
            write.put_satellite_scene_evidence(&evidence).unwrap();
            let product =
                SatelliteNdviProduct::new(&evidence, "B04", "B08", 80, 10, 2, -0.2, 0.8, mean)
                    .unwrap();
            write.put_satellite_ndvi_product(&product).unwrap();
        }
        write.commit().unwrap();

        let read = store.begin_local(&scope).unwrap();
        let trend = read
            .summarize_satellite_ndvi_trend_chronological()
            .unwrap()
            .unwrap();
        assert_eq!(trend.first_scene_id(), "trend-history-0");
        assert_eq!(trend.last_scene_id(), "trend-history-30");
        assert_eq!(trend.sample_count(), 3);
        assert_eq!(trend.elapsed_seconds(), 30 * 86_400);
        assert!((trend.net_mean_delta() - 0.1).abs() < 1e-12);
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[test]
    fn persisted_ndvi_history_without_two_samples_has_no_trend() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let scope = scope();
        let evidence = evidence();
        let product =
            SatelliteNdviProduct::new(&evidence, "B04", "B08", 80, 10, 2, -0.2, 0.8, 0.35).unwrap();
        let mut write = store.begin_local(&scope).unwrap();
        write.put_satellite_scene_evidence(&evidence).unwrap();
        write.put_satellite_ndvi_product(&product).unwrap();
        write.commit().unwrap();

        let read = store.begin_local(&scope).unwrap();
        assert!(read
            .summarize_satellite_ndvi_trend_chronological()
            .unwrap()
            .is_none());
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[test]
    fn trend_summary_rejects_incompatible_history_and_remains_scope_isolated() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let owner = scope();
        let make_evidence = |id: &str, acquired_at: i64, bbox: [f64; 4]| {
            let scene = SatelliteScene::new(
                id,
                EnvironmentalProvider::CopernicusSentinel2,
                "sentinel-2-l2a",
                acquired_at,
                Some(3.0),
                bbox,
                format!("https://catalogue.example/items/{id}"),
            )
            .unwrap();
            SatelliteSceneEvidence::new(
                scene,
                vec![
                    SatelliteAssetDescriptor::new(
                        "B04",
                        Some("image/tiff".to_owned()),
                        vec!["data".to_owned()],
                    )
                    .unwrap(),
                    SatelliteAssetDescriptor::new(
                        "B08",
                        Some("image/tiff".to_owned()),
                        vec!["data".to_owned()],
                    )
                    .unwrap(),
                ],
            )
            .unwrap()
        };
        let mut write = store.begin_local(&owner).unwrap();
        for (id, timestamp, bbox) in [
            ("trend-scope-a", 1_700_000_000, [-1.0, 35.0, 2.0, 37.0]),
            ("trend-scope-b", 1_700_086_400, [-2.0, 35.0, 1.0, 37.0]),
        ] {
            let evidence = make_evidence(id, timestamp, bbox);
            write.put_satellite_scene_evidence(&evidence).unwrap();
            let product =
                SatelliteNdviProduct::new(&evidence, "B04", "B08", 80, 10, 2, -0.2, 0.8, 0.3)
                    .unwrap();
            write.put_satellite_ndvi_product(&product).unwrap();
        }
        write.commit().unwrap();

        let read = store.begin_local(&owner).unwrap();
        assert!(read.summarize_satellite_ndvi_trend_chronological().is_err());
        read.commit().unwrap();

        let other_scope = LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse("other-ndvi-trend-user").unwrap(),
            OrganizationId::parse("ndvi-org").unwrap(),
            RequestId::parse("other-ndvi-trend-read").unwrap(),
        ));
        let other_read = store.begin_local(&other_scope).unwrap();
        assert!(other_read
            .summarize_satellite_ndvi_trend_chronological()
            .unwrap()
            .is_none());
        other_read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(database);
    }
}

#[cfg(test)]
mod change_record_store_tests {
    use crate::SqliteLocalStore;
    use cultureops_core::{
        ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId, RequestId,
        UserId,
    };
    use cultureops_green_tech::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteNdviChangeRecord, SatelliteScene,
        SatelliteSceneEvidence,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    fn scope() -> LocalStorageScope {
        LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse("ndvi-change-user").unwrap(),
            OrganizationId::parse("ndvi-change-org").unwrap(),
            RequestId::parse("ndvi-change-request").unwrap(),
        ))
    }

    fn path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-ndvi-change-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn evidence(id: &str, acquired_at: i64) -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            id,
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            acquired_at,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            format!("https://catalogue.example/items/{id}"),
        )
        .unwrap();
        SatelliteSceneEvidence::new(
            scene,
            vec![SatelliteAssetDescriptor::new(
                "B04",
                Some("image/tiff".to_owned()),
                vec!["data".to_owned()],
            )
            .unwrap()],
        )
        .unwrap()
    }

    fn record() -> SatelliteNdviChangeRecord {
        SatelliteNdviChangeRecord::new(
            "change-before",
            1_700_000_000,
            "change-after",
            1_800_000_000,
            "EPSG:32631",
            2,
            1,
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
            0.05,
            1,
            1,
            0,
            0,
        )
        .unwrap()
    }

    #[test]
    fn change_record_round_trips_in_scope_and_revalidates_both_scene_provenances() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let mut write = store.begin_local(&scope()).unwrap();
        write
            .put_satellite_scene_evidence(&evidence("change-before", 1_700_000_000))
            .unwrap();
        write
            .put_satellite_scene_evidence(&evidence("change-after", 1_800_000_000))
            .unwrap();
        write.put_satellite_ndvi_change_record(&record()).unwrap();
        write.commit().unwrap();

        let read = store.begin_local(&scope()).unwrap();
        assert_eq!(
            read.load_satellite_ndvi_change_record("change-before", "change-after")
                .unwrap(),
            Some(record())
        );
        read.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[test]
    fn change_record_keys_keep_scene_pairs_distinct_when_ids_contain_delimiters() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let mut write = store.begin_local(&scope()).unwrap();
        for (id, timestamp) in [
            ("pair::left", 1_700_000_000),
            ("right", 1_800_000_000),
            ("pair", 1_700_000_000),
            ("left::right", 1_800_000_000),
        ] {
            write
                .put_satellite_scene_evidence(&evidence(id, timestamp))
                .unwrap();
        }
        let first = SatelliteNdviChangeRecord::new(
            "pair::left",
            1_700_000_000,
            "right",
            1_800_000_000,
            "EPSG:32631",
            1,
            1,
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
            0.05,
            1,
            0,
            0,
            0,
        )
        .unwrap();
        let second = SatelliteNdviChangeRecord::new(
            "pair",
            1_700_000_000,
            "left::right",
            1_800_000_000,
            "EPSG:32631",
            1,
            1,
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
            0.05,
            0,
            1,
            0,
            0,
        )
        .unwrap();

        write.put_satellite_ndvi_change_record(&first).unwrap();
        write.put_satellite_ndvi_change_record(&second).unwrap();
        write.commit().unwrap();

        let read = store.begin_local(&scope()).unwrap();
        assert_eq!(
            read.load_satellite_ndvi_change_record("pair::left", "right")
                .unwrap(),
            Some(first)
        );
        assert_eq!(
            read.load_satellite_ndvi_change_record("pair", "left::right")
                .unwrap(),
            Some(second)
        );
        assert_eq!(
            read.list_satellite_ndvi_change_records_chronological()
                .unwrap()
                .len(),
            2
        );
        read.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[test]
    fn change_record_listing_is_chronological_and_revalidates_each_scene_pair() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let mut write = store.begin_local(&scope()).unwrap();
        for (id, timestamp) in [
            ("change-a-before", 1_700_000_000),
            ("change-a-after", 1_710_000_000),
            ("change-b-before", 1_800_000_000),
            ("change-b-after", 1_810_000_000),
        ] {
            write
                .put_satellite_scene_evidence(&evidence(id, timestamp))
                .unwrap();
        }
        let earlier = SatelliteNdviChangeRecord::new(
            "change-a-before",
            1_700_000_000,
            "change-a-after",
            1_710_000_000,
            "EPSG:32631",
            1,
            1,
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
            0.05,
            1,
            0,
            0,
            0,
        )
        .unwrap();
        let later = SatelliteNdviChangeRecord::new(
            "change-b-before",
            1_800_000_000,
            "change-b-after",
            1_810_000_000,
            "EPSG:32631",
            1,
            1,
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
            0.05,
            0,
            1,
            0,
            0,
        )
        .unwrap();
        write.put_satellite_ndvi_change_record(&later).unwrap();
        write.put_satellite_ndvi_change_record(&earlier).unwrap();
        write.commit().unwrap();

        let read = store.begin_local(&scope()).unwrap();
        let records = read
            .list_satellite_ndvi_change_records_chronological()
            .unwrap();
        assert_eq!(records, vec![earlier, later]);
        read.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[test]
    fn legacy_change_record_keys_remain_readable_and_listable() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let mut write = store.begin_local(&scope()).unwrap();
        write
            .put_satellite_scene_evidence(&evidence("change-before", 1_700_000_000))
            .unwrap();
        write
            .put_satellite_scene_evidence(&evidence("change-after", 1_800_000_000))
            .unwrap();
        let legacy_payload = serde_json::json!({
            "schema_version": 1,
            "earlier_scene_id": "change-before",
            "earlier_acquired_at": 1_700_000_000_i64,
            "later_scene_id": "change-after",
            "later_acquired_at": 1_800_000_000_i64,
            "crs": "EPSG:32631",
            "width": 2,
            "height": 1,
            "affine_transform": [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
            "stable_threshold": 0.05,
            "algorithm_version": "ndvi-change-v1",
            "improved_pixels": 1,
            "degraded_pixels": 1,
            "stable_pixels": 0,
            "no_data_pixels": 0
        })
        .to_string();
        write
            .put_record(
                "green-tech.satellite-ndvi-change.v1",
                "change-before::change-after",
                &legacy_payload,
            )
            .unwrap();
        write.commit().unwrap();

        let read = store.begin_local(&scope()).unwrap();
        assert_eq!(
            read.load_satellite_ndvi_change_record("change-before", "change-after")
                .unwrap(),
            Some(record())
        );
        assert_eq!(
            read.list_satellite_ndvi_change_records_chronological()
                .unwrap(),
            vec![record()]
        );
        read.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[test]
    fn change_record_rejects_missing_or_mismatched_scene_evidence() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let mut write = store.begin_local(&scope()).unwrap();
        write
            .put_satellite_scene_evidence(&evidence("change-before", 1_700_000_001))
            .unwrap();
        write
            .put_satellite_scene_evidence(&evidence("change-after", 1_800_000_000))
            .unwrap();
        assert!(write.put_satellite_ndvi_change_record(&record()).is_err());
        write.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(database);
    }
}
#[cfg(test)]
mod shared_asset_persistence_tests {
    use crate::SqliteLocalStore;
    use cultureops_core::{
        ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId, RequestId,
        UserId,
    };
    use cultureops_green_tech::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteNdviProduct, SatelliteScene,
        SatelliteSceneEvidence,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    fn evidence() -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            "modis-sqlite-scene",
            EnvironmentalProvider::NasaModis,
            "MCD43A4_061",
            1_800_000_000,
            Some(0.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/modis-sqlite-scene",
        )
        .unwrap();
        SatelliteSceneEvidence::new(
            scene,
            vec![SatelliteAssetDescriptor::new(
                "data",
                Some("application/x-hdf".to_owned()),
                vec!["data".to_owned()],
            )
            .unwrap()],
        )
        .unwrap()
    }

    #[test]
    fn modis_shared_asset_band_provenance_round_trips_through_scoped_sqlite() {
        let database = std::env::temp_dir().join(format!(
            "cultureops-modis-ndvi-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ));
        let store = SqliteLocalStore::open(&database).unwrap();
        let scope = LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse("modis-user").unwrap(),
            OrganizationId::parse("modis-org").unwrap(),
            RequestId::parse("modis-roundtrip").unwrap(),
        ));
        let evidence = evidence();
        let product = SatelliteNdviProduct::new_from_shared_asset(
            &evidence,
            "data",
            "Nadir_Reflectance[1]",
            "Nadir_Reflectance[2]",
            80,
            10,
            2,
            -0.2,
            0.8,
            0.35,
        )
        .unwrap();

        let mut write = store.begin_local(&scope).unwrap();
        write.put_satellite_scene_evidence(&evidence).unwrap();
        write.put_satellite_ndvi_product(&product).unwrap();
        write.commit().unwrap();

        let read = store.begin_local(&scope).unwrap();
        let restored = read
            .load_satellite_ndvi_product("modis-sqlite-scene")
            .unwrap()
            .unwrap();
        assert_eq!(restored, product);
        assert_eq!(restored.red_band_id(), "Nadir_Reflectance[1]");
        assert_eq!(restored.nir_band_id(), "Nadir_Reflectance[2]");
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(database);
    }
}

/// Durable provenance for a MODIS NDVI product filtered with MCD43A2.
#[derive(Clone, Debug, PartialEq)]
pub struct ModisNdviQualityProvenance {
    pub scene_id: String,
    pub quality_scene_id: String,
    pub quality_asset_key: String,
    pub policy: String,
    pub rejected_pixels: usize,
}

impl SqliteTransaction {
    /// Stores quality provenance alongside the product in the same transaction.
    pub fn put_modis_ndvi_quality_provenance(
        &mut self,
        record: &ModisNdviQualityProvenance,
    ) -> Result<(), SqliteStorageError> {
        self.validate_modis_ndvi_quality_provenance(record)?;
        let payload = json!({
            "schema_version": 1,
            "scene_id": record.scene_id,
            "quality_scene_id": record.quality_scene_id,
            "quality_asset_key": record.quality_asset_key,
            "policy": record.policy,
            "rejected_pixels": record.rejected_pixels,
        })
        .to_string();
        self.upsert_record(
            "green-tech.modis-ndvi-quality.v1",
            &record.scene_id,
            &payload,
        )
    }

    fn validate_modis_ndvi_quality_provenance(
        &mut self,
        record: &ModisNdviQualityProvenance,
    ) -> Result<(), SqliteStorageError> {
        let invalid = || SqliteStorageError::InvalidStoredSatelliteNdvi;
        let product = self
            .load_satellite_ndvi_product(&record.scene_id)?
            .ok_or_else(invalid)?;
        let source = self
            .load_satellite_scene_evidence(&record.scene_id)?
            .ok_or_else(invalid)?;
        let quality = self
            .load_satellite_scene_evidence(&record.quality_scene_id)?
            .ok_or_else(invalid)?;
        if source.scene().provider() != cultureops_green_tech::EnvironmentalProvider::NasaModis
            || quality.scene().provider() != cultureops_green_tech::EnvironmentalProvider::NasaModis
            || !matches!(source.scene().collection(), "MCD43A4.v061" | "MCD43A4_061")
            || !matches!(quality.scene().collection(), "MCD43A2.v061" | "MCD43A2_061")
            || source.scene().acquired_at() != quality.scene().acquired_at()
            || source.scene().bbox_wgs84() != quality.scene().bbox_wgs84()
            || product.red_asset_key() != "data"
            || product.nir_asset_key() != "data"
            || product.red_band_id() != "Nadir_Reflectance[1]"
            || product.nir_band_id() != "Nadir_Reflectance[2]"
            || record.quality_asset_key != "data"
            || !quality
                .assets()
                .iter()
                .any(|a| a.key() == record.quality_asset_key)
            || record.policy != "full-inversions-only"
            || record.rejected_pixels > product.no_data_pixels()
        {
            return Err(invalid());
        }
        Ok(())
    }

    /// Restores and revalidates quality provenance in the current scope.
    pub fn load_modis_ndvi_quality_provenance(
        &mut self,
        scene_id: &str,
    ) -> Result<Option<ModisNdviQualityProvenance>, SqliteStorageError> {
        let Some(payload) = self.get_record("green-tech.modis-ndvi-quality.v1", scene_id)? else {
            return Ok(None);
        };
        let invalid = || SqliteStorageError::InvalidStoredSatelliteNdvi;
        let value: Value = serde_json::from_str(&payload).map_err(|_| invalid())?;
        if value["schema_version"].as_u64() != Some(1)
            || value["scene_id"].as_str() != Some(scene_id)
        {
            return Err(invalid());
        }
        let string = |key: &str| value[key].as_str().map(str::to_owned).ok_or_else(invalid);
        let record = ModisNdviQualityProvenance {
            scene_id: scene_id.to_owned(),
            quality_scene_id: string("quality_scene_id")?,
            quality_asset_key: string("quality_asset_key")?,
            policy: string("policy")?,
            rejected_pixels: usize::try_from(
                value["rejected_pixels"].as_u64().ok_or_else(invalid)?,
            )
            .map_err(|_| invalid())?,
        };
        self.validate_modis_ndvi_quality_provenance(&record)?;
        Ok(Some(record))
    }
}

#[cfg(test)]
mod modis_quality_provenance_tests {
    use super::ModisNdviQualityProvenance;
    use crate::SqliteLocalStore;
    use cultureops_core::{
        ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId, RequestId,
        UserId,
    };
    use cultureops_green_tech::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteNdviProduct, SatelliteScene,
        SatelliteSceneEvidence,
    };

    fn scope(user: &str) -> LocalStorageScope {
        LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse(user).unwrap(),
            OrganizationId::parse("org").unwrap(),
            RequestId::parse("quality-test").unwrap(),
        ))
    }

    fn evidence(id: &str, collection: &str, time: i64) -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            id,
            EnvironmentalProvider::NasaModis,
            collection,
            time,
            None,
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/test",
        )
        .unwrap();
        SatelliteSceneEvidence::new(
            scene,
            vec![SatelliteAssetDescriptor::new("data", None, vec!["data".to_owned()]).unwrap()],
        )
        .unwrap()
    }

    #[test]
    fn quality_provenance_round_trips_and_is_cleared_on_product_replacement() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-modis-quality-{}.sqlite",
            std::process::id()
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let source = evidence("reflectance", "MCD43A4_061", 1_800_000_000);
        let quality = evidence("quality", "MCD43A2_061", 1_800_000_000);
        let product = SatelliteNdviProduct::new_from_shared_asset(
            &source,
            "data",
            "Nadir_Reflectance[1]",
            "Nadir_Reflectance[2]",
            10,
            3,
            0,
            0.2,
            0.5,
            0.3,
        )
        .unwrap();
        let record = ModisNdviQualityProvenance {
            scene_id: "reflectance".to_owned(),
            quality_scene_id: "quality".to_owned(),
            quality_asset_key: "data".to_owned(),
            policy: "full-inversions-only".to_owned(),
            rejected_pixels: 2,
        };
        let mut tx = store.begin_local(&scope("owner")).unwrap();
        tx.put_satellite_scene_evidence(&source).unwrap();
        tx.put_satellite_scene_evidence(&quality).unwrap();
        tx.put_satellite_ndvi_product(&product).unwrap();
        tx.put_modis_ndvi_quality_provenance(&record).unwrap();
        tx.commit().unwrap();

        let mut tx = store.begin_local(&scope("owner")).unwrap();
        assert_eq!(
            tx.load_modis_ndvi_quality_provenance("reflectance")
                .unwrap(),
            Some(record.clone())
        );
        let mut invalid = record.clone();
        invalid.rejected_pixels = 4;
        assert!(tx.put_modis_ndvi_quality_provenance(&invalid).is_err());
        tx.put_satellite_ndvi_product(&product).unwrap();
        assert!(tx
            .load_modis_ndvi_quality_provenance("reflectance")
            .unwrap()
            .is_none());
        tx.commit().unwrap();

        let mut other = store.begin_local(&scope("other")).unwrap();
        assert!(other
            .load_modis_ndvi_quality_provenance("reflectance")
            .unwrap()
            .is_none());
        assert!(other.put_modis_ndvi_quality_provenance(&record).is_err());
        other.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }
}
