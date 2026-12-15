//! Typed SQLite persistence for durable satellite scene evidence.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SqliteLocalStore;
    use cultureops_core::{
        ApplicationContext, LocalStorageScope, OrganizationId, RequestId, UserId,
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
            ).unwrap(),
            vec![SatelliteAssetDescriptor::new(
                "visual",
                Some("image/tiff".to_owned()),
                vec!["visual".to_owned(), "data".to_owned()],
            ).unwrap()],
        ).unwrap()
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
        write.save_satellite_evidence(&[evidence("scene-private")]).unwrap();
        write.commit().unwrap();

        let read = store.begin_local(&other).unwrap();
        assert!(read.load_satellite_evidence().unwrap().is_empty());

        drop(read);
        drop(store);
        let _ = std::fs::remove_file(database);
    }
}
