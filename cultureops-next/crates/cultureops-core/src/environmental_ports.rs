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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environmental_query_keeps_location_and_requested_period() {
        let location = EnvironmentalLocationId::parse("field-north").unwrap();
        let query = EnvironmentalContextQuery::new(location, 1_800_000_000, 1_800_086_400).unwrap();

        assert_eq!(query.location_id().as_str(), "field-north");
        assert_eq!(query.observed_from(), 1_800_000_000);
        assert_eq!(query.observed_until(), 1_800_086_400);
    }

    #[test]
    fn environmental_query_rejects_reversed_periods() {
        let location = EnvironmentalLocationId::parse("field-south").unwrap();
        let result = EnvironmentalContextQuery::new(location, 1_800_086_400, 1_800_000_000);

        assert!(matches!(
            result,
            Err(EnvironmentalQueryError::InvalidPeriod)
        ));
    }

    #[test]
    fn environmental_query_rejects_empty_periods() {
        let location = EnvironmentalLocationId::parse("field-east").unwrap();
        let result = EnvironmentalContextQuery::new(location, 1_800_000_000, 1_800_000_000);

        assert!(matches!(result, Err(EnvironmentalQueryError::EmptyPeriod)));
    }
    #[test]
    fn environmental_query_rejects_observations_at_exclusive_end() {
        let query = EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-north").unwrap(),
            1_800_000_000,
            1_800_086_400,
        )
        .unwrap();
        let observation = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-exclusive-end").unwrap(),
            EnvironmentalLocationId::parse("field-north").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "uv_index",
            4.0,
            "index",
            1_800_086_400,
            1_800_086_400,
            1_800_100_000,
            None,
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap();

        assert!(matches!(
            query.validate_results(&[observation]),
            Err(EnvironmentalQueryError::ObservationOutsideRequestedPeriod)
        ));
    }

}
