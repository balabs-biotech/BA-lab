//! Green Tech query contracts for environmental and Earth-observation evidence.

use std::collections::HashSet;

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
    DuplicateObservation,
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
        let mut observation_ids = HashSet::with_capacity(observations.len());
        for observation in observations {
            if !observation_ids.insert(observation.id()) {
                return Err(EnvironmentalQueryError::DuplicateObservation);
            }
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
    accepted_mean: Option<f64>,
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
                        accepted_mean: None,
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
                let previous_count = metric.accepted_count;
                let next_count = previous_count + 1;
                let divisor = next_count as f64;
                metric.accepted_mean = Some(match metric.accepted_mean {
                    None => value,
                    Some(mean)
                        if (mean >= 0.0 && value >= 0.0) || (mean <= 0.0 && value <= 0.0) =>
                    {
                        mean + (value - mean) / divisor
                    }
                    Some(mean) => mean * (previous_count as f64 / divisor) + value / divisor,
                });
                metric.accepted_count = next_count;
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
            .and_then(|metric| metric.accepted_mean)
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
            .and_then(|metric| metric.accepted_mean)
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
        self.accepted_mean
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

/// NASA POWER daily point-query community, kept explicit in source provenance.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NasaPowerCommunity {
    Ag,
    Re,
}

impl NasaPowerCommunity {
    fn code(self) -> &'static str {
        match self {
            Self::Ag => "AG",
            Self::Re => "RE",
        }
    }
}

/// Allow-listed NASA POWER daily parameters. Codes are the provider's API identifiers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NasaPowerParameter {
    TemperatureAt2M,
    TemperatureMinimumAt2M,
    TemperatureMaximumAt2M,
    PrecipitationCorrected,
    RelativeHumidityAt2M,
    WindSpeedAt10M,
    TopLayerSoilWetness,
    RootZoneSoilWetness,
    ProfileSoilWetness,
    SurfaceSoilMoistureContent,
    RootZoneSoilMoistureContent,
    ProfileSoilMoistureContent,
    Transpiration,
    LandEvaporation,
    AllSkySurfaceShortwaveRadiation,
}

impl NasaPowerParameter {
    fn code(self) -> &'static str {
        match self {
            Self::TemperatureAt2M => "T2M",
            Self::TemperatureMinimumAt2M => "T2M_MIN",
            Self::TemperatureMaximumAt2M => "T2M_MAX",
            Self::PrecipitationCorrected => "PRECTOTCORR",
            Self::RelativeHumidityAt2M => "RH2M",
            Self::WindSpeedAt10M => "WS10M",
            Self::TopLayerSoilWetness => "GWETTOP",
            Self::RootZoneSoilWetness => "GWETROOT",
            Self::ProfileSoilWetness => "GWETPROF",
            Self::SurfaceSoilMoistureContent => "SFMC",
            Self::RootZoneSoilMoistureContent => "RZMC",
            Self::ProfileSoilMoistureContent => "PRMC",
            Self::Transpiration => "EVPTRNS",
            Self::LandEvaporation => "EVLAND",
            Self::AllSkySurfaceShortwaveRadiation => "ALLSKY_SFC_SW_DWN",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NasaPowerRequestError {
    InvalidCoordinates,
    InvalidDate,
    InvalidDateRange,
    EmptyParameters,
    DuplicateParameter,
}

/// Deterministic, validated request for NASA POWER's daily point endpoint.
///
/// This is a transport-neutral request contract; executing HTTP and normalizing
/// the provider response belong to an infrastructure adapter.
#[derive(Clone, Debug, PartialEq)]
pub struct NasaPowerDailyPointRequest {
    latitude: f64,
    longitude: f64,
    start_date: String,
    end_date: String,
    community: NasaPowerCommunity,
    parameters: Vec<NasaPowerParameter>,
}

impl NasaPowerDailyPointRequest {
    pub fn new(
        latitude: f64,
        longitude: f64,
        start_date: impl Into<String>,
        end_date: impl Into<String>,
        community: NasaPowerCommunity,
        parameters: Vec<NasaPowerParameter>,
    ) -> Result<Self, NasaPowerRequestError> {
        if !latitude.is_finite()
            || !longitude.is_finite()
            || !(-90.0..=90.0).contains(&latitude)
            || !(-180.0..=180.0).contains(&longitude)
        {
            return Err(NasaPowerRequestError::InvalidCoordinates);
        }
        let start_date = start_date.into();
        let end_date = end_date.into();
        if !valid_power_date(&start_date) || !valid_power_date(&end_date) {
            return Err(NasaPowerRequestError::InvalidDate);
        }
        if start_date > end_date {
            return Err(NasaPowerRequestError::InvalidDateRange);
        }
        if parameters.is_empty() {
            return Err(NasaPowerRequestError::EmptyParameters);
        }
        for (index, parameter) in parameters.iter().enumerate() {
            if parameters[..index].contains(parameter) {
                return Err(NasaPowerRequestError::DuplicateParameter);
            }
        }

        Ok(Self {
            latitude,
            longitude,
            start_date,
            end_date,
            community,
            parameters,
        })
    }

    pub fn latitude(&self) -> f64 {
        self.latitude
    }
    pub fn longitude(&self) -> f64 {
        self.longitude
    }
    pub fn start_date(&self) -> &str {
        &self.start_date
    }
    pub fn end_date(&self) -> &str {
        &self.end_date
    }
    pub fn community(&self) -> NasaPowerCommunity {
        self.community
    }
    pub fn parameters(&self) -> &[NasaPowerParameter] {
        &self.parameters
    }

    /// Produces the canonical HTTPS URL using only validated, allow-listed values.
    pub fn url(&self) -> String {
        let parameters = self
            .parameters
            .iter()
            .map(|parameter| parameter.code())
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "https://power.larc.nasa.gov/api/temporal/daily/point?parameters={parameters}&community={}&longitude={}&latitude={}&start={}&end={}&format=JSON",
            self.community.code(),
            self.longitude,
            self.latitude,
            self.start_date,
            self.end_date,
        )
    }
}

fn valid_power_date(value: &str) -> bool {
    if value.len() != 8 || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let year = value[0..4].parse::<u32>().ok();
    let month = value[4..6].parse::<u32>().ok();
    let day = value[6..8].parse::<u32>().ok();
    let (Some(year), Some(month), Some(day)) = (year, month, day) else {
        return false;
    };
    if year == 0 || !(1..=12).contains(&month) {
        return false;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&day)
}

/// Error returned while validating and normalizing a NASA POWER daily response.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NasaPowerResponseError {
    MissingParameterSeries,
    DuplicateParameterSeries,
    DuplicateDate,
    UnexpectedParameterSeries,
    InvalidUnit,
    InvalidDate,
    DateOutsideRequestedRange,
    InvalidValue,
}

/// One provider parameter and its date-indexed daily values, after JSON decoding.
#[derive(Clone, Debug, PartialEq)]
pub struct NasaPowerDailyParameterSeries {
    parameter_code: String,
    unit_code: String,
    values: Vec<(String, f64)>,
}

impl NasaPowerDailyParameterSeries {
    pub fn new<I, K>(
        parameter_code: impl Into<String>,
        unit_code: impl Into<String>,
        values: I,
    ) -> Self
    where
        I: IntoIterator<Item = (K, f64)>,
        K: Into<String>,
    {
        Self {
            parameter_code: parameter_code.into(),
            unit_code: unit_code.into(),
            values: {
                let mut values = values
                    .into_iter()
                    .map(|(date, value)| (date.into(), value))
                    .collect::<Vec<(String, f64)>>();
                values.sort_by(|left, right| left.0.cmp(&right.0));
                values
            },
        }
    }
}

/// Decoded subset of the NASA POWER daily response parameter maps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NasaPowerDailyResponse {
    series: Vec<NasaPowerDailyParameterSeries>,
}

impl NasaPowerDailyResponse {
    pub fn new(series: Vec<NasaPowerDailyParameterSeries>) -> Self {
        Self { series }
    }

    /// Validates provider metadata and flattens series in request-parameter/date order.
    /// NASA POWER's documented -999 fill value is represented as None, never zero.
    pub fn normalize(
        &self,
        request: &NasaPowerDailyPointRequest,
    ) -> Result<Vec<NasaPowerDailyValue>, NasaPowerResponseError> {
        for (index, series) in self.series.iter().enumerate() {
            if self.series[..index]
                .iter()
                .any(|previous| previous.parameter_code == series.parameter_code)
            {
                return Err(NasaPowerResponseError::DuplicateParameterSeries);
            }
            if !request
                .parameters
                .iter()
                .any(|parameter| parameter.code() == series.parameter_code)
            {
                return Err(NasaPowerResponseError::UnexpectedParameterSeries);
            }
            if series.unit_code.trim().is_empty() || series.unit_code.chars().any(char::is_control)
            {
                return Err(NasaPowerResponseError::InvalidUnit);
            }
            for (index, (date, value)) in series.values.iter().enumerate() {
                if series.values[..index]
                    .iter()
                    .any(|(previous_date, _)| previous_date == date)
                {
                    return Err(NasaPowerResponseError::DuplicateDate);
                }
                if !valid_power_date(date) {
                    return Err(NasaPowerResponseError::InvalidDate);
                }
                if date < &request.start_date || date > &request.end_date {
                    return Err(NasaPowerResponseError::DateOutsideRequestedRange);
                }
                if !value.is_finite() && *value != -999.0 {
                    return Err(NasaPowerResponseError::InvalidValue);
                }
            }
        }

        let mut normalized = Vec::new();
        for parameter in &request.parameters {
            let series = self
                .series
                .iter()
                .find(|series| series.parameter_code == parameter.code())
                .ok_or(NasaPowerResponseError::MissingParameterSeries)?;
            for (date, value) in &series.values {
                normalized.push(NasaPowerDailyValue {
                    date: date.clone(),
                    parameter_code: series.parameter_code.clone(),
                    unit_code: series.unit_code.clone(),
                    value: (*value != -999.0).then_some(*value),
                });
            }
        }
        Ok(normalized)
    }
}

/// One normalized daily measurement; None means the provider's fill value was returned.
#[derive(Clone, Debug, PartialEq)]
pub struct NasaPowerDailyValue {
    date: String,
    parameter_code: String,
    unit_code: String,
    value: Option<f64>,
}

impl NasaPowerDailyValue {
    /// Builds one validated daily value from persisted provider evidence.
    /// Date and unit validation remain enforced by the FAO-56 consumer.
    pub fn from_observation(
        date: impl Into<String>,
        parameter_code: impl Into<String>,
        unit_code: impl Into<String>,
        value: Option<f64>,
    ) -> Self {
        Self {
            date: date.into(),
            parameter_code: parameter_code.into(),
            unit_code: unit_code.into(),
            value,
        }
    }

    pub fn date(&self) -> &str {
        &self.date
    }
    pub fn parameter_code(&self) -> &str {
        &self.parameter_code
    }
    pub fn unit_code(&self) -> &str {
        &self.unit_code
    }
    pub fn value(&self) -> Option<f64> {
        self.value
    }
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
            vec![
                NasaPowerParameter::TemperatureAt2M,
                NasaPowerParameter::PrecipitationCorrected,
            ],
        )
        .unwrap();

        assert_eq!(
            request.url(),
            "https://power.larc.nasa.gov/api/temporal/daily/point?parameters=T2M,PRECTOTCORR&community=AG&longitude=3.05&latitude=36.75&start=20260101&end=20260131&format=JSON"
        );
    }

    #[test]
    fn nasa_power_daily_request_exposes_agricultural_soil_moisture_and_solar_parameters() {
        let request = NasaPowerDailyPointRequest::new(
            36.75,
            3.05,
            "20260101",
            "20260131",
            NasaPowerCommunity::Ag,
            vec![
                NasaPowerParameter::TopLayerSoilWetness,
                NasaPowerParameter::RootZoneSoilWetness,
                NasaPowerParameter::ProfileSoilWetness,
                NasaPowerParameter::SurfaceSoilMoistureContent,
                NasaPowerParameter::RootZoneSoilMoistureContent,
                NasaPowerParameter::ProfileSoilMoistureContent,
                NasaPowerParameter::Transpiration,
                NasaPowerParameter::LandEvaporation,
                NasaPowerParameter::AllSkySurfaceShortwaveRadiation,
            ],
        )
        .unwrap();

        assert_eq!(
            request.url(),
            "https://power.larc.nasa.gov/api/temporal/daily/point?parameters=GWETTOP,GWETROOT,GWETPROF,SFMC,RZMC,PRMC,EVPTRNS,EVLAND,ALLSKY_SFC_SW_DWN&community=AG&longitude=3.05&latitude=36.75&start=20260101&end=20260131&format=JSON"
        );
    }

    #[test]
    fn nasa_power_daily_request_rejects_invalid_coordinates_and_calendar_dates() {
        assert!(matches!(
            NasaPowerDailyPointRequest::new(
                91.0,
                3.0,
                "20260201",
                "20260228",
                NasaPowerCommunity::Ag,
                vec![NasaPowerParameter::TemperatureAt2M]
            ),
            Err(NasaPowerRequestError::InvalidCoordinates)
        ));
        assert!(matches!(
            NasaPowerDailyPointRequest::new(
                36.0,
                3.0,
                "20260230",
                "20260301",
                NasaPowerCommunity::Ag,
                vec![NasaPowerParameter::TemperatureAt2M]
            ),
            Err(NasaPowerRequestError::InvalidDate)
        ));
    }

    #[test]
    fn nasa_power_daily_request_rejects_reversed_ranges_empty_parameters_and_duplicate_parameters()
    {
        assert!(matches!(
            NasaPowerDailyPointRequest::new(
                36.0,
                3.0,
                "20260202",
                "20260201",
                NasaPowerCommunity::Ag,
                vec![NasaPowerParameter::TemperatureAt2M]
            ),
            Err(NasaPowerRequestError::InvalidDateRange)
        ));
        assert!(matches!(
            NasaPowerDailyPointRequest::new(
                36.0,
                3.0,
                "20260201",
                "20260202",
                NasaPowerCommunity::Ag,
                vec![]
            ),
            Err(NasaPowerRequestError::EmptyParameters)
        ));
        assert!(matches!(
            NasaPowerDailyPointRequest::new(
                36.0,
                3.0,
                "20260201",
                "20260202",
                NasaPowerCommunity::Ag,
                vec![
                    NasaPowerParameter::TemperatureAt2M,
                    NasaPowerParameter::TemperatureAt2M
                ]
            ),
            Err(NasaPowerRequestError::DuplicateParameter)
        ));
    }

    #[test]
    fn nasa_power_daily_request_accepts_valid_leap_day() {
        let request = NasaPowerDailyPointRequest::new(
            36.0,
            3.0,
            "20240229",
            "20240301",
            NasaPowerCommunity::Re,
            vec![NasaPowerParameter::RelativeHumidityAt2M],
        )
        .unwrap();

        assert_eq!(request.start_date(), "20240229");
        assert_eq!(request.community(), NasaPowerCommunity::Re);
    }

    #[test]
    fn nasa_power_response_normalizes_daily_series_and_maps_fill_value_to_missing() {
        let request = NasaPowerDailyPointRequest::new(
            36.75,
            3.05,
            "20260101",
            "20260102",
            NasaPowerCommunity::Ag,
            vec![
                NasaPowerParameter::TemperatureAt2M,
                NasaPowerParameter::PrecipitationCorrected,
            ],
        )
        .unwrap();
        let response = NasaPowerDailyResponse::new(vec![
            NasaPowerDailyParameterSeries::new(
                "T2M",
                "C",
                [("20260101", 18.5), ("20260102", -999.0)],
            ),
            NasaPowerDailyParameterSeries::new(
                "PRECTOTCORR",
                "mm/day",
                [("20260101", 2.4), ("20260102", 0.0)],
            ),
        ]);

        let normalized = response.normalize(&request).unwrap();

        assert_eq!(normalized.len(), 4);
        assert_eq!(normalized[0].date(), "20260101");
        assert_eq!(normalized[0].parameter_code(), "T2M");
        assert_eq!(normalized[0].value(), Some(18.5));
        assert_eq!(normalized[1].value(), None);
        assert_eq!(normalized[2].unit_code(), "mm/day");
        assert_eq!(normalized[3].value(), Some(0.0));
    }

    #[test]
    fn nasa_power_response_rejects_duplicate_dates_in_a_parameter_series() {
        let request = NasaPowerDailyPointRequest::new(
            36.75,
            3.05,
            "20260101",
            "20260102",
            NasaPowerCommunity::Ag,
            vec![NasaPowerParameter::TemperatureAt2M],
        )
        .unwrap();
        let response = NasaPowerDailyResponse::new(vec![NasaPowerDailyParameterSeries::new(
            "T2M",
            "C",
            [("20260101", 18.5), ("20260101", 19.0)],
        )]);

        assert_eq!(
            response.normalize(&request),
            Err(NasaPowerResponseError::DuplicateDate)
        );
    }

    #[test]
    fn nasa_power_response_rejects_missing_parameter_series_and_out_of_range_dates() {
        let request = NasaPowerDailyPointRequest::new(
            36.75,
            3.05,
            "20260101",
            "20260102",
            NasaPowerCommunity::Ag,
            vec![NasaPowerParameter::TemperatureAt2M],
        )
        .unwrap();
        let missing = NasaPowerDailyResponse::new(vec![]);
        assert_eq!(
            missing.normalize(&request),
            Err(NasaPowerResponseError::MissingParameterSeries)
        );

        let outside = NasaPowerDailyResponse::new(vec![NasaPowerDailyParameterSeries::new(
            "T2M",
            "C",
            [("20251231", 18.5)],
        )]);
        assert_eq!(
            outside.normalize(&request),
            Err(NasaPowerResponseError::DateOutsideRequestedRange)
        );
    }
    #[test]
    fn environmental_context_summary_keeps_mean_finite_when_accepted_sum_would_overflow() {
        let query = query();
        let first = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-overflow-mean-1").unwrap(),
            EnvironmentalLocationId::parse("field-north").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "radiation",
            1.0e308,
            "W/m2",
            1_800_000_000,
            1_800_010_000,
            1_800_100_000,
            None,
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap();
        let second = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-overflow-mean-2").unwrap(),
            EnvironmentalLocationId::parse("field-north").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "radiation",
            1.0e308,
            "W/m2",
            1_800_010_000,
            1_800_020_000,
            1_800_100_000,
            None,
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap();

        let summary = EnvironmentalContextSummary::build(&query, &[first, second]).unwrap();

        assert_eq!(
            summary.accepted_mean(
                "radiation",
                "W/m2",
                EnvironmentalObservationKind::GriddedEstimate
            ),
            Some(1.0e308)
        );
    }

    #[test]
    fn environmental_query_rejects_duplicate_observation_ids_in_provider_results() {
        let duplicate = observation(
            "env-duplicate-query",
            "field-north",
            1_800_000_000,
            1_800_010_000,
        );

        let result = query().validate_results(&[duplicate.clone(), duplicate]);

        assert_eq!(result, Err(EnvironmentalQueryError::DuplicateObservation));
    }
}
