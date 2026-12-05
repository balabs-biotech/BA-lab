//! Application contracts for reading and refreshing provider-sourced context.

use crate::{
    ApplicationContext, ApplicationTransaction, EnvironmentalLocationId,
    ExternalEnvironmentalObservation,
};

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

/// Reads cached provider observations for one authorized location and period.
///
/// Implementations must scope access to the supplied verified context and
/// organization. Returned records retain provider provenance and quality;
/// callers must not reinterpret them as manual measurements or IoT readings.
pub trait EnvironmentalContextReadPort<T: ApplicationTransaction> {
    type Error;

    fn list_observations(
        &self,
        transaction: &mut T,
        context: &ApplicationContext,
        query: &EnvironmentalContextQuery,
    ) -> Result<Vec<ExternalEnvironmentalObservation>, Self::Error>;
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
