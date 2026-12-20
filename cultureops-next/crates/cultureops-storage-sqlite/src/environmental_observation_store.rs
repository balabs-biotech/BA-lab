//! Typed persistence for Green Tech provider observations on generic local records.
//!
//! This adapter reuses the existing `local_records` table. It does not add a
//! table, change the SQLite schema version, or alter synchronization payloads.

use crate::{SqliteStorageError, SqliteTransaction};
use cultureops_green_tech::{
    EnvironmentalLocationId, EnvironmentalObservationId, EnvironmentalObservationKind,
    EnvironmentalObservationRegister, EnvironmentalProvider, EnvironmentalQuality,
    EnvironmentalSiteRegister, ExternalEnvironmentalObservation,
};
use serde_json::{json, Value};

const RECORD_TYPE: &str = "green-tech.environmental-observation.v1";

impl SqliteTransaction {
    /// Persists every observation in one validated register as an atomic batch.
    ///
    /// The caller controls the surrounding transaction and decides when it is
    /// committed. A duplicate or invalid write rolls back this batch to its
    /// savepoint even if the caller subsequently commits other work.
    pub fn save_environmental_observations(
        &mut self,
        register: &EnvironmentalObservationRegister,
    ) -> Result<(), SqliteStorageError> {
        let records = register
            .observations()
            .iter()
            .map(|observation| {
                (
                    observation.id().as_str().to_owned(),
                    encode_observation(observation),
                )
            })
            .collect::<Vec<_>>();
        self.put_records_batch(RECORD_TYPE, &records)
    }

    /// Upserts provider revisions by their stable observation IDs.
    /// This is separate from append-only save semantics used by ordinary batches.
    pub fn upsert_environmental_observations(
        &mut self,
        register: &EnvironmentalObservationRegister,
    ) -> Result<(), SqliteStorageError> {
        let records = register
            .observations()
            .iter()
            .map(|observation| {
                (
                    observation.id().as_str().to_owned(),
                    encode_observation(observation),
                )
            })
            .collect::<Vec<_>>();
        self.upsert_records_batch(RECORD_TYPE, &records)
    }

    /// Loads only this transaction's user/organization observations and
    /// revalidates every record against the canonical site register.
    pub fn load_environmental_observations(
        &self,
        sites: &EnvironmentalSiteRegister,
    ) -> Result<EnvironmentalObservationRegister, SqliteStorageError> {
        let observations = self
            .list_records(RECORD_TYPE)?
            .into_iter()
            .map(|(record_id, payload)| {
                let observation = decode_observation(&payload)?;
                if observation.id().as_str() != record_id {
                    return Err(SqliteStorageError::InvalidStoredEnvironmentalObservation);
                }
                Ok(observation)
            })
            .collect::<Result<Vec<_>, _>>()?;

        EnvironmentalObservationRegister::new(observations, sites)
            .map_err(|_| SqliteStorageError::InvalidStoredEnvironmentalObservation)
    }
}

fn encode_observation(observation: &ExternalEnvironmentalObservation) -> String {
    json!({
        "id": observation.id().as_str(),
        "location_id": observation.location_id().as_str(),
        "provider": provider_code(observation.provider()),
        "dataset": observation.dataset(),
        "parameter_code": observation.parameter_code(),
        "value": observation.value(),
        "unit_code": observation.unit_code(),
        "observed_from": observation.observed_from(),
        "observed_until": observation.observed_until(),
        "retrieved_at": observation.retrieved_at(),
        "spatial_resolution_m": observation.spatial_resolution_m(),
        "kind": kind_code(observation.kind()),
        "quality": quality_code(observation.quality()),
        "source_url": observation.source_url(),
        "source_metadata_json": observation.source_metadata_json()
    })
    .to_string()
}

fn decode_observation(
    payload: &str,
) -> Result<ExternalEnvironmentalObservation, SqliteStorageError> {
    let value: Value = serde_json::from_str(payload)
        .map_err(|_| SqliteStorageError::InvalidStoredEnvironmentalObservation)?;
    let string = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .ok_or(SqliteStorageError::InvalidStoredEnvironmentalObservation)
    };
    let integer = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_i64)
            .ok_or(SqliteStorageError::InvalidStoredEnvironmentalObservation)
    };
    let number = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_f64)
            .ok_or(SqliteStorageError::InvalidStoredEnvironmentalObservation)
    };
    let resolution = match value.get("spatial_resolution_m") {
        Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_f64()
                .ok_or(SqliteStorageError::InvalidStoredEnvironmentalObservation)?,
        ),
        None => return Err(SqliteStorageError::InvalidStoredEnvironmentalObservation),
    };

    let source_metadata_json = match value.get("source_metadata_json") {
        None | Some(Value::Null) => None,
        Some(Value::String(metadata)) => Some(metadata.clone()),
        _ => return Err(SqliteStorageError::InvalidStoredEnvironmentalObservation),
    };

    let observation = ExternalEnvironmentalObservation::new(
        EnvironmentalObservationId::parse(string("id")?)
            .map_err(|_| SqliteStorageError::InvalidStoredEnvironmentalObservation)?,
        EnvironmentalLocationId::parse(string("location_id")?)
            .map_err(|_| SqliteStorageError::InvalidStoredEnvironmentalObservation)?,
        parse_provider(string("provider")?)?,
        string("dataset")?,
        string("parameter_code")?,
        number("value")?,
        string("unit_code")?,
        integer("observed_from")?,
        integer("observed_until")?,
        integer("retrieved_at")?,
        resolution,
        parse_kind(string("kind")?)?,
        parse_quality(string("quality")?)?,
        string("source_url")?,
    )
    .map_err(|_| SqliteStorageError::InvalidStoredEnvironmentalObservation)?;

    match source_metadata_json {
        Some(metadata) => observation
            .with_source_metadata_json(metadata)
            .map_err(|_| SqliteStorageError::InvalidStoredEnvironmentalObservation),
        None => Ok(observation),
    }
}

fn provider_code(provider: EnvironmentalProvider) -> &'static str {
    match provider {
        EnvironmentalProvider::NasaPower => "nasa_power",
        EnvironmentalProvider::CopernicusSentinel2 => "copernicus_sentinel_2",
        EnvironmentalProvider::EarthSearchAws => "earth_search_aws",
        EnvironmentalProvider::NasaModis => "nasa_modis",
    }
}

fn parse_provider(value: &str) -> Result<EnvironmentalProvider, SqliteStorageError> {
    match value {
        "nasa_power" => Ok(EnvironmentalProvider::NasaPower),
        "copernicus_sentinel_2" => Ok(EnvironmentalProvider::CopernicusSentinel2),
        "earth_search_aws" => Ok(EnvironmentalProvider::EarthSearchAws),
        "nasa_modis" => Ok(EnvironmentalProvider::NasaModis),
        _ => Err(SqliteStorageError::InvalidStoredEnvironmentalObservation),
    }
}

fn kind_code(kind: EnvironmentalObservationKind) -> &'static str {
    match kind {
        EnvironmentalObservationKind::GriddedEstimate => "gridded_estimate",
        EnvironmentalObservationKind::SatelliteDerivedAggregate => "satellite_derived_aggregate",
    }
}

fn parse_kind(value: &str) -> Result<EnvironmentalObservationKind, SqliteStorageError> {
    match value {
        "gridded_estimate" => Ok(EnvironmentalObservationKind::GriddedEstimate),
        "satellite_derived_aggregate" => {
            Ok(EnvironmentalObservationKind::SatelliteDerivedAggregate)
        }
        _ => Err(SqliteStorageError::InvalidStoredEnvironmentalObservation),
    }
}

fn quality_code(quality: EnvironmentalQuality) -> &'static str {
    match quality {
        EnvironmentalQuality::Accepted => "accepted",
        EnvironmentalQuality::Suspect => "suspect",
        EnvironmentalQuality::NoData => "no_data",
        EnvironmentalQuality::CloudContaminated => "cloud_contaminated",
    }
}

fn parse_quality(value: &str) -> Result<EnvironmentalQuality, SqliteStorageError> {
    match value {
        "accepted" => Ok(EnvironmentalQuality::Accepted),
        "suspect" => Ok(EnvironmentalQuality::Suspect),
        "no_data" => Ok(EnvironmentalQuality::NoData),
        "cloud_contaminated" => Ok(EnvironmentalQuality::CloudContaminated),
        _ => Err(SqliteStorageError::InvalidStoredEnvironmentalObservation),
    }
}

#[cfg(test)]
mod tests {
    use crate::environmental_observation_store::{
        encode_observation, parse_provider, provider_code, RECORD_TYPE,
    };
    use crate::{SqliteLocalStore, SqliteStorageError};
    use cultureops_core::{
        ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId, RequestId,
        UserId,
    };
    use cultureops_green_tech::{
        EnvironmentalContextProviderPort, EnvironmentalContextQuery, EnvironmentalLocationId,
        EnvironmentalObservationId, EnvironmentalObservationKind, EnvironmentalObservationRegister,
        EnvironmentalProvider, EnvironmentalQuality, EnvironmentalSite, EnvironmentalSiteRegister,
        ExternalEnvironmentalObservation,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    fn database_path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-environmental-store-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn scope(user: &str, organization: &str) -> LocalStorageScope {
        LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse(user).unwrap(),
            OrganizationId::parse(organization).unwrap(),
            RequestId::parse("environmental-store-test").unwrap(),
        ))
    }

    fn sites() -> EnvironmentalSiteRegister {
        EnvironmentalSiteRegister::new(vec![EnvironmentalSite::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            "Field A",
            36.75,
            3.05,
            Some(120.0),
        )
        .unwrap()])
        .unwrap()
    }

    fn observation(id: &str, value: f64) -> ExternalEnvironmentalObservation {
        ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse(id).unwrap(),
            EnvironmentalLocationId::parse("field-a").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "T2M",
            value,
            "C",
            1_700_000_000,
            1_700_086_400,
            1_700_100_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap()
    }
    struct StaticEnvironmentalProvider {
        observations: Vec<ExternalEnvironmentalObservation>,
    }

    impl EnvironmentalContextProviderPort for StaticEnvironmentalProvider {
        type Error = &'static str;

        fn fetch_observations(
            &self,
            _query: &EnvironmentalContextQuery,
        ) -> Result<Vec<ExternalEnvironmentalObservation>, Self::Error> {
            Ok(self.observations.clone())
        }
    }

    #[test]
    fn modis_provider_code_round_trips_through_environmental_observation_storage() {
        assert_eq!(
            provider_code(EnvironmentalProvider::NasaModis),
            "nasa_modis"
        );
        assert_eq!(
            parse_provider("nasa_modis").unwrap(),
            EnvironmentalProvider::NasaModis
        );
    }

    #[test]
    fn provider_ingestion_validates_and_persists_through_sqlite_as_one_application_flow() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let scope = scope("user-a", "org-a");
        let sites = sites();
        let current = EnvironmentalObservationRegister::default();
        let provider = StaticEnvironmentalProvider {
            observations: vec![observation("power-ingested", 23.0)],
        };
        let query = EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            1_699_999_999,
            1_700_086_401,
        )
        .unwrap();

        let ingested = cultureops_application_adapters::ingest_and_persist_environmental_context(
            &provider,
            &query,
            &current,
            &sites,
            |register| {
                let mut transaction = store.begin_local(&scope).map_err(|_| "begin failed")?;
                transaction
                    .save_environmental_observations(register)
                    .map_err(|_| "save failed")?;
                transaction.commit().map_err(|_| "commit failed")
            },
        )
        .unwrap();

        assert_eq!(ingested.observations().len(), 1);
        let read = store.begin_local(&scope).unwrap();
        let restored = read.load_environmental_observations(&sites).unwrap();
        assert_eq!(restored, ingested);

        drop(read);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn nasa_power_provider_ingests_and_persists_real_decoded_daily_series() {
        use cultureops_application_adapters::{
            NasaPowerClock, NasaPowerDailyClient, NasaPowerEnvironmentalContextProvider,
            NasaPowerHttpTransport,
        };

        struct FixtureTransport;
        impl NasaPowerHttpTransport for FixtureTransport {
            fn get(&self, url: &str) -> Result<String, String> {
                assert!(url.starts_with("https://power.larc.nasa.gov/api/temporal/daily/point?"));
                Ok(r#"{
                    "properties":{"parameter":{
                        "T2M":{"20200101":1.36,"20200102":-999.0},
                        "RH2M":{"20200101":65.0}
                    }},
                    "parameters":{
                        "T2M":{"units":"C"},
                        "RH2M":{"units":"%"}
                    }
                }"#
                .to_owned())
            }
        }

        struct FixedClock;
        impl NasaPowerClock for FixedClock {
            fn unix_timestamp(&self) -> i64 {
                1_800_100_000
            }
        }

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let scope = scope("user-nasa-integration", "org-nasa-integration");
        let sites = sites();
        let current = EnvironmentalObservationRegister::default();
        let provider = NasaPowerEnvironmentalContextProvider::new(
            NasaPowerDailyClient::new(FixtureTransport),
            sites.clone(),
            FixedClock,
            vec!["T2M".to_owned(), "RH2M".to_owned()],
        );
        let query = EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            1_577_836_800,
            1_578_009_600,
        )
        .unwrap();

        let ingested = cultureops_application_adapters::ingest_and_persist_environmental_context(
            &provider,
            &query,
            &current,
            &sites,
            |register| {
                let mut transaction = store.begin_local(&scope).map_err(|_| "begin failed")?;
                transaction
                    .save_environmental_observations(register)
                    .map_err(|_| "save failed")?;
                transaction.commit().map_err(|_| "commit failed")
            },
        )
        .unwrap();

        assert_eq!(ingested.observations().len(), 3);
        assert!(ingested.observations().iter().any(|observation| {
            observation.parameter_code() == "T2M"
                && observation.quality() == EnvironmentalQuality::NoData
                && observation.value() == -999.0
        }));

        let read = store.begin_local(&scope).unwrap();
        let restored = read.load_environmental_observations(&sites).unwrap();
        assert_eq!(restored, ingested);
        assert_eq!(restored.observations().len(), 3);

        drop(read);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn environmental_observations_survive_sqlite_reopen_with_provenance_and_quality() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let scope = scope("user-a", "org-a");
        let register =
            EnvironmentalObservationRegister::new(vec![observation("power-1", 21.5)], &sites())
                .unwrap();

        let mut write = store.begin_local(&scope).unwrap();
        write.save_environmental_observations(&register).unwrap();
        write.commit().unwrap();
        drop(store);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let read = reopened.begin_local(&scope).unwrap();
        let restored = read.load_environmental_observations(&sites()).unwrap();

        assert_eq!(restored, register);
        let stored = &restored.observations()[0];
        assert_eq!(stored.provider(), EnvironmentalProvider::NasaPower);
        assert_eq!(stored.quality(), EnvironmentalQuality::Accepted);
        assert_eq!(
            stored.source_url(),
            "https://power.larc.nasa.gov/api/temporal/daily"
        );

        drop(read);
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn environmental_observations_are_isolated_by_user_and_organization() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let owner = scope("user-a", "org-a");
        let other_user = scope("user-b", "org-a");
        let register = EnvironmentalObservationRegister::new(
            vec![observation("power-private", 19.0)],
            &sites(),
        )
        .unwrap();

        let mut write = store.begin_local(&owner).unwrap();
        write.save_environmental_observations(&register).unwrap();
        write.commit().unwrap();

        let read = store.begin_local(&other_user).unwrap();
        assert!(read
            .load_environmental_observations(&sites())
            .unwrap()
            .observations()
            .is_empty());

        drop(read);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn environmental_observation_record_key_must_match_payload_identity() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let scope = scope("user-a", "org-a");
        let mut write = store.begin_local(&scope).unwrap();
        write
            .put_record(
                RECORD_TYPE,
                "power-record-key",
                &encode_observation(&observation("power-payload-id", 21.0)),
            )
            .unwrap();
        write.commit().unwrap();

        let read = store.begin_local(&scope).unwrap();
        assert!(matches!(
            read.load_environmental_observations(&sites()),
            Err(SqliteStorageError::InvalidStoredEnvironmentalObservation)
        ));

        drop(read);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn failed_environmental_batch_does_not_leave_partial_records_if_transaction_commits() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let scope = scope("user-a", "org-a");

        let initial = EnvironmentalObservationRegister::new(
            vec![observation("power-existing", 20.0)],
            &sites(),
        )
        .unwrap();
        let mut write = store.begin_local(&scope).unwrap();
        write.save_environmental_observations(&initial).unwrap();
        write.commit().unwrap();

        let incoming = EnvironmentalObservationRegister::new(
            vec![
                observation("power-new", 22.0),
                observation("power-existing", 20.0),
            ],
            &sites(),
        )
        .unwrap();
        let mut append = store.begin_local(&scope).unwrap();
        assert!(append.save_environmental_observations(&incoming).is_err());
        // Commit deliberately: batch atomicity must not depend on the caller
        // remembering to drop the entire surrounding transaction.
        append.commit().unwrap();

        let read = store.begin_local(&scope).unwrap();
        let restored = read.load_environmental_observations(&sites()).unwrap();
        assert_eq!(restored.observations().len(), 1);
        assert!(restored
            .observation(&EnvironmentalObservationId::parse("power-new").unwrap())
            .is_none());

        drop(read);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn environmental_source_metadata_survives_sqlite_reopen() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let scope = scope("user-metadata", "org-metadata");
        let enriched = observation("power-metadata", 18.5)
            .with_source_metadata_json(
                r#"{"source_parameter":"T2M","source_time_standard":"NASA POWER daily local solar time"}"#,
            )
            .unwrap();
        let register = EnvironmentalObservationRegister::new(vec![enriched], &sites()).unwrap();

        let mut write = store.begin_local(&scope).unwrap();
        write.save_environmental_observations(&register).unwrap();
        write.commit().unwrap();
        drop(store);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let read = reopened.begin_local(&scope).unwrap();
        let restored = read.load_environmental_observations(&sites()).unwrap();
        assert_eq!(
            restored.observations()[0].source_metadata_json(),
            Some(
                r#"{"source_parameter":"T2M","source_time_standard":"NASA POWER daily local solar time"}"#
            )
        );

        drop(read);
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn environmental_observation_upsert_replaces_provider_revision_and_metadata() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let scope = scope("user-upsert", "org-upsert");
        let initial = EnvironmentalObservationRegister::new(
            vec![observation("power-revision", 20.0)],
            &sites(),
        )
        .unwrap();
        let mut write = store.begin_local(&scope).unwrap();
        write.save_environmental_observations(&initial).unwrap();
        write.commit().unwrap();

        let revised = observation("power-revision", 24.5)
            .with_source_metadata_json(r#"{"revision":"provider-refresh-2"}"#)
            .unwrap();
        let revised_register =
            EnvironmentalObservationRegister::new(vec![revised], &sites()).unwrap();
        let mut update = store.begin_local(&scope).unwrap();
        update
            .upsert_environmental_observations(&revised_register)
            .unwrap();
        update.commit().unwrap();

        let read = store.begin_local(&scope).unwrap();
        let restored = read.load_environmental_observations(&sites()).unwrap();
        assert_eq!(restored.observations().len(), 1);
        assert_eq!(restored.observations()[0].value(), 24.5);
        assert_eq!(
            restored.observations()[0].source_metadata_json(),
            Some(r#"{"revision":"provider-refresh-2"}"#)
        );

        drop(read);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn provider_refresh_replaces_existing_sqlite_observation_in_one_application_flow() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let scope = scope("user-refresh", "org-refresh");
        let sites = sites();
        let initial = EnvironmentalObservationRegister::new(
            vec![observation("power-revision", 20.0)],
            &sites,
        )
        .unwrap();
        let mut seed = store.begin_local(&scope).unwrap();
        seed.save_environmental_observations(&initial).unwrap();
        seed.commit().unwrap();

        let provider = StaticEnvironmentalProvider {
            observations: vec![observation("power-revision", 26.0)],
        };
        let query = EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            1_699_999_999,
            1_700_086_401,
        )
        .unwrap();

        let refreshed =
            cultureops_application_adapters::ingest_and_upsert_persist_environmental_context(
                &provider,
                &query,
                &initial,
                &sites,
                |register| {
                    let mut transaction = store.begin_local(&scope).map_err(|_| "begin failed")?;
                    transaction
                        .upsert_environmental_observations(register)
                        .map_err(|_| "upsert failed")?;
                    transaction.commit().map_err(|_| "commit failed")
                },
            )
            .unwrap();

        assert_eq!(refreshed.observations().len(), 1);
        assert_eq!(refreshed.observations()[0].value(), 26.0);
        let read = store.begin_local(&scope).unwrap();
        let restored = read.load_environmental_observations(&sites).unwrap();
        assert_eq!(restored, refreshed);

        drop(read);
        drop(store);
        let _ = std::fs::remove_file(path);
    }
}
