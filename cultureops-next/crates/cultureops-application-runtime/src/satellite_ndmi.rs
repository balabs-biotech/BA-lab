//! Authenticated runtime access to locally persisted Sentinel-2 NDMI products.

use cultureops_core::{
    ApplicationTransaction, LocalStorageScope, SessionAuthenticationPort, SessionCredential,
};
use cultureops_green_tech::{
    compare_ndmi_products, SatelliteNdmiError, SatelliteNdmiProduct, SatelliteNdmiTemporalChange,
    SatelliteNdmiTrend,
};
use cultureops_storage_sqlite::{SqliteLocalStore, SqliteStorageError};

/// Authentication and scoped-storage failures for NDMI access.
#[derive(Debug)]
pub enum SatelliteNdmiRuntimeError<AuthenticationError> {
    MissingCredential,
    Authentication(AuthenticationError),
    Domain(SatelliteNdmiError),
    Storage(SqliteStorageError),
}

/// Saves a validated NDMI product in the authenticated user's local SQLite scope.
/// Scene evidence and B08/B11 asset proofs must already exist in that scope.
pub fn save_satellite_ndmi_product<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    product: &SatelliteNdmiProduct,
) -> Result<(), SatelliteNdmiRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdmiRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdmiRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let mut transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdmiRuntimeError::Storage)?;
    transaction
        .put_satellite_ndmi_product(product)
        .map_err(SatelliteNdmiRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(SatelliteNdmiRuntimeError::Storage)
}

/// Loads and revalidates an NDMI product in the authenticated user's local scope.
pub fn load_satellite_ndmi_product<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    scene_id: &str,
) -> Result<Option<SatelliteNdmiProduct>, SatelliteNdmiRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdmiRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdmiRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdmiRuntimeError::Storage)?;
    let product = transaction
        .load_satellite_ndmi_product(scene_id)
        .map_err(SatelliteNdmiRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(SatelliteNdmiRuntimeError::Storage)?;
    Ok(product)
}

/// Lists provenance-validated NDMI products chronologically in the authenticated scope.
pub fn list_authenticated_satellite_ndmi_products<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
) -> Result<Vec<SatelliteNdmiProduct>, SatelliteNdmiRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdmiRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdmiRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdmiRuntimeError::Storage)?;
    let products = transaction
        .list_satellite_ndmi_products_chronological()
        .map_err(SatelliteNdmiRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(SatelliteNdmiRuntimeError::Storage)?;
    Ok(products)
}

/// Summarizes the authenticated user's compatible NDMI acquisition history.
pub fn summarize_authenticated_satellite_ndmi_trend<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
) -> Result<Option<SatelliteNdmiTrend>, SatelliteNdmiRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdmiRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdmiRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdmiRuntimeError::Storage)?;
    let trend = transaction
        .summarize_satellite_ndmi_trend_chronological()
        .map_err(SatelliteNdmiRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(SatelliteNdmiRuntimeError::Storage)?;
    Ok(trend)
}

/// Compares two persisted NDMI acquisitions inside one authenticated local scope.
/// Returns None if either scene has no calculated NDMI product.
pub fn compare_authenticated_satellite_ndmi_products<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    earlier_scene_id: &str,
    later_scene_id: &str,
) -> Result<Option<SatelliteNdmiTemporalChange>, SatelliteNdmiRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdmiRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdmiRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdmiRuntimeError::Storage)?;
    let earlier = transaction
        .load_satellite_ndmi_product(earlier_scene_id)
        .map_err(SatelliteNdmiRuntimeError::Storage)?;
    let later = transaction
        .load_satellite_ndmi_product(later_scene_id)
        .map_err(SatelliteNdmiRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(SatelliteNdmiRuntimeError::Storage)?;
    match (earlier, later) {
        (Some(earlier), Some(later)) => compare_ndmi_products(&earlier, &later)
            .map(Some)
            .map_err(SatelliteNdmiRuntimeError::Domain),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_core::{
        ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId, RequestId,
        SessionAuthenticationPort, SessionCredential, UserId,
    };
    use cultureops_green_tech::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteNdmiProduct, SatelliteScene,
        SatelliteSceneEvidence,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    fn database_path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-runtime-satellite-ndmi-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn context(user: &str) -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse(user).unwrap(),
            OrganizationId::parse("satellite-ndmi-runtime-org").unwrap(),
            RequestId::parse("satellite-ndmi-runtime-request").unwrap(),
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

    fn evidence(scene_id: &str, acquired_at: i64) -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            scene_id,
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            acquired_at,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            format!("https://catalogue.example/items/{scene_id}"),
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

    fn product(scene_id: &str, acquired_at: i64) -> SatelliteNdmiProduct {
        SatelliteNdmiProduct::new(
            &evidence(scene_id, acquired_at),
            "B08",
            "B11",
            80,
            10,
            -0.4,
            0.7,
            0.25,
        )
        .unwrap()
    }

    #[test]
    fn authenticated_runtime_saves_loads_and_lists_ndmi_in_acquisition_order() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context("ndmi-runtime-user"),
        };
        let credential = SessionCredential::new("verified-token");
        let scope = LocalStorageScope::from_context(&context("ndmi-runtime-user"));
        let earlier = evidence("runtime-ndmi-earlier", 1_700_000_000);
        let later = evidence("runtime-ndmi-later", 1_800_000_000);
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&later).unwrap();
        seed.put_satellite_scene_evidence(&earlier).unwrap();
        seed.commit().unwrap();

        let earlier_product = product("runtime-ndmi-earlier", 1_700_000_000);
        let later_product = product("runtime-ndmi-later", 1_800_000_000);
        save_satellite_ndmi_product(&sessions, &credential, &store, &later_product).unwrap();
        save_satellite_ndmi_product(&sessions, &credential, &store, &earlier_product).unwrap();

        assert_eq!(
            load_satellite_ndmi_product(&sessions, &credential, &store, "runtime-ndmi-earlier")
                .unwrap(),
            Some(earlier_product.clone())
        );
        assert_eq!(
            list_authenticated_satellite_ndmi_products(&sessions, &credential, &store).unwrap(),
            vec![earlier_product, later_product]
        );
        let trend = summarize_authenticated_satellite_ndmi_trend(&sessions, &credential, &store)
            .unwrap()
            .unwrap();
        assert_eq!(trend.sample_count(), 2);
        assert_eq!(trend.first_scene_id(), "runtime-ndmi-earlier");
        assert_eq!(trend.last_scene_id(), "runtime-ndmi-later");
        assert!((trend.net_mean_delta()).abs() < 1e-12);

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_runtime_compares_persisted_ndmi_acquisitions() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context("ndmi-runtime-comparison-user"),
        };
        let credential = SessionCredential::new("verified-token");
        let scope = LocalStorageScope::from_context(&context("ndmi-runtime-comparison-user"));
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&evidence("runtime-ndmi-compare-early", 1_700_000_000))
            .unwrap();
        seed.put_satellite_scene_evidence(&evidence("runtime-ndmi-compare-late", 1_800_000_000))
            .unwrap();
        seed.commit().unwrap();

        save_satellite_ndmi_product(
            &sessions,
            &credential,
            &store,
            &product("runtime-ndmi-compare-early", 1_700_000_000),
        )
        .unwrap();
        save_satellite_ndmi_product(
            &sessions,
            &credential,
            &store,
            &SatelliteNdmiProduct::new(
                &evidence("runtime-ndmi-compare-late", 1_800_000_000),
                "B08",
                "B11",
                80,
                10,
                -0.2,
                0.8,
                0.40,
            )
            .unwrap(),
        )
        .unwrap();

        let change = compare_authenticated_satellite_ndmi_products(
            &sessions,
            &credential,
            &store,
            "runtime-ndmi-compare-early",
            "runtime-ndmi-compare-late",
        )
        .unwrap()
        .unwrap();
        assert!((change.mean_delta() - 0.15).abs() < 1e-12);
        assert_eq!(
            compare_authenticated_satellite_ndmi_products(
                &sessions,
                &credential,
                &store,
                "missing",
                "runtime-ndmi-compare-late",
            )
            .unwrap(),
            None,
        );
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_runtime_keeps_ndmi_products_isolated_by_user_scope() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let owner = FakeSessions {
            context: context("ndmi-runtime-owner"),
        };
        let other = FakeSessions {
            context: context("ndmi-runtime-other"),
        };
        let credential = SessionCredential::new("verified-token");
        let scope = LocalStorageScope::from_context(&context("ndmi-runtime-owner"));
        let scene = evidence("runtime-ndmi-private", 1_800_000_000);
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&scene).unwrap();
        seed.commit().unwrap();
        let expected = product("runtime-ndmi-private", 1_800_000_000);
        save_satellite_ndmi_product(&owner, &credential, &store, &expected).unwrap();

        assert!(
            load_satellite_ndmi_product(&other, &credential, &store, "runtime-ndmi-private")
                .unwrap()
                .is_none()
        );
        assert!(matches!(
            list_authenticated_satellite_ndmi_products(&owner, &SessionCredential::new(""), &store),
            Err(SatelliteNdmiRuntimeError::MissingCredential)
        ));

        drop(store);
        let _ = std::fs::remove_file(path);
    }
}
