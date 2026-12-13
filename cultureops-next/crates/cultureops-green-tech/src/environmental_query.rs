//! Green Tech query contracts for environmental and Earth-observation evidence.

use crate::{EnvironmentalLocationId, ExternalEnvironmentalObservation};

/// A validated, location-scoped time window for external environmental context.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnvironmentalContextQuery {
    location_id: EnvironmentalLocationId,
    observed_from: i64,
    observed_until: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvironmentalQueryError {
    InvalidPeriod,
    EmptyPeriod,
    LocationMismatch,
    ObservationOutsideRequestedPeriod,
}

impl EnvironmentalContextQuery {
    pub fn new(
        location_id: EnvironmentalLocationId,
        observed_from: i64,
        observed_until: i64,
    ) -> Result<Self, EnvironmentalQueryError> {
        if observed_from < 0 || observed_until < 0 || observed_from > observed_until {
            return Err(EnvironmentalQueryError::InvalidPeriod);
        }
        if observed_from == observed_until {
            return Err(EnvironmentalQueryError::EmptyPeriod);
        }
        Ok(Self {
            location_id,
            observed_from,
            observed_until,
        })
    }

    pub fn location_id(&self) -> &EnvironmentalLocationId {
        &self.location_id
    }

    pub fn observed_from(&self) -> i64 {
        self.observed_from
    }

    pub fn observed_until(&self) -> i64 {
        self.observed_until
    }

    /// Validates that every returned record belongs to this location and is
    /// fully contained in the requested half-open interval [from, until).
    pub fn validate_results(
        &self,
        observations: &[ExternalEnvironmentalObservation],
    ) -> Result<(), EnvironmentalQueryError> {
        for observation in observations {
            if observation.location_id() != &self.location_id {
                return Err(EnvironmentalQueryError::LocationMismatch);
            }
            if observation.observed_from() < self.observed_from
                || observation.observed_from() >= self.observed_until
                || observation.observed_until() > self.observed_until
            {
                return Err(EnvironmentalQueryError::ObservationOutsideRequestedPeriod);
            }
        }
        Ok(())
    }
}

/// Fetches fresh observations from an external provider. Implementations are
/// adapters around existing provider integrations; they must not write to the
/// application database as a side effect.
pub trait EnvironmentalContextProviderPort {
    type Error;

    fn fetch_observations(
        &self,
        query: &EnvironmentalContextQuery,
    ) -> Result<Vec<ExternalEnvironmentalObservation>, Self::Error>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        EnvironmentalObservationId, EnvironmentalObservationKind, EnvironmentalProvider,
        EnvironmentalQuality,
    };

    fn query() -> EnvironmentalContextQuery {
        EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-north").unwrap(),
            1_800_000_000,
            1_800_086_400,
        )
        .unwrap()
    }

    fn observation(
        id: &str,
        location: &str,
        observed_from: i64,
        observed_until: i64,
    ) -> ExternalEnvironmentalObservation {
        ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse(id).unwrap(),
            EnvironmentalLocationId::parse(location).unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "uv_index",
            4.0,
            "index",
            observed_from,
            observed_until,
            1_800_100_000,
            None,
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap()
    }

    #[test]
    fn environmental_context_summary_aggregates_accepted_values_without_mixing_quality() {
        let query = query();
        let accepted_one = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-summary-1").unwrap(),
            EnvironmentalLocationId::parse("field-north").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "relative_humidity",
            50.0,
            "%",
            1_800_000_000,
            1_800_010_000,
            1_800_100_000,
            Some(11_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        ).unwrap();
        let accepted_two = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-summary-2").unwrap(),
            EnvironmentalLocationId::parse("field-north").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "relative_humidity",
            70.0,
            "%",
            1_800_010_000,
            1_800_020_000,
            1_800_100_000,
            Some(11_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        ).unwrap();
        let suspect = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-summary-3").unwrap(),
            EnvironmentalLocationId::parse("field-north").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "relative_humidity",
            99.0,
            "%",
            1_800_020_000,
            1_800_030_000,
            1_800_100_000,
            Some(11_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Suspect,
            "https://power.larc.nasa.gov/api/temporal/daily",
        ).unwrap();

        let summary = EnvironmentalContextSummary::build(
            &query,
            &[accepted_one, accepted_two, suspect],
        ).unwrap();

        assert_eq!(summary.location_id(), query.location_id());
        assert_eq!(summary.observation_count(), 3);
        assert_eq!(summary.accepted_count(), 2);
        assert_eq!(summary.suspect_count(), 1);
        assert_eq!(summary.no_data_count(), 0);
        assert_eq!(summary.cloud_contaminated_count(), 0);
        assert_eq!(summary.accepted_mean("relative_humidity", "%", EnvironmentalObservationKind::GriddedEstimate), Some(60.0));
        assert_eq!(summary.accepted_minimum("relative_humidity", "%", EnvironmentalObservationKind::GriddedEstimate), Some(50.0));
        assert_eq!(summary.accepted_maximum("relative_humidity", "%", EnvironmentalObservationKind::GriddedEstimate), Some(70.0));
    }

    #[test]
    fn environmental_context_summary_rejects_observations_outside_query() {
        let query = query();
        let outside = observation(
            "env-summary-outside",
            "field-north",
            1_799_999_999,
            1_800_000_001,
        );

        assert!(matches!(
            EnvironmentalContextSummary::build(&query, &[outside]),
            Err(EnvironmentalQueryError::ObservationOutsideRequestedPeriod)
        ));
    }

    #[test]
    fn environmental_query_keeps_location_and_requested_period() {
        let query = query();

        assert_eq!(query.location_id().as_str(), "field-north");
        assert_eq!(query.observed_from(), 1_800_000_000);
        assert_eq!(query.observed_until(), 1_800_086_400);
    }

    #[test]
    fn environmental_query_rejects_reversed_periods() {
        let result = EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-south").unwrap(),
            1_800_086_400,
            1_800_000_000,
        );

        assert!(matches!(
            result,
            Err(EnvironmentalQueryError::InvalidPeriod)
        ));
    }

    #[test]
    fn environmental_query_rejects_empty_periods() {
        let result = EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-east").unwrap(),
            1_800_000_000,
            1_800_000_000,
        );

        assert!(matches!(result, Err(EnvironmentalQueryError::EmptyPeriod)));
    }

    #[test]
    fn environmental_query_rejects_results_from_another_location() {
        let result = query().validate_results(&[observation(
            "env-other-location",
            "field-south",
            1_800_000_000,
            1_800_086_400,
        )]);

        assert!(matches!(
            result,
            Err(EnvironmentalQueryError::LocationMismatch)
        ));
    }

    #[test]
    fn environmental_query_rejects_observations_at_exclusive_end() {
        let result = query().validate_results(&[observation(
            "env-exclusive-end",
            "field-north",
            1_800_086_400,
            1_800_086_400,
        )]);

        assert!(matches!(
            result,
            Err(EnvironmentalQueryError::ObservationOutsideRequestedPeriod)
        ));
    }

    #[test]
    fn environmental_query_rejects_observations_outside_requested_period() {
        let result = query().validate_results(&[observation(
            "env-outside-period",
            "field-north",
            1_799_999_999,
            1_800_000_001,
        )]);

        assert!(matches!(
            result,
            Err(EnvironmentalQueryError::ObservationOutsideRequestedPeriod)
        ));
    }

    #[test]
    fn environmental_query_accepts_observations_inside_requested_period() {
        let result = query().validate_results(&[observation(
            "env-inside-period",
            "field-north",
            1_800_000_000,
            1_800_086_399,
        )]);

        assert!(result.is_ok());
    }
}
