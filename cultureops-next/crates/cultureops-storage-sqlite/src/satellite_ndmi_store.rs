//! Typed SQLite persistence for provenance-bound Sentinel-2 NDMI products.

use crate::{SqliteStorageError, SqliteTransaction};
use cultureops_green_tech::{summarize_ndmi_trend, SatelliteNdmiProduct, SatelliteNdmiTrend};
use cultureops_green_tech::SatelliteSceneEvidence;
use serde_json::{json, Value};

const RECORD_TYPE: &str = "green-tech.satellite-ndmi.v1";

impl SqliteTransaction {
    /// Persists NDMI aggregates only when their source scene and both band assets
    /// are present in the same authenticated storage scope.
    pub fn put_satellite_ndmi_product(
        &mut self,
        product: &SatelliteNdmiProduct,
    ) -> Result<(), SqliteStorageError> {
        let evidence = self
            .load_satellite_scene_evidence(product.scene_id())?
            .ok_or(SqliteStorageError::InvalidStoredSatelliteNdmi)?;
        let validated = SatelliteNdmiProduct::new(
            &evidence,
            product.nir_asset_key(),
            product.swir_asset_key(),
            product.valid_pixels(),
            product.no_data_pixels(),
            product.minimum(),
            product.maximum(),
            product.mean(),
        )
        .map_err(|_| SqliteStorageError::InvalidStoredSatelliteNdmi)?;
        if validated.acquired_at() != product.acquired_at()
            || validated.algorithm_version() != product.algorithm_version()
        {
            return Err(SqliteStorageError::InvalidStoredSatelliteNdmi);
        }
        let payload = json!({
            "schema_version": 1,
            "scene_id": validated.scene_id(),
            "acquired_at": validated.acquired_at(),
            "nir_asset_key": validated.nir_asset_key(),
            "swir_asset_key": validated.swir_asset_key(),
            "valid_pixels": validated.valid_pixels(),
            "no_data_pixels": validated.no_data_pixels(),
            "minimum": validated.minimum(),
            "maximum": validated.maximum(),
            "mean": validated.mean(),
            "algorithm_version": validated.algorithm_version(),
        })
        .to_string();
        self.put_record(RECORD_TYPE, validated.scene_id(), &payload)
    }

    /// Summarizes the scoped, provenance-validated NDMI history chronologically.
    /// Returns None until two compatible acquisitions are available.
    pub fn summarize_satellite_ndmi_trend_chronological(
        &self,
    ) -> Result<Option<SatelliteNdmiTrend>, SqliteStorageError> {
        let products = self.list_satellite_ndmi_products_chronological()?;
        if products.len() < 2 {
            return Ok(None);
        }
        summarize_ndmi_trend(&products)
            .map(Some)
            .map_err(|_| SqliteStorageError::InvalidStoredSatelliteNdmi)
    }

    /// Loads and revalidates an NDMI product against its durable scene evidence.
    pub fn load_satellite_ndmi_product(
        &self,
        scene_id: &str,
    ) -> Result<Option<SatelliteNdmiProduct>, SqliteStorageError> {
        let Some(payload) = self.get_record(RECORD_TYPE, scene_id)? else {
            return Ok(None);
        };
        let value: Value = serde_json::from_str(&payload)
            .map_err(|_| SqliteStorageError::InvalidStoredSatelliteNdmi)?;
        let invalid = || SqliteStorageError::InvalidStoredSatelliteNdmi;
        if value.get("schema_version").and_then(Value::as_u64) != Some(1)
            || value.get("scene_id").and_then(Value::as_str) != Some(scene_id)
        {
            return Err(invalid());
        }
        let evidence: SatelliteSceneEvidence = self
            .load_satellite_scene_evidence(scene_id)?
            .ok_or_else(invalid)?;
        let acquired_at = value
            .get("acquired_at")
            .and_then(Value::as_i64)
            .ok_or_else(invalid)?;
        let nir_asset_key = value
            .get("nir_asset_key")
            .and_then(Value::as_str)
            .ok_or_else(invalid)?;
        let swir_asset_key = value
            .get("swir_asset_key")
            .and_then(Value::as_str)
            .ok_or_else(invalid)?;
        let count = |key: &str| -> Result<usize, SqliteStorageError> {
            let count = value.get(key).and_then(Value::as_u64).ok_or_else(invalid)?;
            usize::try_from(count).map_err(|_| invalid())
        };
        let number = |key: &str| -> Result<f64, SqliteStorageError> {
            value.get(key).and_then(Value::as_f64).ok_or_else(invalid)
        };
        let algorithm_version = value
            .get("algorithm_version")
            .and_then(Value::as_str)
            .ok_or_else(invalid)?;
        let product = SatelliteNdmiProduct::new(
            &evidence,
            nir_asset_key,
            swir_asset_key,
            count("valid_pixels")?,
            count("no_data_pixels")?,
            number("minimum")?,
            number("maximum")?,
            number("mean")?,
        )
        .map_err(|_| invalid())?;
        if product.acquired_at() != acquired_at || product.algorithm_version() != algorithm_version
        {
            return Err(invalid());
        }
        Ok(Some(product))
    }

    /// Lists scoped NDMI products in acquisition order, revalidating scene provenance.
    pub fn list_satellite_ndmi_products_chronological(
        &self,
    ) -> Result<Vec<SatelliteNdmiProduct>, SqliteStorageError> {
        let records = self.list_records(RECORD_TYPE)?;
        let mut products = records
            .into_iter()
            .map(|(record_id, _)| {
                let product = self
                    .load_satellite_ndmi_product(&record_id)?
                    .ok_or(SqliteStorageError::InvalidStoredSatelliteNdmi)?;
                if product.scene_id() != record_id {
                    return Err(SqliteStorageError::InvalidStoredSatelliteNdmi);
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SqliteLocalStore;
    use cultureops_core::{
        ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId, RequestId,
        UserId,
    };
    use cultureops_green_tech::{EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteScene};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    fn path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-satellite-ndmi-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn scope() -> LocalStorageScope {
        LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse("ndmi-user").unwrap(),
            OrganizationId::parse("ndmi-org").unwrap(),
            RequestId::parse("ndmi-request").unwrap(),
        ))
    }

    fn evidence(id: &str, acquired_at: i64) -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            id,
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            acquired_at,
            Some(2.0),
            [-1.0, 35.0, 2.0, 37.0],
            format!("https://catalogue.example/items/{id}"),
        )
        .unwrap();
        SatelliteSceneEvidence::new(
            scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B08",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B11",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
            ],
        )
        .unwrap()
    }

    fn product(evidence: &SatelliteSceneEvidence) -> SatelliteNdmiProduct {
        SatelliteNdmiProduct::new(evidence, "B08", "B11", 80, 10, -0.4, 0.7, 0.25).unwrap()
    }

    #[test]
    fn ndmi_products_round_trip_and_list_in_acquisition_order() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let earlier_evidence = evidence("ndmi-earlier", 1_700_000_000);
        let later_evidence = evidence("ndmi-later", 1_800_000_000);
        let earlier = product(&earlier_evidence);
        let later = product(&later_evidence);

        let mut write = store.begin_local(&scope()).unwrap();
        write.put_satellite_scene_evidence(&later_evidence).unwrap();
        write
            .put_satellite_scene_evidence(&earlier_evidence)
            .unwrap();
        write.put_satellite_ndmi_product(&later).unwrap();
        write.put_satellite_ndmi_product(&earlier).unwrap();
        write.commit().unwrap();

        let read = store.begin_local(&scope()).unwrap();
        assert_eq!(
            read.load_satellite_ndmi_product("ndmi-earlier").unwrap(),
            Some(earlier.clone())
        );
        assert_eq!(
            read.list_satellite_ndmi_products_chronological().unwrap(),
            vec![earlier, later]
        );
        read.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[test]
    fn ndmi_persistence_rejects_missing_scene_evidence() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let missing = evidence("ndmi-missing", 1_800_000_000);
        let product = product(&missing);
        let mut write = store.begin_local(&scope()).unwrap();
        assert!(matches!(
            write.put_satellite_ndmi_product(&product),
            Err(SqliteStorageError::InvalidStoredSatelliteNdmi)
        ));
        write.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(database);
    }
}
