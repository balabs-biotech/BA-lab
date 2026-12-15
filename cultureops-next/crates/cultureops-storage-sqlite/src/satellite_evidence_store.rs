//! Typed SQLite persistence for durable satellite scene evidence.
//!
//! Temporary STAC asset hrefs are intentionally not stored. Only stable scene
//! provenance and asset descriptors are persisted in the existing local_records
//! scope; no schema migration is required.

use crate::{SqliteStorageError, SqliteTransaction};
use cultureops_green_tech::{
    EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteScene, SatelliteSceneEvidence,
};
use serde_json::{json, Value};

const RECORD_TYPE: &str = "green-tech.satellite-evidence.v1";

impl SqliteTransaction {
    /// Atomically appends a complete batch of durable scene evidence.
    pub fn save_satellite_evidence(
        &mut self,
        evidence: &[SatelliteSceneEvidence],
    ) -> Result<(), SqliteStorageError> {
        let records = evidence
            .iter()
            .map(|item| (item.scene().id().as_str().to_owned(), encode_evidence(item)))
            .collect::<Vec<_>>();
        self.put_records_batch(RECORD_TYPE, &records)
    }

    /// Loads and revalidates this scope's complete satellite evidence catalogue.
    pub fn load_satellite_evidence(
        &self,
    ) -> Result<Vec<SatelliteSceneEvidence>, SqliteStorageError> {
        self.list_records(RECORD_TYPE)?
            .into_iter()
            .map(|(record_id, payload)| {
                let evidence = decode_evidence(&payload)?;
                if evidence.scene().id().as_str() != record_id {
                    return Err(SqliteStorageError::InvalidStoredSatelliteEvidence);
                }
                Ok(evidence)
            })
            .collect()
    }
}

fn encode_evidence(evidence: &SatelliteSceneEvidence) -> String {
    let scene = evidence.scene();
    let assets: Vec<_> = evidence
        .assets()
        .iter()
        .map(|asset| {
            json!({
                "key": asset.key(),
                "media_type": asset.media_type(),
                "roles": asset.roles()
            })
        })
        .collect();
    json!({
        "id": scene.id().as_str(),
        "provider": match scene.provider() {
            EnvironmentalProvider::CopernicusSentinel2 => "copernicus-sentinel-2",
            EnvironmentalProvider::EarthSearchAws => "earth-search-aws",
            EnvironmentalProvider::NasaPower => "nasa-power",
        },
        "collection": scene.collection(),
        "acquired_at": scene.acquired_at(),
        "cloud_cover_pct": scene.cloud_cover_pct(),
        "bbox_wgs84": scene.bbox_wgs84(),
        "source_url": scene.source_url(),
        "assets": assets
    })
    .to_string()
}

fn decode_evidence(payload: &str) -> Result<SatelliteSceneEvidence, SqliteStorageError> {
    let value: Value = serde_json::from_str(payload)
        .map_err(|_| SqliteStorageError::InvalidStoredSatelliteEvidence)?;
    let invalid = || SqliteStorageError::InvalidStoredSatelliteEvidence;
    let string = |key: &str| value.get(key).and_then(Value::as_str).ok_or_else(invalid);
    let integer = |key: &str| value.get(key).and_then(Value::as_i64).ok_or_else(invalid);
    let provider = match string("provider")? {
        "copernicus-sentinel-2" => EnvironmentalProvider::CopernicusSentinel2,
        "earth-search-aws" => EnvironmentalProvider::EarthSearchAws,
        _ => return Err(invalid()),
    };
    let cloud_cover = match value.get("cloud_cover_pct") {
        Some(Value::Null) | None => None,
        Some(number) => Some(number.as_f64().ok_or_else(invalid)?),
    };
    let bbox_values = value
        .get("bbox_wgs84")
        .and_then(Value::as_array)
        .filter(|values| values.len() == 4)
        .ok_or_else(invalid)?;
    let mut bbox = [0.0; 4];
    for (index, number) in bbox_values.iter().enumerate() {
        bbox[index] = number.as_f64().ok_or_else(invalid)?;
    }
    let scene = SatelliteScene::new(
        string("id")?,
        provider,
        string("collection")?,
        integer("acquired_at")?,
        cloud_cover,
        bbox,
        string("source_url")?,
    )
    .map_err(|_| invalid())?;
    let stored_assets = value
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(invalid)?;
    let assets = stored_assets
        .iter()
        .map(|asset| {
            let key = asset
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(invalid)?;
            let media_type = match asset.get("media_type") {
                Some(Value::Null) | None => None,
                Some(value) => Some(value.as_str().ok_or_else(invalid)?.to_owned()),
            };
            let roles = asset
                .get("roles")
                .and_then(Value::as_array)
                .ok_or_else(invalid)?
                .iter()
                .map(|role| role.as_str().map(str::to_owned).ok_or_else(invalid))
                .collect::<Result<Vec<_>, _>>()?;
            SatelliteAssetDescriptor::new(key, media_type, roles).map_err(|_| invalid())
        })
        .collect::<Result<Vec<_>, _>>()?;
    SatelliteSceneEvidence::new(scene, assets).map_err(|_| invalid())
}

#[cfg(test)]
mod tests {
    use crate::SqliteLocalStore;
    use cultureops_core::{
        ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId, RequestId,
        UserId,
    };
    use cultureops_green_tech::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteScene, SatelliteSceneEvidence,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    fn path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-satellite-evidence-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn scope() -> LocalStorageScope {
        LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse("satellite-user").unwrap(),
            OrganizationId::parse("satellite-org").unwrap(),
            RequestId::parse("satellite-evidence-test").unwrap(),
        ))
    }

    fn evidence(id: &str) -> SatelliteSceneEvidence {
        SatelliteSceneEvidence::new(
            SatelliteScene::new(
                id,
                EnvironmentalProvider::CopernicusSentinel2,
                "sentinel-2-l2a",
                1_767_263_660,
                Some(8.5),
                [2.0, 35.0, 3.0, 36.0],
                "https://catalogue.example/items/scene-1",
            )
            .unwrap(),
            vec![SatelliteAssetDescriptor::new(
                "visual",
                Some("image/tiff".to_owned()),
                vec!["visual".to_owned(), "data".to_owned()],
            )
            .unwrap()],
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
    fn stac_search_persists_a_complete_validated_batch_into_scoped_sqlite() {
        let response = r#"{
            "type":"FeatureCollection",
            "features":[{
                "type":"Feature",
                "id":"S2A_20260101T103421",
                "collection":"sentinel-2-l2a",
                "bbox":[1.0,35.0,2.0,36.0],
                "properties":{"datetime":"2026-01-01T10:34:21Z","eo:cloud_cover":12.5},
                "assets":{"visual":{
                    "href":"https://assets.example.com/preview.tif?token=ephemeral",
                    "type":"image/tiff",
                    "roles":["visual"]
                }},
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
                    .save_satellite_evidence(batch)
                    .map_err(|error| error.to_string())?;
                transaction.commit().map_err(|error| error.to_string())
            },
        )
        .unwrap();

        assert_eq!(persisted.len(), 1);
        let read = store.begin_local(&scope).unwrap();
        let restored = read.load_satellite_evidence().unwrap();
        assert_eq!(restored, persisted);
        assert_eq!(restored[0].assets()[0].key(), "visual");
        assert!(!format!("{restored:?}").contains("ephemeral"));

        drop(read);
        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[test]
    fn satellite_evidence_round_trips_without_persisting_temporary_asset_hrefs() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let scope = scope();
        let expected = vec![evidence("scene-roundtrip")];

        let mut write = store.begin_local(&scope).unwrap();
        write.save_satellite_evidence(&expected).unwrap();
        write.commit().unwrap();

        let read = store.begin_local(&scope).unwrap();
        let restored = read.load_satellite_evidence().unwrap();
        assert_eq!(restored, expected);

        drop(read);
        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[test]
    fn satellite_evidence_is_isolated_by_user_and_organization() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let owner = scope();
        let other = LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse("other-user").unwrap(),
            OrganizationId::parse("satellite-org").unwrap(),
            RequestId::parse("satellite-other-test").unwrap(),
        ));

        let mut write = store.begin_local(&owner).unwrap();
        write
            .save_satellite_evidence(&[evidence("scene-private")])
            .unwrap();
        write.commit().unwrap();

        let read = store.begin_local(&other).unwrap();
        assert!(read.load_satellite_evidence().unwrap().is_empty());

        drop(read);
        drop(store);
        let _ = std::fs::remove_file(database);
    }
}
