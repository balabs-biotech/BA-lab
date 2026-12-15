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

/// Aggregated environmental evidence for one validated location and time window.
#[derive(Clone, Debug, PartialEq)]
pub struct EnvironmentalContextSummary {
    location_id: EnvironmentalLocationId,
    observation_count: usize,
    accepted_count: usize,
    suspect_count: usize,
    no_data_count: usize,
    cloud_contaminated_count: usize,
    metrics: Vec<EnvironmentalMetricSummary>,
}

/// Statistics are isolated by provider, dataset, parameter, unit, and observation kind.
#[derive(Clone, Debug, PartialEq)]
pub struct EnvironmentalMetricSummary {
    provider: crate::EnvironmentalProvider,
    dataset: String,
    parameter_code: String,
    unit_code: String,
    kind: crate::EnvironmentalObservationKind,
    accepted_count: usize,
    accepted_sum: f64,
    accepted_minimum: Option<f64>,
    accepted_maximum: Option<f64>,
    source_observation_ids: Vec<crate::EnvironmentalObservationId>,
}

impl EnvironmentalContextSummary {
    /// Builds a summary without allowing suspect or unusable values into statistics.
    pub fn build(
        query: &EnvironmentalContextQuery,
        observations: &[ExternalEnvironmentalObservation],
    ) -> Result<Self, EnvironmentalQueryError> {
        query.validate_results(observations)?;

        let mut summary = Self {
            location_id: query.location_id().clone(),
            observation_count: observations.len(),
            accepted_count: 0,
            suspect_count: 0,
            no_data_count: 0,
            cloud_contaminated_count: 0,
            metrics: Vec::new(),
        };

        for observation in observations {
            match observation.quality() {
                crate::EnvironmentalQuality::Accepted => summary.accepted_count += 1,
                crate::EnvironmentalQuality::Suspect => summary.suspect_count += 1,
                crate::EnvironmentalQuality::NoData => summary.no_data_count += 1,
                crate::EnvironmentalQuality::CloudContaminated => {
                    summary.cloud_contaminated_count += 1;
                }
            }

            let metric_index = summary.metrics.iter().position(|metric| {
                metric.provider == observation.provider()
                    && metric.dataset == observation.dataset()
                    && metric.parameter_code == observation.parameter_code()
                    && metric.unit_code == observation.unit_code()
                    && metric.kind == observation.kind()
            });
            let index = match metric_index {
                Some(index) => index,
                None => {
                    summary.metrics.push(EnvironmentalMetricSummary {
                        provider: observation.provider(),
                        dataset: observation.dataset().to_owned(),
                        parameter_code: observation.parameter_code().to_owned(),
                        unit_code: observation.unit_code().to_owned(),
                        kind: observation.kind(),
                        accepted_count: 0,
                        accepted_sum: 0.0,
                        accepted_minimum: None,
                        accepted_maximum: None,
                        source_observation_ids: Vec::new(),
                    });
                    summary.metrics.len() - 1
                }
            };
            let metric = &mut summary.metrics[index];
            metric.source_observation_ids.push(observation.id().clone());

            if observation.quality() == crate::EnvironmentalQuality::Accepted {
                let value = observation.value();
                metric.accepted_count += 1;
                metric.accepted_sum += value;
                metric.accepted_minimum = Some(
                    metric
                        .accepted_minimum
                        .map_or(value, |current| current.min(value)),
                );
                metric.accepted_maximum = Some(
                    metric
                        .accepted_maximum
                        .map_or(value, |current| current.max(value)),
                );
            }
        }

        Ok(summary)
    }

    pub fn location_id(&self) -> &EnvironmentalLocationId {
        &self.location_id
    }
    pub fn observation_count(&self) -> usize {
        self.observation_count
    }
    pub fn accepted_count(&self) -> usize {
        self.accepted_count
    }
    pub fn suspect_count(&self) -> usize {
        self.suspect_count
    }
    pub fn no_data_count(&self) -> usize {
        self.no_data_count
    }
    pub fn cloud_contaminated_count(&self) -> usize {
        self.cloud_contaminated_count
    }

    pub fn accepted_mean(
        &self,
        parameter_code: &str,
        unit_code: &str,
        kind: crate::EnvironmentalObservationKind,
    ) -> Option<f64> {
        self.unique_metric(parameter_code, unit_code, kind)
            .filter(|metric| metric.accepted_count > 0)
            .map(|metric| metric.accepted_sum / metric.accepted_count as f64)
    }

    pub fn accepted_minimum(
        &self,
        parameter_code: &str,
        unit_code: &str,
        kind: crate::EnvironmentalObservationKind,
    ) -> Option<f64> {
        self.unique_metric(parameter_code, unit_code, kind)
            .and_then(|metric| metric.accepted_minimum)
    }

    pub fn accepted_maximum(
        &self,
        parameter_code: &str,
        unit_code: &str,
        kind: crate::EnvironmentalObservationKind,
    ) -> Option<f64> {
        self.unique_metric(parameter_code, unit_code, kind)
            .and_then(|metric| metric.accepted_maximum)
    }

    pub fn metrics(&self) -> &[EnvironmentalMetricSummary] {
        &self.metrics
    }

    /// Returns statistics only when the legacy key identifies exactly one source.
    /// Callers with multiple providers or datasets must use `metric_from`.
    fn unique_metric(
        &self,
        parameter_code: &str,
        unit_code: &str,
        kind: crate::EnvironmentalObservationKind,
    ) -> Option<&EnvironmentalMetricSummary> {
        let mut matches = self.metrics.iter().filter(|metric| {
            metric.parameter_code == parameter_code
                && metric.unit_code == unit_code
                && metric.kind == kind
        });
        let metric = matches.next()?;
        matches.next().is_none().then_some(metric)
    }

    pub fn accepted_mean_from(
        &self,
        provider: crate::EnvironmentalProvider,
        dataset: &str,
        parameter_code: &str,
        unit_code: &str,
        kind: crate::EnvironmentalObservationKind,
    ) -> Option<f64> {
        self.metric_from(provider, dataset, parameter_code, unit_code, kind)
            .filter(|metric| metric.accepted_count > 0)
            .map(|metric| metric.accepted_sum / metric.accepted_count as f64)
    }

    pub fn accepted_minimum_from(
        &self,
        provider: crate::EnvironmentalProvider,
        dataset: &str,
        parameter_code: &str,
        unit_code: &str,
        kind: crate::EnvironmentalObservationKind,
    ) -> Option<f64> {
        self.metric_from(provider, dataset, parameter_code, unit_code, kind)
            .and_then(|metric| metric.accepted_minimum)
    }

    pub fn accepted_maximum_from(
        &self,
        provider: crate::EnvironmentalProvider,
        dataset: &str,
        parameter_code: &str,
        unit_code: &str,
        kind: crate::EnvironmentalObservationKind,
    ) -> Option<f64> {
        self.metric_from(provider, dataset, parameter_code, unit_code, kind)
            .and_then(|metric| metric.accepted_maximum)
    }

    fn metric_from(
        &self,
        provider: crate::EnvironmentalProvider,
        dataset: &str,
        parameter_code: &str,
        unit_code: &str,
        kind: crate::EnvironmentalObservationKind,
    ) -> Option<&EnvironmentalMetricSummary> {
        self.metrics.iter().find(|metric| {
            metric.provider == provider
                && metric.dataset == dataset
                && metric.parameter_code == parameter_code
                && metric.unit_code == unit_code
                && metric.kind == kind
        })
    }
}

impl EnvironmentalMetricSummary {
    pub fn provider(&self) -> crate::EnvironmentalProvider {
        self.provider
    }
    pub fn dataset(&self) -> &str {
        &self.dataset
    }
    pub fn parameter_code(&self) -> &str {
        &self.parameter_code
    }
    pub fn unit_code(&self) -> &str {
        &self.unit_code
    }
    pub fn kind(&self) -> crate::EnvironmentalObservationKind {
        self.kind
    }
    pub fn accepted_count(&self) -> usize {
        self.accepted_count
    }
    pub fn accepted_mean(&self) -> Option<f64> {
        (self.accepted_count > 0).then(|| self.accepted_sum / self.accepted_count as f64)
    }
    pub fn accepted_minimum(&self) -> Option<f64> {
        self.accepted_minimum
    }
    pub fn accepted_maximum(&self) -> Option<f64> {
        self.accepted_maximum
    }
    pub fn source_observation_ids(&self) -> &[crate::EnvironmentalObservationId] {
        &self.source_observation_ids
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
        )
        .unwrap();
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
        )
        .unwrap();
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
        )
        .unwrap();

        let summary =
            EnvironmentalContextSummary::build(&query, &[accepted_one, accepted_two, suspect])
                .unwrap();

        assert_eq!(summary.location_id(), query.location_id());
        assert_eq!(summary.observation_count(), 3);
        assert_eq!(summary.accepted_count(), 2);
        assert_eq!(summary.suspect_count(), 1);
        assert_eq!(summary.no_data_count(), 0);
        assert_eq!(summary.cloud_contaminated_count(), 0);
        assert_eq!(
            summary.accepted_mean(
                "relative_humidity",
                "%",
                EnvironmentalObservationKind::GriddedEstimate
            ),
            Some(60.0)
        );
        assert_eq!(
            summary.accepted_minimum(
                "relative_humidity",
                "%",
                EnvironmentalObservationKind::GriddedEstimate
            ),
            Some(50.0)
        );
        assert_eq!(
            summary.accepted_maximum(
                "relative_humidity",
                "%",
                EnvironmentalObservationKind::GriddedEstimate
            ),
            Some(70.0)
        );
    }

    #[test]
    fn environmental_context_summary_keeps_provider_datasets_separate() {
        let query = query();
        let nasa = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-provider-nasa").unwrap(),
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
        )
        .unwrap();
        let satellite = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-provider-satellite").unwrap(),
            EnvironmentalLocationId::parse("field-north").unwrap(),
            EnvironmentalProvider::EarthSearchAws,
            "sentinel-derived-humidity",
            "relative_humidity",
            70.0,
            "%",
            1_800_010_000,
            1_800_020_000,
            1_800_100_000,
            Some(10.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://earth-search.aws.element84.com/v1",
        )
        .unwrap();

        let summary = EnvironmentalContextSummary::build(&query, &[nasa, satellite]).unwrap();

        assert_eq!(summary.metrics().len(), 2);
        assert_eq!(summary.metrics()[0].accepted_mean(), Some(50.0));
        assert_eq!(summary.metrics()[1].accepted_mean(), Some(70.0));
        assert_eq!(summary.metrics()[0].source_observation_ids().len(), 1);
        assert_eq!(summary.metrics()[1].source_observation_ids().len(), 1);
        assert_eq!(
            summary.accepted_minimum_from(
                EnvironmentalProvider::NasaPower,
                "POWER",
                "relative_humidity",
                "%",
                EnvironmentalObservationKind::GriddedEstimate,
            ),
            Some(50.0)
        );
        assert_eq!(
            summary.accepted_maximum_from(
                EnvironmentalProvider::EarthSearchAws,
                "sentinel-derived-humidity",
                "relative_humidity",
                "%",
                EnvironmentalObservationKind::GriddedEstimate,
            ),
            Some(70.0)
        );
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

    #[test]
    fn nasa_power_daily_request_builds_canonical_point_endpoint() {
        let request = NasaPowerDailyPointRequest::new(
            36.75,
            3.05,
            "20260101",
            "20260131",
            NasaPowerCommunity::Ag,
            vec![NasaPowerParameter::TemperatureAt2M, NasaPowerParameter::PrecipitationCorrected],
        )
        .unwrap();

        assert_eq!(
            request.url(),
            "https://power.larc.nasa.gov/api/temporal/daily/point?parameters=T2M,PRECTOTCORR&community=AG&longitude=3.05&latitude=36.75&start=20260101&end=20260131&format=JSON"
        );
    }

    #[test]
    fn nasa_power_daily_request_rejects_invalid_coordinates_and_calendar_dates() {
        assert!(matches!(
            NasaPowerDailyPointRequest::new(
                91.0, 3.0, "20260201", "20260228", NasaPowerCommunity::Ag,
                vec![NasaPowerParameter::TemperatureAt2M]
            ),
            Err(NasaPowerRequestError::InvalidCoordinates)
        ));
        assert!(matches!(
            NasaPowerDailyPointRequest::new(
                36.0, 3.0, "20260230", "20260301", NasaPowerCommunity::Ag,
                vec![NasaPowerParameter::TemperatureAt2M]
            ),
            Err(NasaPowerRequestError::InvalidDate)
        ));
    }

    #[test]
    fn nasa_power_daily_request_rejects_reversed_ranges_empty_parameters_and_duplicate_parameters() {
        assert!(matches!(
            NasaPowerDailyPointRequest::new(
                36.0, 3.0, "20260202", "20260201", NasaPowerCommunity::Ag,
                vec![NasaPowerParameter::TemperatureAt2M]
            ),
            Err(NasaPowerRequestError::InvalidDateRange)
        ));
        assert!(matches!(
            NasaPowerDailyPointRequest::new(
                36.0, 3.0, "20260201", "20260202", NasaPowerCommunity::Ag, vec![]
            ),
            Err(NasaPowerRequestError::EmptyParameters)
        ));
        assert!(matches!(
            NasaPowerDailyPointRequest::new(
                36.0, 3.0, "20260201", "20260202", NasaPowerCommunity::Ag,
                vec![NasaPowerParameter::TemperatureAt2M, NasaPowerParameter::TemperatureAt2M]
            ),
            Err(NasaPowerRequestError::DuplicateParameter)
        ));
    }

}
