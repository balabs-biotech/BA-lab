//! Authenticated STAC scene discovery and scoped SQLite persistence.

use cultureops_application_adapters::{
    search_and_persist_satellite_evidence, SatelliteEvidenceIngestionError, StacClientError,
    StacHttpTransport, StacItemSearchClient,
};
#[cfg(not(target_arch = "wasm32"))]
use cultureops_application_adapters::UreqStacHttpTransport;
use cultureops_core::{
    ApplicationTransaction, LocalStorageScope, SessionAuthenticationPort, SessionCredential,
};
use cultureops_green_tech::{SatelliteSceneEvidence, SatelliteSceneQuery};
use cultureops_storage_sqlite::{SqliteLocalStore, SqliteStorageError};

/// Authentication and ingestion failures for satellite scene discovery.
#[derive(Debug)]
pub enum SatelliteCatalogueRuntimeError<AuthenticationError> {
    MissingCredential,
    Authentication(AuthenticationError),
    ClientConfiguration(StacClientError),
    Ingestion(SatelliteEvidenceIngestionError<SqliteStorageError>),
}

/// Searches the configured provider catalogue and persists the complete validated
/// evidence batch in the authenticated user's local scope.
///
/// Provider access starts only after session authentication. The storage callback
/// commits all returned scene evidence in one SQLite transaction; a failed write
/// leaves no partial batch visible.
pub fn search_satellite_scenes_and_persist<S, T>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    client: &StacItemSearchClient<T>,
    query: &SatelliteSceneQuery,
    limit: u32,
) -> Result<Vec<SatelliteSceneEvidence>, SatelliteCatalogueRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
    T: StacHttpTransport,
{
    if credential.is_empty() {
        return Err(SatelliteCatalogueRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteCatalogueRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);

    search_and_persist_satellite_evidence(client, query, limit, |batch| {
        let mut transaction = store.begin_local(&scope)?;
        transaction.put_satellite_scene_evidence_batch(batch)?;
        transaction.commit()
    })
    .map_err(SatelliteCatalogueRuntimeError::Ingestion)
}

/// Uses the native HTTP transport and maintained Copernicus Sentinel-2 L2A
/// endpoint defaults, then persists results through the authenticated local cache.
/// Available on native targets (Android/desktop); web callers inject a browser transport.
#[cfg(not(target_arch = "wasm32"))]
pub fn search_copernicus_sentinel2_scenes<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    query: &SatelliteSceneQuery,
    limit: u32,
) -> Result<Vec<SatelliteSceneEvidence>, SatelliteCatalogueRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    let client = StacItemSearchClient::for_provider(
        cultureops_green_tech::EnvironmentalProvider::CopernicusSentinel2,
        UreqStacHttpTransport::default(),
    )
    .map_err(SatelliteCatalogueRuntimeError::ClientConfiguration)?;
    search_satellite_scenes_and_persist(sessions, credential, store, &client, query, limit)
}

/// Queries persisted scene evidence without a provider request.
/// Uses catalogue filters and preserves the complete asset descriptors.
pub fn query_cached_satellite_scenes<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    query: &SatelliteSceneQuery,
) -> Result<Vec<SatelliteSceneEvidence>, SatelliteCatalogueRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteCatalogueRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteCatalogueRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let storage_error = |error| {
        SatelliteCatalogueRuntimeError::Ingestion(SatelliteEvidenceIngestionError::Persistence(
            error,
        ))
    };
    let read = store.begin_local(&scope).map_err(storage_error)?;
    let evidence = read
        .list_satellite_scene_evidence()
        .map_err(storage_error)?;
    let catalogue = cultureops_green_tech::SatelliteSceneCatalogue::new(
        evidence.iter().map(|item| item.scene().clone()).collect(),
    )
    .map_err(|_| storage_error(SqliteStorageError::InvalidStoredSatelliteEvidence))?;
    let matching_ids: std::collections::HashSet<_> = catalogue
        .query(query)
        .into_iter()
        .map(|scene| scene.id().clone())
        .collect();
    let mut matches: Vec<_> = evidence
        .into_iter()
        .filter(|item| matching_ids.contains(item.scene().id()))
        .collect();
    matches.sort_by(|a, b| {
        b.scene()
            .acquired_at()
            .cmp(&a.scene().acquired_at())
            .then_with(|| a.scene().id().as_str().cmp(b.scene().id().as_str()))
    });
    read.commit().map_err(storage_error)?;
    Ok(matches)
}

/// Selects cached evidence from one provider and, optionally, one collection.
/// Other query constraints and ordering are identical to the shared cache query.
pub fn query_cached_satellite_provider<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    query: &SatelliteSceneQuery,
    provider: cultureops_green_tech::EnvironmentalProvider,
    collection: Option<&str>,
) -> Result<Vec<SatelliteSceneEvidence>, SatelliteCatalogueRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    let mut evidence = query_cached_satellite_scenes(sessions, credential, store, query)?;
    evidence.retain(|item| {
        item.scene().provider() == provider
            && collection.map_or(true, |name| item.scene().collection() == name)
    });
    Ok(evidence)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_core::{ApplicationContext, OrganizationId, RequestId, UserId};
    use cultureops_green_tech::{EnvironmentalProvider, SatelliteSceneQuery};
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TrustedSessions;

    impl SessionAuthenticationPort for TrustedSessions {
        type Error = &'static str;

        fn authenticate(
            &self,
            credential: &SessionCredential,
        ) -> Result<ApplicationContext, Self::Error> {
            if credential.expose_to_authenticator() != "valid-session" {
                return Err("invalid session");
            }
            Ok(ApplicationContext::new(
                UserId::parse("satellite-user").unwrap(),
                OrganizationId::parse("satellite-org").unwrap(),
                RequestId::parse("satellite-request").unwrap(),
            ))
        }
    }

    struct FixtureTransport {
        response: String,
    }

    impl StacHttpTransport for FixtureTransport {
        fn post_json(&self, _url: &str, _body: &str) -> Result<String, String> {
            Ok(self.response.clone())
        }

        fn get_json(&self, _url: &str) -> Result<String, String> {
            Err("unexpected pagination request".to_owned())
        }
    }

    fn database_path() -> std::path::PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("cultureops-satellite-runtime-{nonce}.sqlite"))
    }

    #[test]
    fn authenticated_stac_search_persists_scene_evidence_in_the_callers_scope() {
        let response = r#"{
            "type":"FeatureCollection",
            "features":[{
                "type":"Feature",
                "id":"S2A_RUNTIME_20260101",
                "collection":"sentinel-2-l2a",
                "bbox":[1.0,35.0,2.0,36.0],
                "properties":{"datetime":"2026-01-01T10:34:21Z","eo:cloud_cover":12.5},
                "assets":{
                    "B04":{"href":"https://assets.example.com/B04.tif","type":"image/tiff","roles":["data"]},
                    "B08":{"href":"https://assets.example.com/B08.tif","type":"image/tiff","roles":["data"]}
                },
                "links":[{"rel":"self","href":"https://catalogue.example/items/S2A_RUNTIME_20260101"}]
            }]
        }"#;
        let client = StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            FixtureTransport {
                response: response.to_owned(),
            },
        )
        .unwrap();
        let query =
            SatelliteSceneQuery::new(Some([0.0, 34.0, 3.0, 37.0]), None, None, Some(30.0)).unwrap();
        let database = database_path();
        let store = SqliteLocalStore::open(&database).unwrap();

        let scenes = search_satellite_scenes_and_persist(
            &TrustedSessions,
            &SessionCredential::new("valid-session"),
            &store,
            &client,
            &query,
            20,
        )
        .unwrap();

        assert_eq!(scenes.len(), 1);
        assert_eq!(scenes[0].scene().id().as_str(), "S2A_RUNTIME_20260101");

        let context = TrustedSessions
            .authenticate(&SessionCredential::new("valid-session"))
            .unwrap();
        let scope = LocalStorageScope::from_context(&context);
        let read = store.begin_local(&scope).unwrap();
        let stored = read.list_satellite_scene_evidence().unwrap();
        assert_eq!(stored, scenes);
        read.commit().unwrap();

        let other_scope = LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse("other-user").unwrap(),
            OrganizationId::parse("satellite-org").unwrap(),
            RequestId::parse("other-request").unwrap(),
        ));
        let other_read = store.begin_local(&other_scope).unwrap();
        assert!(other_read
            .list_satellite_scene_evidence()
            .unwrap()
            .is_empty());
        other_read.commit().unwrap();

        let cached = query_cached_satellite_scenes(
            &TrustedSessions,
            &SessionCredential::new("valid-session"),
            &store,
            &query,
        )
        .unwrap();
        assert_eq!(cached, scenes);
        assert_eq!(
            query_cached_satellite_provider(
                &TrustedSessions,
                &SessionCredential::new("valid-session"),
                &store,
                &query,
                EnvironmentalProvider::CopernicusSentinel2,
                Some("sentinel-2-l2a")
            )
            .unwrap(),
            scenes
        );
        assert!(query_cached_satellite_provider(
            &TrustedSessions,
            &SessionCredential::new("valid-session"),
            &store,
            &query,
            EnvironmentalProvider::NasaModis,
            None
        )
        .unwrap()
        .is_empty());
        assert!(query_cached_satellite_provider(
            &TrustedSessions,
            &SessionCredential::new("valid-session"),
            &store,
            &query,
            EnvironmentalProvider::CopernicusSentinel2,
            Some("other")
        )
        .unwrap()
        .is_empty());
        let excluded = SatelliteSceneQuery::new(None, None, None, Some(5.0)).unwrap();
        assert!(query_cached_satellite_scenes(
            &TrustedSessions,
            &SessionCredential::new("valid-session"),
            &store,
            &excluded
        )
        .unwrap()
        .is_empty());
        assert!(matches!(
            query_cached_satellite_scenes(
                &TrustedSessions,
                &SessionCredential::new(""),
                &store,
                &query
            ),
            Err(SatelliteCatalogueRuntimeError::MissingCredential)
        ));

        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_copernicus_search_entrypoint_authenticates_before_any_provider_request() {
        let database = database_path();
        let store = SqliteLocalStore::open(&database).unwrap();
        let query = SatelliteSceneQuery::new(None, None, None, None).unwrap();

        let result = search_copernicus_sentinel2_scenes(
            &TrustedSessions,
            &SessionCredential::new(""),
            &store,
            &query,
            10,
        );

        assert!(matches!(
            result,
            Err(SatelliteCatalogueRuntimeError::MissingCredential)
        ));
        drop(store);
        let _ = std::fs::remove_file(database);
    }

    #[test]
    fn satellite_search_rejects_missing_credentials_before_provider_access() {
        let client = StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            FixtureTransport {
                response: r#"{"type":"FeatureCollection","features":[]}"#.to_owned(),
            },
        )
        .unwrap();
        let query = SatelliteSceneQuery::new(None, None, None, None).unwrap();
        let database = database_path();
        let store = SqliteLocalStore::open(&database).unwrap();

        assert!(matches!(
            search_satellite_scenes_and_persist(
                &TrustedSessions,
                &SessionCredential::new(""),
                &store,
                &client,
                &query,
                10,
            ),
            Err(SatelliteCatalogueRuntimeError::MissingCredential)
        ));

        drop(store);
        let _ = std::fs::remove_file(database);
    }
}
