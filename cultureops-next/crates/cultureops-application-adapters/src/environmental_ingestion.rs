use cultureops_green_tech::{
    EnvironmentalContextError, EnvironmentalContextProviderPort, EnvironmentalContextQuery,
    EnvironmentalObservationRegister, EnvironmentalQueryError, EnvironmentalSiteRegister,
};

/// Failure stages for fetching, validating and adding external environmental evidence.
#[derive(Clone, Debug, PartialEq)]
pub enum EnvironmentalIngestionError<E> {
    Provider(E),
    Query(EnvironmentalQueryError),
    Register(EnvironmentalContextError),
}

/// Failure stages for ingestion followed by an injected durable write.
#[derive(Clone, Debug, PartialEq)]
pub enum EnvironmentalIngestionPersistenceError<ProviderError, PersistenceError> {
    Provider(ProviderError),
    Query(EnvironmentalQueryError),
    Register(EnvironmentalContextError),
    Persistence(PersistenceError),
}

/// Fetches and validates a complete batch, then hands the resulting register
/// to the caller's persistence boundary. The callback owns its transaction
/// policy; callers should commit only after the complete batch is saved.
pub fn ingest_and_persist_environmental_context<P, Persist, PersistenceError>(
    provider: &P,
    query: &EnvironmentalContextQuery,
    current: &EnvironmentalObservationRegister,
    sites: &EnvironmentalSiteRegister,
    persist: Persist,
) -> Result<
    EnvironmentalObservationRegister,
    EnvironmentalIngestionPersistenceError<P::Error, PersistenceError>,
>
where
    P: EnvironmentalContextProviderPort,
    Persist: FnOnce(&EnvironmentalObservationRegister) -> Result<(), PersistenceError>,
{
    let register =
        fetch_validated_register(provider, query, current, sites).map_err(|error| match error {
            EnvironmentalIngestionError::Provider(error) => {
                EnvironmentalIngestionPersistenceError::Provider(error)
            }
            EnvironmentalIngestionError::Query(error) => {
                EnvironmentalIngestionPersistenceError::Query(error)
            }
            EnvironmentalIngestionError::Register(error) => {
                EnvironmentalIngestionPersistenceError::Register(error)
            }
        })?;
    persist(&register).map_err(EnvironmentalIngestionPersistenceError::Persistence)?;
    Ok(register)
}

/// Fetches, validates and revision-aware upserts provider evidence before
/// handing the complete register to the caller's durable persistence boundary.
/// Existing IDs are replaced only within this provider-observation register.
pub fn ingest_and_upsert_persist_environmental_context<P, Persist, PersistenceError>(
    provider: &P,
    query: &EnvironmentalContextQuery,
    current: &EnvironmentalObservationRegister,
    sites: &EnvironmentalSiteRegister,
    persist: Persist,
) -> Result<
    EnvironmentalObservationRegister,
    EnvironmentalIngestionPersistenceError<P::Error, PersistenceError>,
>
where
    P: EnvironmentalContextProviderPort,
    Persist: FnOnce(&EnvironmentalObservationRegister) -> Result<(), PersistenceError>,
{
    let incoming = provider
        .fetch_observations(query)
        .map_err(EnvironmentalIngestionPersistenceError::Provider)?;
    query
        .validate_results(&incoming)
        .map_err(EnvironmentalIngestionPersistenceError::Query)?;
    let register = current
        .upsert_batch(incoming, sites)
        .map_err(EnvironmentalIngestionPersistenceError::Register)?;
    persist(&register).map_err(EnvironmentalIngestionPersistenceError::Persistence)?;
    Ok(register)
}

/// Fetches provider evidence and returns a new validated register without
/// performing any persistence side effect.
pub fn ingest_environmental_context<P>(
    provider: &P,
    query: &EnvironmentalContextQuery,
    current: &EnvironmentalObservationRegister,
    sites: &EnvironmentalSiteRegister,
) -> Result<EnvironmentalObservationRegister, EnvironmentalIngestionError<P::Error>>
where
    P: EnvironmentalContextProviderPort,
{
    match ingest_and_persist_environmental_context(provider, query, current, sites, |_| {
        Ok::<(), std::convert::Infallible>(())
    }) {
        Ok(register) => Ok(register),
        Err(EnvironmentalIngestionPersistenceError::Provider(error)) => {
            Err(EnvironmentalIngestionError::Provider(error))
        }
        Err(EnvironmentalIngestionPersistenceError::Query(error)) => {
            Err(EnvironmentalIngestionError::Query(error))
        }
        Err(EnvironmentalIngestionPersistenceError::Register(error)) => {
            Err(EnvironmentalIngestionError::Register(error))
        }
        Err(EnvironmentalIngestionPersistenceError::Persistence(never)) => match never {},
    }
}

fn fetch_validated_register<P>(
    provider: &P,
    query: &EnvironmentalContextQuery,
    current: &EnvironmentalObservationRegister,
    sites: &EnvironmentalSiteRegister,
) -> Result<EnvironmentalObservationRegister, EnvironmentalIngestionError<P::Error>>
where
    P: EnvironmentalContextProviderPort,
{
    let incoming = provider
        .fetch_observations(query)
        .map_err(EnvironmentalIngestionError::Provider)?;
    query
        .validate_results(&incoming)
        .map_err(EnvironmentalIngestionError::Query)?;
    current
        .append_batch(incoming, sites)
        .map_err(EnvironmentalIngestionError::Register)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        NasaPowerClock, NasaPowerDailyClient, NasaPowerEnvironmentalContextProvider,
        NasaPowerHttpTransport,
    };
    use cultureops_green_tech::{
        EnvironmentalContextProviderPort, EnvironmentalContextQuery, EnvironmentalLocationId,
        EnvironmentalObservationId, EnvironmentalObservationKind, EnvironmentalObservationRegister,
        EnvironmentalProvider, EnvironmentalQuality, EnvironmentalSite, EnvironmentalSiteRegister,
        ExternalEnvironmentalObservation,
    };

    struct FakeProvider {
        observations: Result<Vec<ExternalEnvironmentalObservation>, &'static str>,
    }

    impl EnvironmentalContextProviderPort for FakeProvider {
        type Error = &'static str;

        fn fetch_observations(
            &self,
            _query: &EnvironmentalContextQuery,
        ) -> Result<Vec<ExternalEnvironmentalObservation>, Self::Error> {
            self.observations.clone()
        }
    }

    fn site_register() -> EnvironmentalSiteRegister {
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

    fn observation(
        id: &str,
        location: &str,
        from: i64,
        until: i64,
        quality: EnvironmentalQuality,
    ) -> ExternalEnvironmentalObservation {
        ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse(id).unwrap(),
            EnvironmentalLocationId::parse(location).unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "T2M",
            if quality == EnvironmentalQuality::NoData {
                -999.0
            } else {
                21.5
            },
            "C",
            from,
            until,
            1_700,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            quality,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap()
    }

    fn query() -> EnvironmentalContextQuery {
        EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            1_000,
            2_000,
        )
        .unwrap()
    }

    #[test]
    fn ingestion_appends_provider_observations_without_losing_quality_or_provenance() {
        let sites = site_register();
        let current = EnvironmentalObservationRegister::default();
        let provider = FakeProvider {
            observations: Ok(vec![observation(
                "power-1",
                "field-a",
                1_000,
                1_500,
                EnvironmentalQuality::NoData,
            )]),
        };

        let result = ingest_environmental_context(&provider, &query(), &current, &sites).unwrap();

        assert_eq!(result.observations().len(), 1);
        let stored = &result.observations()[0];
        assert_eq!(stored.id().as_str(), "power-1");
        assert_eq!(stored.provider(), EnvironmentalProvider::NasaPower);
        assert_eq!(stored.dataset(), "POWER");
        assert_eq!(stored.parameter_code(), "T2M");
        assert_eq!(stored.value(), -999.0);
        assert_eq!(stored.unit_code(), "C");
        assert_eq!(stored.quality(), EnvironmentalQuality::NoData);
        assert_eq!(
            stored.source_url(),
            "https://power.larc.nasa.gov/api/temporal/daily"
        );
        assert_eq!(current.observations().len(), 0);
    }

    #[test]
    fn ingestion_rejects_provider_results_outside_the_requested_location_or_window() {
        let sites = site_register();
        let current = EnvironmentalObservationRegister::default();
        let provider = FakeProvider {
            observations: Ok(vec![observation(
                "power-outside",
                "field-other",
                1_000,
                1_500,
                EnvironmentalQuality::Accepted,
            )]),
        };

        let result = ingest_environmental_context(&provider, &query(), &current, &sites);

        assert!(matches!(
            result,
            Err(EnvironmentalIngestionError::Query(
                cultureops_green_tech::EnvironmentalQueryError::LocationMismatch
            ))
        ));
        assert!(current.observations().is_empty());
    }

    #[test]
    fn ingestion_propagates_provider_failures_without_changing_the_current_register() {
        let sites = site_register();
        let current = EnvironmentalObservationRegister::default();
        let provider = FakeProvider {
            observations: Err("NASA POWER unavailable"),
        };

        let result = ingest_environmental_context(&provider, &query(), &current, &sites);

        assert!(matches!(
            result,
            Err(EnvironmentalIngestionError::Provider(
                "NASA POWER unavailable"
            ))
        ));
        assert!(current.observations().is_empty());
    }

    #[test]
    fn ingestion_rejects_observations_for_sites_missing_from_the_canonical_register() {
        let sites = site_register();
        let current = EnvironmentalObservationRegister::default();
        let provider = FakeProvider {
            observations: Ok(vec![observation(
                "power-missing-site",
                "field-missing",
                1_000,
                1_500,
                EnvironmentalQuality::Accepted,
            )]),
        };

        let missing_site_query = EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-missing").unwrap(),
            1_000,
            2_000,
        )
        .unwrap();
        let result = ingest_environmental_context(&provider, &missing_site_query, &current, &sites);

        assert!(matches!(
            result,
            Err(EnvironmentalIngestionError::Register(
                cultureops_green_tech::EnvironmentalContextError::SiteNotFound
            ))
        ));
    }

    #[test]
    fn persistence_failure_is_returned_after_a_validated_batch_without_mutating_current_state() {
        let sites = site_register();
        let current = EnvironmentalObservationRegister::default();
        let provider = FakeProvider {
            observations: Ok(vec![observation(
                "power-persist-failure",
                "field-a",
                1_000,
                1_500,
                EnvironmentalQuality::Accepted,
            )]),
        };

        let result = ingest_and_persist_environmental_context(
            &provider,
            &query(),
            &current,
            &sites,
            |register| {
                assert_eq!(register.observations().len(), 1);
                Err("disk unavailable")
            },
        );

        assert!(matches!(
            result,
            Err(EnvironmentalIngestionPersistenceError::Persistence(
                "disk unavailable"
            ))
        ));
        assert!(current.observations().is_empty());
    }

    #[test]
    fn nasa_power_provider_observations_flow_into_the_validated_environmental_register() {
        struct JsonTransport;

        impl NasaPowerHttpTransport for JsonTransport {
            fn get(&self, _url: &str) -> Result<String, String> {
                Ok(r#"{
                    "properties": {
                        "parameter": {
                            "T2M": {
                                "20200101": -999.0,
                                "20200102": 1.36
                            }
                        }
                    },
                    "parameters": {
                        "T2M": { "units": "C" }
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

        let sites = site_register();
        let current = EnvironmentalObservationRegister::default();
        let provider = NasaPowerEnvironmentalContextProvider::new(
            NasaPowerDailyClient::new(JsonTransport),
            sites.clone(),
            FixedClock,
            vec!["T2M".to_owned()],
        );
        let query = EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            1_577_836_800,
            1_578_009_600,
        )
        .unwrap();

        let result = ingest_environmental_context(&provider, &query, &current, &sites).unwrap();

        assert_eq!(result.observations().len(), 2);
        let no_data = result
            .observations()
            .iter()
            .find(|record| record.observed_from() == 1_577_836_800)
            .unwrap();
        assert_eq!(no_data.value(), -999.0);
        assert_eq!(no_data.quality(), EnvironmentalQuality::NoData);
        let measured = result
            .observations()
            .iter()
            .find(|record| record.observed_from() == 1_577_923_200)
            .unwrap();
        assert_eq!(measured.value(), 1.36);
        assert_eq!(measured.unit_code(), "C");
        assert_eq!(measured.quality(), EnvironmentalQuality::Accepted);
        assert_eq!(measured.provider(), EnvironmentalProvider::NasaPower);
        assert_eq!(measured.dataset(), "POWER");
        assert_eq!(
            measured.source_url(),
            "https://power.larc.nasa.gov/api/temporal/daily/point"
        );
    }
    #[test]
    fn upsert_ingestion_replaces_provider_revisions_and_persists_the_full_register() {
        let sites = site_register();
        let current = EnvironmentalObservationRegister::new(
            vec![observation(
                "power-revised",
                "field-a",
                1_000,
                1_500,
                EnvironmentalQuality::Accepted,
            )],
            &sites,
        )
        .unwrap();
        let provider = FakeProvider {
            observations: Ok(vec![
                observation(
                    "power-revised",
                    "field-a",
                    1_000,
                    1_500,
                    EnvironmentalQuality::Suspect,
                ),
                observation(
                    "power-new",
                    "field-a",
                    1_500,
                    1_600,
                    EnvironmentalQuality::Accepted,
                ),
            ]),
        };

        let result = ingest_and_upsert_persist_environmental_context(
            &provider,
            &query(),
            &current,
            &sites,
            |register| {
                assert_eq!(register.observations().len(), 2);
                assert_eq!(
                    register
                        .observation(&EnvironmentalObservationId::parse("power-revised").unwrap())
                        .unwrap()
                        .quality(),
                    EnvironmentalQuality::Suspect
                );
                Ok::<(), &'static str>(())
            },
        )
        .unwrap();

        assert_eq!(result.observations().len(), 2);
        assert_eq!(current.observations().len(), 1);
        assert_eq!(
            current.observations()[0].quality(),
            EnvironmentalQuality::Accepted
        );
    }
}
