//! One authenticated chronological feed for field observations and satellite-derived evidence.

use cultureops_core::{
    ApplicationTransaction, LocalStorageScope, SessionAuthenticationPort, SessionCredential,
};
use cultureops_green_tech::{
    EnvironmentalContextQuery, EnvironmentalQueryError, EnvironmentalSiteRegister,
    ExternalEnvironmentalObservation, SatelliteNdmiProduct, SatelliteNdviProduct,
};
use cultureops_storage_sqlite::{SqliteLocalStore, SqliteStorageError};

/// A typed timeline item. Satellite summaries remain distinct from field observations.
#[derive(Clone, Debug, PartialEq)]
pub enum EnvironmentalEvidenceTimelineEntry {
    Observation(ExternalEnvironmentalObservation),
    SatelliteNdvi(SatelliteNdviProduct),
    SatelliteNdmi(SatelliteNdmiProduct),
}

impl EnvironmentalEvidenceTimelineEntry {
    /// Timestamp used for chronological ordering: observation start or scene acquisition.
    pub fn timestamp(&self) -> i64 {
        match self {
            Self::Observation(observation) => observation.observed_from(),
            Self::SatelliteNdvi(product) => product.acquired_at(),
            Self::SatelliteNdmi(product) => product.acquired_at(),
        }
    }

    fn source_order(&self) -> u8 {
        match self {
            Self::Observation(_) => 0,
            Self::SatelliteNdvi(_) => 1,
            Self::SatelliteNdmi(_) => 2,
        }
    }
}

/// Failure stages for loading the authenticated environmental evidence timeline.
#[derive(Debug)]
pub enum EnvironmentalTimelineRuntimeError<E> {
    MissingCredential,
    Authentication(E),
    Storage(SqliteStorageError),
    Query(EnvironmentalQueryError),
    UnknownSite,
}

/// Loads environmental observations and persisted satellite-index products in one
/// authenticated SQLite transaction, then merges them into a deterministic timeline.
/// Source types and provenance are preserved; NDVI summaries are never relabelled
/// as direct weather or field measurements.
pub fn load_authenticated_environmental_evidence_timeline<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    sites: &EnvironmentalSiteRegister,
) -> Result<Vec<EnvironmentalEvidenceTimelineEntry>, EnvironmentalTimelineRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(EnvironmentalTimelineRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalTimelineRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(EnvironmentalTimelineRuntimeError::Storage)?;

    let observations = transaction
        .load_environmental_observations(sites)
        .map_err(EnvironmentalTimelineRuntimeError::Storage)?;
    let satellite_products = transaction
        .list_satellite_ndvi_products_chronological()
        .map_err(EnvironmentalTimelineRuntimeError::Storage)?;
    let moisture_products = transaction
        .list_satellite_ndmi_products_chronological()
        .map_err(EnvironmentalTimelineRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(EnvironmentalTimelineRuntimeError::Storage)?;

    let mut timeline = observations
        .observations()
        .iter()
        .cloned()
        .map(EnvironmentalEvidenceTimelineEntry::Observation)
        .collect::<Vec<_>>();
    timeline.extend(
        satellite_products
            .into_iter()
            .map(EnvironmentalEvidenceTimelineEntry::SatelliteNdvi),
    );
    timeline.extend(
        moisture_products
            .into_iter()
            .map(EnvironmentalEvidenceTimelineEntry::SatelliteNdmi),
    );
    timeline.sort_by_key(|entry| (entry.timestamp(), entry.source_order()));
    Ok(timeline)
}

/// Loads a location- and time-bounded environmental feed. Field observations
/// must be fully contained in the requested half-open interval; satellite NDVI
/// products must be acquired in that interval and cover the registered site.
pub fn load_authenticated_environmental_evidence_for_query<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    sites: &EnvironmentalSiteRegister,
    query: &EnvironmentalContextQuery,
) -> Result<Vec<EnvironmentalEvidenceTimelineEntry>, EnvironmentalTimelineRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    let site = sites
        .site(query.location_id())
        .map_err(|_| EnvironmentalTimelineRuntimeError::UnknownSite)?;
    let timeline =
        load_authenticated_environmental_evidence_timeline(sessions, credential, store, sites)?;

    let observations = timeline
        .iter()
        .filter_map(|entry| match entry {
            EnvironmentalEvidenceTimelineEntry::Observation(observation)
                if observation.location_id() == query.location_id()
                    && observation.observed_from() >= query.observed_from()
                    && observation.observed_from() < query.observed_until()
                    && observation.observed_until() <= query.observed_until() =>
            {
                Some(observation.clone())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    query
        .validate_results(&observations)
        .map_err(EnvironmentalTimelineRuntimeError::Query)?;

    let mut selected = timeline
        .into_iter()
        .filter(|entry| match entry {
            EnvironmentalEvidenceTimelineEntry::Observation(observation) => {
                observation.location_id() == query.location_id()
                    && observation.observed_from() >= query.observed_from()
                    && observation.observed_from() < query.observed_until()
                    && observation.observed_until() <= query.observed_until()
            }
            EnvironmentalEvidenceTimelineEntry::SatelliteNdvi(product) => {
                let [west, south, east, north] = product.bbox_wgs84();
                product.acquired_at() >= query.observed_from()
                    && product.acquired_at() < query.observed_until()
                    && (west..=east).contains(&site.longitude())
                    && (south..=north).contains(&site.latitude())
            }
            EnvironmentalEvidenceTimelineEntry::SatelliteNdmi(product) => {
                let [west, south, east, north] = product.bbox_wgs84();
                product.acquired_at() >= query.observed_from()
                    && product.acquired_at() < query.observed_until()
                    && (west..=east).contains(&site.longitude())
                    && (south..=north).contains(&site.latitude())
            }
        })
        .collect::<Vec<_>>();
    selected.sort_by_key(|entry| (entry.timestamp(), entry.source_order()));
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_core::{
        ApplicationContext, ApplicationTransaction, OrganizationId, RequestId,
        SessionAuthenticationPort, UserId,
    };
    use cultureops_green_tech::{
        EnvironmentalLocationId, EnvironmentalObservationId, EnvironmentalObservationKind,
        EnvironmentalObservationRegister, EnvironmentalProvider, EnvironmentalQuality,
        EnvironmentalSite, ExternalEnvironmentalObservation, SatelliteAssetDescriptor,
        SatelliteNdmiProduct, SatelliteScene, SatelliteSceneEvidence,
    };
    use cultureops_storage_sqlite::SqliteLocalStore;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    fn database_path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-environmental-timeline-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn context(user: &str) -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse(user).unwrap(),
            OrganizationId::parse("environmental-timeline-org").unwrap(),
            RequestId::parse("environmental-timeline-request").unwrap(),
        )
    }

    struct Sessions(ApplicationContext);

    impl SessionAuthenticationPort for Sessions {
        type Error = &'static str;

        fn authenticate(
            &self,
            credential: &SessionCredential,
        ) -> Result<ApplicationContext, Self::Error> {
            if credential.expose_to_authenticator() == "verified" {
                Ok(self.0.clone())
            } else {
                Err("invalid session")
            }
        }
    }

    fn sites() -> EnvironmentalSiteRegister {
        EnvironmentalSiteRegister::new(vec![EnvironmentalSite::new(
            EnvironmentalLocationId::parse("timeline-plot").unwrap(),
            "Timeline plot",
            36.75,
            3.05,
            None,
        )
        .unwrap()])
        .unwrap()
    }

    fn observation(id: &str, start: i64) -> ExternalEnvironmentalObservation {
        ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse(id).unwrap(),
            EnvironmentalLocationId::parse("timeline-plot").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "T2M",
            24.0,
            "C",
            start,
            start + 86_400,
            start + 90_000,
            Some(25_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/",
        )
        .unwrap()
    }

    fn satellite_evidence() -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            "timeline-sentinel-scene",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_000_000,
            Some(3.0),
            [2.9, 36.6, 3.2, 36.9],
            "https://catalogue.example/items/timeline-sentinel-scene",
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

    #[test]
    fn authenticated_timeline_merges_weather_and_satellite_products_chronologically() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let owner = Sessions(context("timeline-owner"));
        let credential = SessionCredential::new("verified");
        let scope = LocalStorageScope::from_context(&context("timeline-owner"));
        let sites = sites();

        let early = observation("timeline-weather-early", 1_700_000_000);
        let late = observation("timeline-weather-late", 1_900_000_000);
        let observations =
            EnvironmentalObservationRegister::new(vec![early, late], &sites).unwrap();
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&satellite_evidence())
            .unwrap();
        let product = SatelliteNdviProduct::new(
            &satellite_evidence(),
            "B04",
            "B08",
            80,
            10,
            2,
            -0.2,
            0.8,
            0.35,
        )
        .unwrap();
        seed.put_satellite_ndvi_product(&product).unwrap();
        let moisture_product =
            SatelliteNdmiProduct::new(&satellite_evidence(), "B08", "B11", 75, 15, -0.5, 0.6, 0.2)
                .unwrap();
        seed.put_satellite_ndmi_product(&moisture_product).unwrap();
        seed.upsert_environmental_observations(&observations)
            .unwrap();
        seed.commit().unwrap();

        let timeline =
            load_authenticated_environmental_evidence_timeline(&owner, &credential, &store, &sites)
                .unwrap();
        assert_eq!(timeline.len(), 4);
        assert_eq!(timeline[0].timestamp(), 1_700_000_000);
        assert!(matches!(
            &timeline[0],
            EnvironmentalEvidenceTimelineEntry::Observation(_)
        ));
        assert_eq!(timeline[1].timestamp(), 1_800_000_000);
        assert!(matches!(
            &timeline[1],
            EnvironmentalEvidenceTimelineEntry::SatelliteNdvi(_)
        ));
        assert_eq!(timeline[2].timestamp(), 1_800_000_000);
        assert!(matches!(
            &timeline[2],
            EnvironmentalEvidenceTimelineEntry::SatelliteNdmi(_)
        ));
        assert_eq!(timeline[3].timestamp(), 1_900_000_000);
        assert!(matches!(
            &timeline[3],
            EnvironmentalEvidenceTimelineEntry::Observation(_)
        ));

        let query = EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("timeline-plot").unwrap(),
            1_750_000_000,
            1_850_000_000,
        )
        .unwrap();
        let queried = load_authenticated_environmental_evidence_for_query(
            &owner,
            &credential,
            &store,
            &sites,
            &query,
        )
        .unwrap();
        assert_eq!(queried.len(), 2);
        assert!(matches!(
            &queried[0],
            EnvironmentalEvidenceTimelineEntry::SatelliteNdvi(_)
        ));
        assert!(matches!(
            &queried[1],
            EnvironmentalEvidenceTimelineEntry::SatelliteNdmi(_)
        ));

        let offsite = EnvironmentalSiteRegister::new(vec![EnvironmentalSite::new(
            EnvironmentalLocationId::parse("timeline-plot").unwrap(),
            "Offsite",
            0.0,
            0.0,
            None,
        )
        .unwrap()])
        .unwrap();
        assert!(load_authenticated_environmental_evidence_for_query(
            &owner,
            &credential,
            &store,
            &offsite,
            &query,
        )
        .unwrap()
        .is_empty());

        let other = Sessions(context("timeline-other-user"));
        assert!(load_authenticated_environmental_evidence_timeline(
            &other,
            &credential,
            &store,
            &sites,
        )
        .unwrap()
        .is_empty());

        drop(store);
        let _ = std::fs::remove_file(path);
    }
}
