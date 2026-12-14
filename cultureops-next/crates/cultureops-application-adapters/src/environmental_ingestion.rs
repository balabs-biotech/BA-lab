#[cfg(test)]
mod tests {
    use super::*;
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
            21.5,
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
        assert_eq!(stored.value(), 21.5);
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

        let result = ingest_environmental_context(&provider, &query(), &current, &sites);

        assert!(matches!(
            result,
            Err(EnvironmentalIngestionError::Register(
                cultureops_green_tech::EnvironmentalContextError::SiteNotFound
            ))
        ));
    }
}
