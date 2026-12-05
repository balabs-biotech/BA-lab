//! Application contracts for querying provider-sourced environmental context.

use crate::{
    EnvironmentalContextError, EnvironmentalLocationId, ExternalEnvironmentalObservation,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvironmentalQueryError {
    EmptyPeriod,
    InvalidPeriod,
    LocationMismatch,
    ObservationOutsideRequestedPeriod,
    InvalidObservation(EnvironmentalContextError),
}

/// A provider-neutral request for environmental observations at one registered
/// location and over one half-open UTC timestamp interval [from, until).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnvironmentalContextQuery {
    location_id: EnvironmentalLocationId,
    observed_from: i64,
    observed_until: i64,
}

impl EnvironmentalContextQuery {
    pub fn new(
        location_id: EnvironmentalLocationId,
        observed_from: i64,
        observed_until: i64,
    ) -> Result<Self, EnvironmentalQueryError> {
        if observed_from == observed_until {
            return Err(EnvironmentalQueryError::EmptyPeriod);
        }
        if observed_from > observed_until {
            return Err(EnvironmentalQueryError::InvalidPeriod);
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

    /// Rejects provider results that escape the requested location or period.
    /// Empty results are valid: providers may have no coverage for a period.
    pub fn validate_results(
        &self,
        observations: &[ExternalEnvironmentalObservation],
    ) -> Result<(), EnvironmentalQueryError> {
        for observation in observations {
            if observation.location_id() != &self.location_id {
                return Err(EnvironmentalQueryError::LocationMismatch);
            }
            if observation.observed_from() < self.observed_from
                || observation.observed_until() > self.observed_until
            {
                return Err(EnvironmentalQueryError::ObservationOutsideRequestedPeriod);
            }
        }
        Ok(())
    }
}

/// Provider boundary for the legacy NASA POWER and Sentinel/Copernicus feeds.
///
/// Implementations may call existing Supabase Edge Functions or another
/// approved adapter. They must not persist data as a side effect; callers
/// decide separately whether validated results enter the local cache.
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

    #[test]
    fn environmental_query_keeps_location_and_requested_period() {
        let location = EnvironmentalLocationId::parse("field-north").unwrap();
        let query = EnvironmentalContextQuery::new(
            location,
            1_800_000_000,
            1_800_086_400,
        ).unwrap();

        assert_eq!(query.location_id().as_str(), "field-north");
        assert_eq!(query.observed_from(), 1_800_000_000);
        assert_eq!(query.observed_until(), 1_800_086_400);
    }

    #[test]
    fn environmental_query_rejects_reversed_periods() {
        let location = EnvironmentalLocationId::parse("field-south").unwrap();
        let result = EnvironmentalContextQuery::new(
            location,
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
        let location = EnvironmentalLocationId::parse("field-east").unwrap();
        let result = EnvironmentalContextQuery::new(
            location,
            1_800_000_000,
            1_800_000_000,
        );

        assert!(matches!(result, Err(EnvironmentalQueryError::EmptyPeriod)));
    }
}
