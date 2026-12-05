//! Domain contracts for provider-sourced environmental context.

#[cfg(test)]
mod tests {
    use super::*;

    fn observation() -> ExternalEnvironmentalObservation {
        ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-observation-1").unwrap(),
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "relative_humidity",
            62.5,
            "%",
            1_800_000_000,
            1_800_086_400,
            1_800_100_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap()
    }

    #[test]
    fn external_observation_preserves_provider_time_location_and_quality_provenance() {
        let record = observation();

        assert_eq!(record.provider(), EnvironmentalProvider::NasaPower);
        assert_eq!(record.location_id().as_str(), "location-field-1");
        assert_eq!(record.parameter_code(), "relative_humidity");
        assert_eq!(record.value(), 62.5);
        assert_eq!(record.unit_code(), "%");
        assert_eq!(record.observed_from(), 1_800_000_000);
        assert_eq!(record.observed_until(), 1_800_086_400);
        assert_eq!(record.retrieved_at(), 1_800_100_000);
        assert_eq!(record.spatial_resolution_m(), Some(11_000.0));
        assert_eq!(record.kind(), EnvironmentalObservationKind::GriddedEstimate);
        assert_eq!(record.quality(), EnvironmentalQuality::Accepted);
        assert_eq!(
            record.source_url(),
            "https://power.larc.nasa.gov/api/temporal/daily"
        );
    }

    #[test]
    fn external_observation_rejects_non_finite_values() {
        let result = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-invalid-value").unwrap(),
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "uv_index",
            f64::NAN,
            "index",
            1_800_000_000,
            1_800_000_000,
            1_800_100_000,
            Some(11_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        );

        assert!(matches!(
            result,
            Err(EnvironmentalContextError::InvalidValue)
        ));
    }

    #[test]
    fn external_observation_rejects_reversed_periods_and_retrieval_before_observation() {
        let reversed = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-reversed-period").unwrap(),
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "temperature_2m",
            21.0,
            "celsius",
            1_800_086_400,
            1_800_000_000,
            1_800_100_000,
            Some(11_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        );
        assert!(matches!(
            reversed,
            Err(EnvironmentalContextError::InvalidObservationPeriod)
        ));

        let retrieved_too_early = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-early-retrieval").unwrap(),
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "temperature_2m",
            21.0,
            "celsius",
            1_800_000_000,
            1_800_086_400,
            1_800_000_000,
            Some(11_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        );
        assert!(matches!(
            retrieved_too_early,
            Err(EnvironmentalContextError::RetrievedBeforeObservation)
        ));
    }

    #[test]
    fn satellite_derived_data_keeps_its_own_provider_and_kind() {
        let record = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-ndvi-1").unwrap(),
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            "ndvi_mean",
            0.58,
            "index",
            1_800_000_000,
            1_800_086_400,
            1_800_100_000,
            Some(10.0),
            EnvironmentalObservationKind::SatelliteDerivedAggregate,
            EnvironmentalQuality::Accepted,
            "https://earth-search.aws.element84.com/v1",
        )
        .unwrap();

        assert_eq!(
            record.provider(),
            EnvironmentalProvider::CopernicusSentinel2
        );
        assert_eq!(
            record.kind(),
            EnvironmentalObservationKind::SatelliteDerivedAggregate
        );
        assert_eq!(record.parameter_code(), "ndvi_mean");
        assert_eq!(record.spatial_resolution_m(), Some(10.0));
    }

    #[test]
    fn external_observation_rejects_missing_provenance_and_invalid_resolution() {
        let missing_source = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-no-source").unwrap(),
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "uv_index",
            4.0,
            "index",
            1_800_000_000,
            1_800_000_000,
            1_800_100_000,
            Some(11_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            " ",
        );
        assert!(matches!(
            missing_source,
            Err(EnvironmentalContextError::InvalidProvenance)
        ));

        let invalid_resolution = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-bad-resolution").unwrap(),
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "uv_index",
            4.0,
            "index",
            1_800_000_000,
            1_800_000_000,
            1_800_100_000,
            Some(0.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        );
        assert!(matches!(
            invalid_resolution,
            Err(EnvironmentalContextError::InvalidSpatialResolution)
        ));
    }
}
