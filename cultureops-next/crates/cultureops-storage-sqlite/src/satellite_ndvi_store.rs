//! Tests for scoped persistence of derived Sentinel-2 NDVI products.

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
        ).unwrap();
        SatelliteSceneEvidence::new(scene, vec![
            SatelliteAssetDescriptor::new("B04", Some("image/tiff".to_owned()), vec!["data".to_owned()]).unwrap(),
            SatelliteAssetDescriptor::new("B08", Some("image/tiff".to_owned()), vec!["data".to_owned()]).unwrap(),
        ]).unwrap()
    }

    #[test]
    fn ndvi_product_round_trips_with_scene_provenance_in_scoped_sqlite() {
        let database = path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let scope = scope();
        let evidence = evidence();
        let product = SatelliteNdviProduct::new(
            &evidence, "B04", "B08", 80, 10, 2, -0.2, 0.8, 0.35,
        ).unwrap();

        let mut write = store.begin_local(&scope).unwrap();
        write.put_satellite_scene_evidence(&evidence).unwrap();
        write.put_satellite_ndvi_product(&product).unwrap();
        write.commit().unwrap();

        let read = store.begin_local(&scope).unwrap();
        let restored = read.load_satellite_ndvi_product("ndvi-scene-1").unwrap().unwrap();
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
        let product = SatelliteNdviProduct::new(
            &evidence, "B04", "B08", 1, 0, 0, 0.2, 0.2, 0.2,
        ).unwrap();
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
        assert!(read.load_satellite_ndvi_product("ndvi-scene-1").unwrap().is_none());
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(database);
    }
}
