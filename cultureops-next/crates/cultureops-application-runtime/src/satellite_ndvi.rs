//! Authenticated runtime access to locally persisted satellite NDVI products.

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_core::{
        ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId,
        RequestId, SessionAuthenticationPort, SessionCredential, UserId,
    };
    use cultureops_green_tech::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteNdviProduct, SatelliteScene,
        SatelliteSceneEvidence,
    };
    use cultureops_storage_sqlite::SqliteLocalStore;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    fn database_path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-runtime-satellite-ndvi-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn context(user: &str) -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse(user).unwrap(),
            OrganizationId::parse("satellite-runtime-org").unwrap(),
            RequestId::parse("satellite-runtime-request").unwrap(),
        )
    }

    struct FakeSessions {
        context: ApplicationContext,
    }

    impl SessionAuthenticationPort for FakeSessions {
        type Error = &'static str;

        fn authenticate(
            &self,
            credential: &SessionCredential,
        ) -> Result<ApplicationContext, Self::Error> {
            if credential.expose_to_authenticator() != "verified-token" {
                return Err("invalid session");
            }
            Ok(self.context.clone())
        }
    }

    fn evidence() -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            "runtime-ndvi-scene",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_000_000,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/runtime-ndvi-scene",
        )
        .unwrap();
        SatelliteSceneEvidence::new(
            scene,
            vec![
                SatelliteAssetDescriptor::new("B04", Some("image/tiff".to_owned()), vec!["data".to_owned()]).unwrap(),
                SatelliteAssetDescriptor::new("B08", Some("image/tiff".to_owned()), vec!["data".to_owned()]).unwrap(),
            ],
        )
        .unwrap()
    }

    fn product() -> SatelliteNdviProduct {
        SatelliteNdviProduct::new(&evidence(), "B04", "B08", 80, 10, 2, -0.2, 0.8, 0.35).unwrap()
    }

    #[test]
    fn authenticated_runtime_saves_and_loads_ndvi_product_in_local_scope() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions { context: context("satellite-runtime-user") };
        let credential = SessionCredential::new("verified-token");
        let scope = LocalStorageScope::from_context(&context("satellite-runtime-user"));
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&evidence()).unwrap();
        seed.commit().unwrap();

        save_satellite_ndvi_product(&sessions, &credential, &store, &product()).unwrap();
        let restored = load_satellite_ndvi_product(
            &sessions, &credential, &store, "runtime-ndvi-scene",
        ).unwrap().unwrap();
        assert_eq!(restored, product());

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_runtime_does_not_expose_another_users_ndvi_product() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let owner = FakeSessions { context: context("satellite-owner") };
        let other = FakeSessions { context: context("satellite-other") };
        let credential = SessionCredential::new("verified-token");
        let scope = LocalStorageScope::from_context(&context("satellite-owner"));
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&evidence()).unwrap();
        seed.commit().unwrap();
        save_satellite_ndvi_product(&owner, &credential, &store, &product()).unwrap();

        assert!(load_satellite_ndvi_product(
            &other, &credential, &store, "runtime-ndvi-scene",
        ).unwrap().is_none());

        drop(store);
        let _ = std::fs::remove_file(path);
    }
}
