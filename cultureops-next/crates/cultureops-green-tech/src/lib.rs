//! Domain contracts for provider-sourced environmental context.

use std::fmt;

mod multi_day_water_balance;
mod nasa_power_fao56;
mod nasa_power_water_balance;
mod reference_evapotranspiration;
mod refresh_schedule;
mod satellite_moisture_index;
mod soil_water_stress;
mod vapor_pressure_deficit;
mod water_balance;
mod water_stress_evidence;
pub use multi_day_water_balance::{MultiDayWaterBalance, WaterBalanceDay};
pub use nasa_power_fao56::{NasaPowerFao56Day, NasaPowerFao56Error, NasaPowerFao56Series};
pub use nasa_power_water_balance::{
    DailyWaterBalanceInputs, DatedRootZoneStressAssessment, NasaPowerRootZoneStressError,
    NasaPowerRootZoneStressSeries, NasaPowerWaterBalanceError, NasaPowerWaterBalanceSeries,
};
pub use reference_evapotranspiration::{
    calculate_fao56_reference_evapotranspiration_mm, convert_wind_speed_to_two_metres,
    Fao56DailyWeather, ReferenceEvapotranspirationError,
};
pub use refresh_schedule::*;
pub use satellite_moisture_index::{
    calculate_normalized_difference_moisture_index, compare_ndmi_products, summarize_ndmi_trend,
    SatelliteNdmiError, SatelliteNdmiProduct, SatelliteNdmiTemporalChange, SatelliteNdmiTrend,
    SATELLITE_NDMI_ALGORITHM_VERSION,
};
pub use soil_water_stress::{
    SoilWaterStressAssessment, SoilWaterStressError, SoilWaterStressLevel,
};
pub use vapor_pressure_deficit::{calculate_vapor_pressure_deficit_kpa, VaporPressureDeficitError};
pub use water_balance::{DailyWaterBalance, SoilWaterBalanceResult, WaterBalanceError};
pub use water_stress_evidence::{
    CanopyMoistureEvidence, CanopyMoistureEvidenceSeries, DailyWaterStressEvidence,
    SoilSensorEvidence, SoilSensorEvidenceSeries, WaterEvidenceAgreement, WaterEvidenceError,
    WaterEvidenceFreshness, WaterStressEvidenceAssessment, WaterStressEvidenceTimeline,
};

mod cultivation;
pub use cultivation::*;

mod environmental_query;
pub use environmental_query::*;

mod satellite_catalogue;
pub use satellite_catalogue::*;

mod satellite_indices;
pub use satellite_indices::*;

macro_rules! environmental_id {
    ($name:ident) => {
        #[derive(Clone, Debug, Eq, Hash, PartialEq)]
        pub struct $name(String);

        impl $name {
            pub fn parse(value: impl Into<String>) -> Result<Self, EnvironmentalContextError> {
                let value = value.into();
                if value.trim().is_empty() || value.chars().any(char::is_control) {
                    return Err(EnvironmentalContextError::InvalidIdentifier);
                }
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }
    };
}

environmental_id!(EnvironmentalObservationId);
environmental_id!(EnvironmentalLocationId);
environmental_id!(EnvironmentalSensorId);
environmental_id!(EnvironmentalTelemetryId);

/// A named, georeferenced field, greenhouse, plot or monitoring location.
#[derive(Clone, Debug, PartialEq)]
pub struct EnvironmentalSite {
    id: EnvironmentalLocationId,
    name: String,
    latitude: f64,
    longitude: f64,
    elevation_m: Option<f64>,
}

impl EnvironmentalSite {
    pub fn new(
        id: EnvironmentalLocationId,
        name: impl Into<String>,
        latitude: f64,
        longitude: f64,
        elevation_m: Option<f64>,
    ) -> Result<Self, EnvironmentalContextError> {
        let name = name.into();
        if name.trim().is_empty() || name.chars().any(char::is_control) {
            return Err(EnvironmentalContextError::InvalidSiteName);
        }
        if !latitude.is_finite()
            || !longitude.is_finite()
            || !(-90.0..=90.0).contains(&latitude)
            || !(-180.0..=180.0).contains(&longitude)
        {
            return Err(EnvironmentalContextError::InvalidCoordinates);
        }
        if elevation_m.is_some_and(|value| !value.is_finite()) {
            return Err(EnvironmentalContextError::InvalidElevation);
        }
        Ok(Self {
            id,
            name,
            latitude,
            longitude,
            elevation_m,
        })
    }

    pub fn id(&self) -> &EnvironmentalLocationId {
        &self.id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn latitude(&self) -> f64 {
        self.latitude
    }
    pub fn longitude(&self) -> f64 {
        self.longitude
    }
    pub fn elevation_m(&self) -> Option<f64> {
        self.elevation_m
    }
}

/// Validated site catalogue; identifiers are unique within the register.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnvironmentalSiteRegister {
    sites: Vec<EnvironmentalSite>,
}

impl EnvironmentalSiteRegister {
    pub fn new(sites: Vec<EnvironmentalSite>) -> Result<Self, EnvironmentalContextError> {
        for (index, site) in sites.iter().enumerate() {
            if sites[..index]
                .iter()
                .any(|existing| existing.id() == site.id())
            {
                return Err(EnvironmentalContextError::DuplicateSite);
            }
        }
        Ok(Self { sites })
    }

    pub fn sites(&self) -> &[EnvironmentalSite] {
        &self.sites
    }

    pub fn site(
        &self,
        id: &EnvironmentalLocationId,
    ) -> Result<&EnvironmentalSite, EnvironmentalContextError> {
        self.sites
            .iter()
            .find(|site| site.id() == id)
            .ok_or(EnvironmentalContextError::SiteNotFound)
    }
}

/// A physical sensor deployment and the parameters it is configured to report.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnvironmentalSensor {
    id: EnvironmentalSensorId,
    site_id: EnvironmentalLocationId,
    sensor_type: String,
    parameter_codes: Vec<String>,
    installed_at: i64,
    retired_at: Option<i64>,
}

impl EnvironmentalSensor {
    pub fn new(
        id: impl Into<String>,
        site_id: EnvironmentalLocationId,
        sensor_type: impl Into<String>,
        parameter_codes: Vec<String>,
        installed_at: i64,
        retired_at: Option<i64>,
    ) -> Result<Self, EnvironmentalContextError> {
        let id = EnvironmentalSensorId::parse(id)?;
        let sensor_type = sensor_type.into();
        if sensor_type.trim().is_empty() || sensor_type.chars().any(char::is_control) {
            return Err(EnvironmentalContextError::InvalidSensorType);
        }
        if parameter_codes.is_empty()
            || parameter_codes
                .iter()
                .any(|code| code.trim().is_empty() || code.chars().any(char::is_control))
        {
            return Err(EnvironmentalContextError::InvalidSensorParameters);
        }
        for (index, code) in parameter_codes.iter().enumerate() {
            if parameter_codes[..index]
                .iter()
                .any(|existing| existing == code)
            {
                return Err(EnvironmentalContextError::InvalidSensorParameters);
            }
        }
        if retired_at.is_some_and(|retired| retired < installed_at) {
            return Err(EnvironmentalContextError::InvalidSensorLifecycle);
        }
        Ok(Self {
            id,
            site_id,
            sensor_type,
            parameter_codes,
            installed_at,
            retired_at,
        })
    }

    pub fn id(&self) -> &EnvironmentalSensorId {
        &self.id
    }
    pub fn site_id(&self) -> &EnvironmentalLocationId {
        &self.site_id
    }
    pub fn sensor_type(&self) -> &str {
        &self.sensor_type
    }
    pub fn parameter_codes(&self) -> &[String] {
        &self.parameter_codes
    }
    pub fn installed_at(&self) -> i64 {
        self.installed_at
    }
    pub fn retired_at(&self) -> Option<i64> {
        self.retired_at
    }
}

/// Validated sensor inventory with referential integrity to known sites.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EnvironmentalSensorRegister {
    sensors: Vec<EnvironmentalSensor>,
}

impl EnvironmentalSensorRegister {
    pub fn new(
        sensors: Vec<EnvironmentalSensor>,
        sites: &EnvironmentalSiteRegister,
    ) -> Result<Self, EnvironmentalContextError> {
        for (index, sensor) in sensors.iter().enumerate() {
            sites.site(sensor.site_id())?;
            if sensors[..index]
                .iter()
                .any(|existing| existing.id() == sensor.id())
            {
                return Err(EnvironmentalContextError::DuplicateSensor);
            }
        }
        Ok(Self { sensors })
    }

    pub fn sensors(&self) -> &[EnvironmentalSensor] {
        &self.sensors
    }

    pub fn sensor(&self, id: &str) -> Result<&EnvironmentalSensor, EnvironmentalContextError> {
        self.sensors
            .iter()
            .find(|sensor| sensor.id().as_str() == id)
            .ok_or(EnvironmentalContextError::InvalidIdentifier)
    }

    /// Inserts new sensors and replaces matching stable IDs atomically.
    pub fn upsert_batch(
        &self,
        incoming: Vec<EnvironmentalSensor>,
        sites: &EnvironmentalSiteRegister,
    ) -> Result<Self, EnvironmentalContextError> {
        let incoming = Self::new(incoming, sites)?;
        let mut combined = self.sensors.clone();
        for sensor in incoming.sensors {
            if let Some(index) = combined
                .iter()
                .position(|existing| existing.id() == sensor.id())
            {
                combined[index] = sensor;
            } else {
                combined.push(sensor);
            }
        }
        Self::new(combined, sites)
    }
}

/// A timestamped value emitted by a configured physical sensor.
#[derive(Clone, Debug, PartialEq)]
pub struct EnvironmentalTelemetry {
    id: EnvironmentalTelemetryId,
    sensor_id: EnvironmentalSensorId,
    parameter_code: String,
    value: f64,
    unit_code: String,
    observed_at: i64,
}

impl EnvironmentalTelemetry {
    pub fn new(
        id: impl Into<String>,
        sensor_id: impl Into<String>,
        parameter_code: impl Into<String>,
        value: f64,
        unit_code: impl Into<String>,
        observed_at: i64,
    ) -> Result<Self, EnvironmentalContextError> {
        let id = EnvironmentalTelemetryId::parse(id)?;
        let sensor_id = EnvironmentalSensorId::parse(sensor_id)?;
        let parameter_code = parameter_code.into();
        let unit_code = unit_code.into();

        if !value.is_finite() {
            return Err(EnvironmentalContextError::InvalidTelemetryValue);
        }
        if parameter_code.trim().is_empty() || parameter_code.chars().any(char::is_control) {
            return Err(EnvironmentalContextError::InvalidTelemetryParameter);
        }
        if unit_code.trim().is_empty() || unit_code.chars().any(char::is_control) {
            return Err(EnvironmentalContextError::InvalidTelemetryUnit);
        }

        Ok(Self {
            id,
            sensor_id,
            parameter_code,
            value,
            unit_code,
            observed_at,
        })
    }

    pub fn id(&self) -> &EnvironmentalTelemetryId {
        &self.id
    }
    pub fn sensor_id(&self) -> &EnvironmentalSensorId {
        &self.sensor_id
    }
    pub fn parameter_code(&self) -> &str {
        &self.parameter_code
    }
    pub fn value(&self) -> f64 {
        self.value
    }
    pub fn unit_code(&self) -> &str {
        &self.unit_code
    }
    pub fn observed_at(&self) -> i64 {
        self.observed_at
    }
}

/// Telemetry history with sensor existence, parameter and lifecycle validation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnvironmentalTelemetryRegister {
    readings: Vec<EnvironmentalTelemetry>,
}

impl EnvironmentalTelemetryRegister {
    pub fn new(
        readings: Vec<EnvironmentalTelemetry>,
        sensors: &EnvironmentalSensorRegister,
    ) -> Result<Self, EnvironmentalContextError> {
        for (index, reading) in readings.iter().enumerate() {
            let sensor = sensors
                .sensor(reading.sensor_id().as_str())
                .map_err(|_| EnvironmentalContextError::SensorNotFound)?;

            if !sensor
                .parameter_codes()
                .iter()
                .any(|code| code == reading.parameter_code())
            {
                return Err(EnvironmentalContextError::InvalidTelemetryParameter);
            }
            if reading.observed_at() < sensor.installed_at()
                || sensor
                    .retired_at()
                    .is_some_and(|retired_at| reading.observed_at() > retired_at)
            {
                return Err(EnvironmentalContextError::InvalidTelemetryTime);
            }
            if readings[..index]
                .iter()
                .any(|existing| existing.id() == reading.id())
            {
                return Err(EnvironmentalContextError::DuplicateTelemetry);
            }
        }

        Ok(Self { readings })
    }

    pub fn readings(&self) -> &[EnvironmentalTelemetry] {
        &self.readings
    }

    pub fn reading(&self, id: &str) -> Result<&EnvironmentalTelemetry, EnvironmentalContextError> {
        self.readings
            .iter()
            .find(|reading| reading.id().as_str() == id)
            .ok_or(EnvironmentalContextError::InvalidIdentifier)
    }

    /// Inserts new readings and replaces matching stable IDs atomically.
    pub fn upsert_batch(
        &self,
        incoming: Vec<EnvironmentalTelemetry>,
        sensors: &EnvironmentalSensorRegister,
    ) -> Result<Self, EnvironmentalContextError> {
        let incoming = Self::new(incoming, sensors)?;
        let mut combined = self.readings.clone();
        for reading in incoming.readings {
            if let Some(index) = combined
                .iter()
                .position(|existing| existing.id() == reading.id())
            {
                combined[index] = reading;
            } else {
                combined.push(reading);
            }
        }
        Self::new(combined, sensors)
    }
}

/// Provider identity is kept separate from the dataset identifier.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvironmentalProvider {
    NasaPower,
    NasaModis,
    CopernicusSentinel2,
    EarthSearchAws,
}

/// Distinguishes modelled weather grids from satellite-derived aggregates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvironmentalObservationKind {
    GriddedEstimate,
    SatelliteDerivedAggregate,
}

/// Quality is an explicit provider/processing assessment, not a diagnosis.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvironmentalQuality {
    Accepted,
    Suspect,
    NoData,
    CloudContaminated,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvironmentalContextError {
    InvalidIdentifier,
    InvalidProvenance,
    InvalidValue,
    InvalidObservationPeriod,
    RetrievedBeforeObservation,
    InvalidSpatialResolution,
    InvalidSiteName,
    InvalidCoordinates,
    InvalidElevation,
    DuplicateSite,
    SiteNotFound,
    InvalidSensorType,
    InvalidSensorParameters,
    InvalidSensorLifecycle,
    DuplicateSensor,
    InvalidTelemetryValue,
    InvalidTelemetryUnit,
    InvalidTelemetryTime,
    InvalidTelemetryParameter,
    SensorNotFound,
    DuplicateTelemetry,
    DuplicateObservation,
}

/// Immutable provider-sourced environmental evidence.
///
/// This record is deliberately separate from MeasurementRecord and IoT
/// telemetry. It carries both observation and retrieval times plus source
/// resolution and quality metadata.
#[derive(Clone, Debug, PartialEq)]
pub struct ExternalEnvironmentalObservation {
    id: EnvironmentalObservationId,
    location_id: EnvironmentalLocationId,
    provider: EnvironmentalProvider,
    dataset: String,
    parameter_code: String,
    value: f64,
    unit_code: String,
    observed_from: i64,
    observed_until: i64,
    retrieved_at: i64,
    spatial_resolution_m: Option<f64>,
    kind: EnvironmentalObservationKind,
    quality: EnvironmentalQuality,
    source_url: String,
    source_metadata_json: Option<String>,
}

impl ExternalEnvironmentalObservation {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: EnvironmentalObservationId,
        location_id: EnvironmentalLocationId,
        provider: EnvironmentalProvider,
        dataset: impl Into<String>,
        parameter_code: impl Into<String>,
        value: f64,
        unit_code: impl Into<String>,
        observed_from: i64,
        observed_until: i64,
        retrieved_at: i64,
        spatial_resolution_m: Option<f64>,
        kind: EnvironmentalObservationKind,
        quality: EnvironmentalQuality,
        source_url: impl Into<String>,
    ) -> Result<Self, EnvironmentalContextError> {
        let dataset = dataset.into();
        let parameter_code = parameter_code.into();
        let unit_code = unit_code.into();
        let source_url = source_url.into();

        if dataset.trim().is_empty()
            || dataset.chars().any(char::is_control)
            || parameter_code.trim().is_empty()
            || parameter_code.chars().any(char::is_control)
            || unit_code.trim().is_empty()
            || unit_code.chars().any(char::is_control)
            || !source_url.starts_with("https://")
            || source_url.chars().any(char::is_control)
        {
            return Err(EnvironmentalContextError::InvalidProvenance);
        }
        if !value.is_finite() {
            return Err(EnvironmentalContextError::InvalidValue);
        }
        if observed_from > observed_until {
            return Err(EnvironmentalContextError::InvalidObservationPeriod);
        }
        if retrieved_at < observed_until {
            return Err(EnvironmentalContextError::RetrievedBeforeObservation);
        }
        if spatial_resolution_m
            .is_some_and(|resolution| !resolution.is_finite() || resolution <= 0.0)
        {
            return Err(EnvironmentalContextError::InvalidSpatialResolution);
        }

        Ok(Self {
            id,
            location_id,
            provider,
            dataset,
            parameter_code,
            value,
            unit_code,
            observed_from,
            observed_until,
            retrieved_at,
            spatial_resolution_m,
            kind,
            quality,
            source_url,
            source_metadata_json: None,
        })
    }

    /// Attaches the original provider metadata as an opaque JSON document.
    /// Parsing and provider-specific interpretation remain in infrastructure adapters.
    pub fn with_source_metadata_json(
        mut self,
        metadata: impl Into<String>,
    ) -> Result<Self, EnvironmentalContextError> {
        let metadata = metadata.into();
        if metadata.trim().is_empty()
            || metadata
                .chars()
                .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
        {
            return Err(EnvironmentalContextError::InvalidProvenance);
        }
        self.source_metadata_json = Some(metadata);
        Ok(self)
    }

    pub fn id(&self) -> &EnvironmentalObservationId {
        &self.id
    }
    pub fn location_id(&self) -> &EnvironmentalLocationId {
        &self.location_id
    }
    pub fn provider(&self) -> EnvironmentalProvider {
        self.provider
    }
    pub fn dataset(&self) -> &str {
        &self.dataset
    }
    pub fn parameter_code(&self) -> &str {
        &self.parameter_code
    }
    pub fn value(&self) -> f64 {
        self.value
    }
    pub fn unit_code(&self) -> &str {
        &self.unit_code
    }
    pub fn observed_from(&self) -> i64 {
        self.observed_from
    }
    pub fn observed_until(&self) -> i64 {
        self.observed_until
    }
    pub fn retrieved_at(&self) -> i64 {
        self.retrieved_at
    }
    pub fn spatial_resolution_m(&self) -> Option<f64> {
        self.spatial_resolution_m
    }
    pub fn kind(&self) -> EnvironmentalObservationKind {
        self.kind
    }
    pub fn quality(&self) -> EnvironmentalQuality {
        self.quality
    }
    pub fn source_url(&self) -> &str {
        &self.source_url
    }
    pub fn source_metadata_json(&self) -> Option<&str> {
        self.source_metadata_json.as_deref()
    }
}

/// Coverage diagnostics for one satellite index acquisition and one
/// provider/parameter series. Counts are kept separate by quality; values are
/// never averaged across units or quality classes.
#[derive(Clone, Debug, PartialEq)]
pub struct SatelliteEnvironmentalCoveragePoint {
    scene_id: String,
    acquired_at: i64,
    index_code: &'static str,
    index_mean: f64,
    observation_count: usize,
    accepted_count: usize,
    suspect_count: usize,
    no_data_count: usize,
    cloud_contaminated_count: usize,
}

impl SatelliteEnvironmentalCoveragePoint {
    pub fn scene_id(&self) -> &str {
        &self.scene_id
    }
    pub fn acquired_at(&self) -> i64 {
        self.acquired_at
    }
    pub fn index_code(&self) -> &'static str {
        self.index_code
    }
    pub fn index_mean(&self) -> f64 {
        self.index_mean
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
}

/// A quality-screened pair between one satellite index acquisition and one
/// uniquely matching accepted environmental observation. Values retain their
/// original unit; pairs from different units must never be combined analytically.
#[derive(Clone, Debug, PartialEq)]
pub struct SatelliteEnvironmentalPair {
    scene_id: String,
    acquired_at: i64,
    index_code: &'static str,
    index_mean: f64,
    observation_id: String,
    environmental_value: f64,
    environmental_unit: String,
}

impl SatelliteEnvironmentalPair {
    pub fn scene_id(&self) -> &str {
        &self.scene_id
    }
    pub fn acquired_at(&self) -> i64 {
        self.acquired_at
    }
    pub fn index_code(&self) -> &'static str {
        self.index_code
    }
    pub fn index_mean(&self) -> f64 {
        self.index_mean
    }
    pub fn observation_id(&self) -> &str {
        &self.observation_id
    }
    pub fn environmental_value(&self) -> f64 {
        self.environmental_value
    }
    pub fn environmental_unit(&self) -> &str {
        &self.environmental_unit
    }
}

/// Result of a Pearson comparison between a satellite index and one
/// environmental parameter. The coefficient describes association, not causation.
#[derive(Clone, Debug, PartialEq)]
pub struct SatelliteEnvironmentalCorrelation {
    sample_count: usize,
    environmental_unit: String,
    pearson_r: f64,
}

impl SatelliteEnvironmentalCorrelation {
    pub fn sample_count(&self) -> usize {
        self.sample_count
    }
    pub fn environmental_unit(&self) -> &str {
        &self.environmental_unit
    }
    pub fn pearson_r(&self) -> f64 {
        self.pearson_r
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SatelliteEnvironmentalCorrelationError {
    InsufficientSamples,
    InconsistentUnits,
    InconsistentIndices,
    DuplicateScene,
    ConstantSeries,
}

/// Computes Pearson's r only for at least three pairs with one consistent
/// environmental unit and non-constant values on both axes. This is descriptive
/// association only; temporal/spatial alignment must be established when pairing.
pub fn summarize_satellite_environmental_correlation(
    pairs: &[SatelliteEnvironmentalPair],
    minimum_samples: usize,
) -> Result<SatelliteEnvironmentalCorrelation, SatelliteEnvironmentalCorrelationError> {
    let required = minimum_samples.max(3);
    if pairs.len() < required {
        return Err(SatelliteEnvironmentalCorrelationError::InsufficientSamples);
    }
    let unit = pairs[0].environmental_unit();
    if pairs.iter().any(|pair| pair.environmental_unit() != unit) {
        return Err(SatelliteEnvironmentalCorrelationError::InconsistentUnits);
    }

    let index = pairs[0].index_code();
    if pairs.iter().any(|pair| pair.index_code() != index) {
        return Err(SatelliteEnvironmentalCorrelationError::InconsistentIndices);
    }

    let n = pairs.len() as f64;
    let mean_x = pairs.iter().map(|pair| pair.index_mean).sum::<f64>() / n;
    let mean_y = pairs
        .iter()
        .map(|pair| pair.environmental_value)
        .sum::<f64>()
        / n;
    let mut covariance = 0.0;
    let mut variance_x = 0.0;
    let mut variance_y = 0.0;
    for pair in pairs {
        let dx = pair.index_mean - mean_x;
        let dy = pair.environmental_value - mean_y;
        covariance += dx * dy;
        variance_x += dx * dx;
        variance_y += dy * dy;
    }
    if variance_x <= f64::EPSILON || variance_y <= f64::EPSILON {
        return Err(SatelliteEnvironmentalCorrelationError::ConstantSeries);
    }

    // Repeated acquisitions would overweight a scene and inflate sample count.
    for (i, pair) in pairs.iter().enumerate() {
        if pairs[..i]
            .iter()
            .any(|other| other.scene_id() == pair.scene_id())
        {
            return Err(SatelliteEnvironmentalCorrelationError::DuplicateScene);
        }
    }

    let pearson_r = (covariance / (variance_x.sqrt() * variance_y.sqrt())).clamp(-1.0, 1.0);
    Ok(SatelliteEnvironmentalCorrelation {
        sample_count: pairs.len(),
        environmental_unit: unit.to_owned(),
        pearson_r,
    })
}

/// Validated catalogue of provider-sourced environmental observations.
///
/// Every observation must reference a registered site and have a unique
/// observation identifier. Batch append is immutable and all-or-nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnvironmentalObservationRegister {
    observations: Vec<ExternalEnvironmentalObservation>,
}

impl EnvironmentalObservationRegister {
    pub fn new(
        observations: Vec<ExternalEnvironmentalObservation>,
        sites: &EnvironmentalSiteRegister,
    ) -> Result<Self, EnvironmentalContextError> {
        for (index, observation) in observations.iter().enumerate() {
            sites.site(observation.location_id())?;
            if observations[..index]
                .iter()
                .any(|existing| existing.id() == observation.id())
            {
                return Err(EnvironmentalContextError::DuplicateObservation);
            }
        }

        Ok(Self { observations })
    }

    pub fn observations(&self) -> &[ExternalEnvironmentalObservation] {
        &self.observations
    }

    /// Builds an acquisition-ordered NDVI coverage series for a single provider
    /// parameter. Each scene remains present, including scenes with no matching
    /// observation, so missing temporal coverage is measurable rather than hidden.
    pub fn ndvi_environmental_coverage_series(
        &self,
        site: &EnvironmentalSite,
        products: &[crate::SatelliteNdviProduct],
        provider: EnvironmentalProvider,
        parameter_code: &str,
    ) -> Vec<SatelliteEnvironmentalCoveragePoint> {
        let mut products = products.iter().collect::<Vec<_>>();
        products.sort_by(|left, right| {
            left.acquired_at()
                .cmp(&right.acquired_at())
                .then_with(|| left.scene_id().cmp(right.scene_id()))
        });
        products
            .into_iter()
            .map(|product| {
                let matches =
                    self.observations_aligned_with_ndvi(site, product, provider, parameter_code);
                Self::coverage_point(
                    product.scene_id(),
                    product.acquired_at(),
                    "NDVI",
                    product.mean(),
                    matches,
                )
            })
            .collect()
    }

    /// Builds an acquisition-ordered NDMI coverage series. NDMI is an indicator
    /// of canopy water content, not a direct measurement of soil moisture.
    pub fn ndmi_environmental_coverage_series(
        &self,
        site: &EnvironmentalSite,
        products: &[crate::SatelliteNdmiProduct],
        provider: EnvironmentalProvider,
        parameter_code: &str,
    ) -> Vec<SatelliteEnvironmentalCoveragePoint> {
        let mut products = products.iter().collect::<Vec<_>>();
        products.sort_by_key(|product| (product.acquired_at(), product.scene_id()));
        products
            .into_iter()
            .map(|product| {
                let matches =
                    self.observations_aligned_with_ndmi(site, product, provider, parameter_code);
                Self::coverage_point(
                    product.scene_id(),
                    product.acquired_at(),
                    "NDMI",
                    product.mean(),
                    matches,
                )
            })
            .collect()
    }

    fn coverage_point(
        scene_id: &str,
        acquired_at: i64,
        index_code: &'static str,
        index_mean: f64,
        observations: Vec<&ExternalEnvironmentalObservation>,
    ) -> SatelliteEnvironmentalCoveragePoint {
        let mut point = SatelliteEnvironmentalCoveragePoint {
            scene_id: scene_id.to_owned(),
            acquired_at,
            index_code,
            index_mean,
            observation_count: observations.len(),
            accepted_count: 0,
            suspect_count: 0,
            no_data_count: 0,
            cloud_contaminated_count: 0,
        };
        for observation in observations {
            match observation.quality() {
                EnvironmentalQuality::Accepted => point.accepted_count += 1,
                EnvironmentalQuality::Suspect => point.suspect_count += 1,
                EnvironmentalQuality::NoData => point.no_data_count += 1,
                EnvironmentalQuality::CloudContaminated => point.cloud_contaminated_count += 1,
            }
        }
        point
    }

    /// Produces analysis-ready NDVI/environment pairs only when exactly one
    /// Accepted observation matches the scene footprint, acquisition instant,
    /// site, provider and parameter. Missing or ambiguous matches are omitted;
    /// suspect and invalid-quality records are never promoted.
    pub fn ndvi_environmental_pairs(
        &self,
        site: &EnvironmentalSite,
        products: &[crate::SatelliteNdviProduct],
        provider: EnvironmentalProvider,
        parameter_code: &str,
    ) -> Vec<SatelliteEnvironmentalPair> {
        let mut pairs = Vec::new();
        for product in products {
            let accepted = self
                .observations_aligned_with_ndvi(site, product, provider, parameter_code)
                .into_iter()
                .filter(|observation| observation.quality() == EnvironmentalQuality::Accepted)
                .collect::<Vec<_>>();
            if accepted.len() == 1 {
                let observation = accepted[0];
                pairs.push(SatelliteEnvironmentalPair {
                    scene_id: product.scene_id().to_owned(),
                    acquired_at: product.acquired_at(),
                    index_code: "NDVI",
                    index_mean: product.mean(),
                    observation_id: observation.id().as_str().to_owned(),
                    environmental_value: observation.value(),
                    environmental_unit: observation.unit_code().to_owned(),
                });
            }
        }
        pairs.sort_by(|left, right| {
            left.acquired_at
                .cmp(&right.acquired_at)
                .then_with(|| left.scene_id.cmp(&right.scene_id))
        });
        pairs
    }

    /// NDMI counterpart to NDVI pairing. NDMI is a canopy-water proxy, not a
    /// direct soil-moisture measurement. Original environmental units are retained.
    pub fn ndmi_environmental_pairs(
        &self,
        site: &EnvironmentalSite,
        products: &[crate::SatelliteNdmiProduct],
        provider: EnvironmentalProvider,
        parameter_code: &str,
    ) -> Vec<SatelliteEnvironmentalPair> {
        let mut pairs = Vec::new();
        for product in products {
            let accepted = self
                .observations_aligned_with_ndmi(site, product, provider, parameter_code)
                .into_iter()
                .filter(|observation| observation.quality() == EnvironmentalQuality::Accepted)
                .collect::<Vec<_>>();
            if accepted.len() == 1 {
                let observation = accepted[0];
                pairs.push(SatelliteEnvironmentalPair {
                    scene_id: product.scene_id().to_owned(),
                    acquired_at: product.acquired_at(),
                    index_code: "NDMI",
                    index_mean: product.mean(),
                    observation_id: observation.id().as_str().to_owned(),
                    environmental_value: observation.value(),
                    environmental_unit: observation.unit_code().to_owned(),
                });
            }
        }
        pairs.sort_by(|left, right| {
            left.acquired_at
                .cmp(&right.acquired_at)
                .then_with(|| left.scene_id.cmp(&right.scene_id))
        });
        pairs
    }

    /// Returns one provider/parameter series for a site, ordered by observation
    /// end time. Units and source records are deliberately not normalized or merged.
    pub fn series_for(
        &self,
        location_id: &EnvironmentalLocationId,
        provider: EnvironmentalProvider,
        parameter_code: &str,
    ) -> Vec<&ExternalEnvironmentalObservation> {
        let mut series = self
            .observations
            .iter()
            .filter(|observation| {
                observation.location_id() == location_id
                    && observation.provider() == provider
                    && observation.parameter_code() == parameter_code
            })
            .collect::<Vec<_>>();
        series.sort_by_key(|observation| {
            (
                observation.observed_until(),
                observation.observed_from(),
                observation.id().as_str(),
            )
        });
        series
    }

    /// Returns provider/parameter observations intersecting an inclusive time window.
    /// A record is retained when any part of its observation interval overlaps the window.
    /// Reversed windows return no records; source units and provenance remain untouched.
    pub fn series_overlapping_window(
        &self,
        location_id: &EnvironmentalLocationId,
        provider: EnvironmentalProvider,
        parameter_code: &str,
        window_from: i64,
        window_until: i64,
    ) -> Vec<&ExternalEnvironmentalObservation> {
        if window_from > window_until {
            return Vec::new();
        }
        let mut series = self
            .observations
            .iter()
            .filter(|observation| {
                observation.location_id() == location_id
                    && observation.provider() == provider
                    && observation.parameter_code() == parameter_code
                    && observation.observed_from() <= window_until
                    && observation.observed_until() >= window_from
            })
            .collect::<Vec<_>>();
        series.sort_by_key(|observation| {
            (
                observation.observed_until(),
                observation.observed_from(),
                observation.id().as_str(),
            )
        });
        series
    }

    /// Returns observations whose inclusive validity interval contains an instant.
    /// Intended to align a point acquisition (for example, a satellite scene)
    /// with environmental context without interpolating or combining values.
    pub fn observations_covering_timestamp(
        &self,
        location_id: &EnvironmentalLocationId,
        provider: EnvironmentalProvider,
        parameter_code: &str,
        timestamp: i64,
    ) -> Vec<&ExternalEnvironmentalObservation> {
        let mut matches = self
            .observations
            .iter()
            .filter(|observation| {
                observation.location_id() == location_id
                    && observation.provider() == provider
                    && observation.parameter_code() == parameter_code
                    && observation.observed_from() <= timestamp
                    && observation.observed_until() >= timestamp
            })
            .collect::<Vec<_>>();
        matches.sort_by_key(|observation| {
            (
                observation.observed_from(),
                observation.observed_until(),
                observation.id().as_str(),
            )
        });
        matches
    }

    /// Aligns provider observations with a satellite acquisition only when the
    /// registered site lies inside the scene footprint and the observation interval
    /// contains the acquisition instant. Quality and source units are preserved.
    /// The footprint uses [west, south, east, north] WGS84 coordinates.
    pub fn observations_aligned_with_satellite_footprint(
        &self,
        site: &EnvironmentalSite,
        footprint_wgs84: [f64; 4],
        provider: EnvironmentalProvider,
        parameter_code: &str,
        acquired_at: i64,
    ) -> Vec<&ExternalEnvironmentalObservation> {
        let [west, south, east, north] = footprint_wgs84;
        if !west.is_finite()
            || !south.is_finite()
            || !east.is_finite()
            || !north.is_finite()
            || west < -180.0
            || east > 180.0
            || south < -90.0
            || north > 90.0
            || west > east
            || south > north
            || site.longitude() < west
            || site.longitude() > east
            || site.latitude() < south
            || site.latitude() > north
        {
            return Vec::new();
        }

        self.observations_covering_timestamp(site.id(), provider, parameter_code, acquired_at)
    }

    /// Aligns a NASA POWER (or other provider) observation series to an NDVI
    /// acquisition using the product's own timestamp and scene footprint.
    pub fn observations_aligned_with_ndvi<'a>(
        &'a self,
        site: &EnvironmentalSite,
        product: &crate::SatelliteNdviProduct,
        provider: EnvironmentalProvider,
        parameter_code: &str,
    ) -> Vec<&'a ExternalEnvironmentalObservation> {
        self.observations_aligned_with_satellite_footprint(
            site,
            product.bbox_wgs84(),
            provider,
            parameter_code,
            product.acquired_at(),
        )
    }

    /// Aligns environmental observations to an NDMI acquisition. NDMI remains a
    /// canopy-water proxy; this method does not reinterpret it as soil moisture.
    pub fn observations_aligned_with_ndmi<'a>(
        &'a self,
        site: &EnvironmentalSite,
        product: &crate::SatelliteNdmiProduct,
        provider: EnvironmentalProvider,
        parameter_code: &str,
    ) -> Vec<&'a ExternalEnvironmentalObservation> {
        self.observations_aligned_with_satellite_footprint(
            site,
            product.bbox_wgs84(),
            provider,
            parameter_code,
            product.acquired_at(),
        )
    }

    pub fn observation(
        &self,
        id: &EnvironmentalObservationId,
    ) -> Option<&ExternalEnvironmentalObservation> {
        self.observations
            .iter()
            .find(|observation| observation.id() == id)
    }

    /// Returns a new register only if the complete incoming batch is valid.
    /// Existing state is never partially modified on failure.
    pub fn append_batch(
        &self,
        incoming: Vec<ExternalEnvironmentalObservation>,
        sites: &EnvironmentalSiteRegister,
    ) -> Result<Self, EnvironmentalContextError> {
        let mut combined = self.observations.clone();
        combined.extend(incoming);
        Self::new(combined, sites)
    }

    /// Inserts new provider observations and explicitly replaces matching IDs.
    /// The incoming batch and final register are validated atomically.
    pub fn upsert_batch(
        &self,
        incoming: Vec<ExternalEnvironmentalObservation>,
        sites: &EnvironmentalSiteRegister,
    ) -> Result<Self, EnvironmentalContextError> {
        let incoming = Self::new(incoming, sites)?;
        let mut combined = self.observations.clone();
        for observation in incoming.observations {
            if let Some(index) = combined
                .iter()
                .position(|existing| existing.id() == observation.id())
            {
                combined[index] = observation;
            } else {
                combined.push(observation);
            }
        }
        Self::new(combined, sites)
    }
}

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
        assert_eq!(record.spatial_resolution_m(), Some(55_000.0));
        assert_eq!(record.kind(), EnvironmentalObservationKind::GriddedEstimate);
        assert_eq!(record.quality(), EnvironmentalQuality::Accepted);
        assert_eq!(
            record.source_url(),
            "https://power.larc.nasa.gov/api/temporal/daily"
        );
    }

    #[test]
    fn environmental_series_keeps_provider_parameter_and_unit_boundaries() {
        let first = observation();
        let later = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-observation-2").unwrap(),
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "relative_humidity",
            58.0,
            "%",
            1_800_086_400,
            1_800_172_800,
            1_800_200_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap();
        let other_parameter = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-observation-3").unwrap(),
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "PRECTOTCORR",
            2.5,
            "mm",
            1_800_000_000,
            1_800_086_400,
            1_800_100_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap();
        let sites = EnvironmentalSiteRegister::new(vec![EnvironmentalSite::new(
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            "Field",
            36.75,
            3.05,
            None,
        )
        .unwrap()])
        .unwrap();
        let register =
            EnvironmentalObservationRegister::new(vec![later, other_parameter, first], &sites)
                .unwrap();
        let series = register.series_for(
            &EnvironmentalLocationId::parse("location-field-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "relative_humidity",
        );
        assert_eq!(series.len(), 2);
        assert_eq!(series[0].id().as_str(), "env-observation-1");
        assert_eq!(series[1].id().as_str(), "env-observation-2");
        assert_eq!(series[0].unit_code(), "%");
        assert_eq!(series[1].unit_code(), "%");
    }

    #[test]
    fn environmental_observation_at_satellite_acquisition_uses_inclusive_interval_bounds() {
        let mut record = observation();
        let sites = EnvironmentalSiteRegister::new(vec![EnvironmentalSite::new(
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            "Field",
            36.75,
            3.05,
            None,
        )
        .unwrap()])
        .unwrap();
        let register = EnvironmentalObservationRegister::new(vec![record.clone()], &sites).unwrap();
        let location = EnvironmentalLocationId::parse("location-field-1").unwrap();

        assert_eq!(
            register
                .observations_covering_timestamp(
                    &location,
                    EnvironmentalProvider::NasaPower,
                    "relative_humidity",
                    1_800_000_000,
                )
                .len(),
            1
        );
        assert_eq!(
            register
                .observations_covering_timestamp(
                    &location,
                    EnvironmentalProvider::NasaPower,
                    "relative_humidity",
                    1_800_086_400,
                )
                .len(),
            1
        );
        assert!(register
            .observations_covering_timestamp(
                &location,
                EnvironmentalProvider::NasaPower,
                "relative_humidity",
                1_800_086_401,
            )
            .is_empty());
        record = record
            .with_source_metadata_json("{\"fixture\":true}")
            .unwrap();
        assert_eq!(record.unit_code(), "%");
    }

    #[test]
    fn environmental_series_window_keeps_intersecting_intervals_and_excludes_others() {
        let earlier = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("window-before").unwrap(),
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "relative_humidity",
            60.0,
            "%",
            1_700_000_000,
            1_700_086_400,
            1_700_100_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap();
        let overlapping = observation();
        let later = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("window-after").unwrap(),
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "relative_humidity",
            55.0,
            "%",
            1_800_086_400,
            1_800_172_800,
            1_800_200_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap();
        let sites = EnvironmentalSiteRegister::new(vec![EnvironmentalSite::new(
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            "Field",
            36.75,
            3.05,
            None,
        )
        .unwrap()])
        .unwrap();
        let register =
            EnvironmentalObservationRegister::new(vec![later, overlapping, earlier], &sites)
                .unwrap();

        let series = register.series_overlapping_window(
            &EnvironmentalLocationId::parse("location-field-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "relative_humidity",
            1_800_086_400,
            1_800_086_400,
        );
        assert_eq!(series.len(), 2);
        assert_eq!(series[0].id().as_str(), "env-observation-1");
        assert_eq!(series[1].id().as_str(), "window-after");
        assert!(series.iter().all(|record| record.unit_code() == "%"));
        assert!(register
            .series_overlapping_window(
                &EnvironmentalLocationId::parse("location-field-1").unwrap(),
                EnvironmentalProvider::NasaPower,
                "relative_humidity",
                1_800_086_401,
                1_800_086_400,
            )
            .is_empty());
    }

    #[test]
    fn satellite_alignment_requires_site_inside_scene_footprint_and_keeps_quality() {
        let record = observation();
        let suspect = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("env-suspect").unwrap(),
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "relative_humidity",
            70.0,
            "%",
            1_800_000_000,
            1_800_086_400,
            1_800_100_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Suspect,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap();
        let site = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            "Field",
            36.75,
            3.05,
            None,
        )
        .unwrap();
        let sites = EnvironmentalSiteRegister::new(vec![site.clone()]).unwrap();
        let register =
            EnvironmentalObservationRegister::new(vec![record, suspect], &sites).unwrap();

        let aligned = register.observations_aligned_with_satellite_footprint(
            &site,
            [3.0, 36.7, 3.1, 36.8],
            EnvironmentalProvider::NasaPower,
            "relative_humidity",
            1_800_086_400,
        );
        assert_eq!(aligned.len(), 2);
        assert_eq!(aligned[0].quality(), EnvironmentalQuality::Accepted);
        assert_eq!(aligned[1].quality(), EnvironmentalQuality::Suspect);
        assert!(register
            .observations_aligned_with_satellite_footprint(
                &site,
                [3.1, 36.7, 3.2, 36.8],
                EnvironmentalProvider::NasaPower,
                "relative_humidity",
                1_800_086_400,
            )
            .is_empty());
        assert!(register
            .observations_aligned_with_satellite_footprint(
                &site,
                [3.0, 36.7, 3.1, 36.8],
                EnvironmentalProvider::NasaPower,
                "relative_humidity",
                1_800_086_401,
            )
            .is_empty());
    }

    #[test]
    fn environmental_observations_align_directly_with_ndvi_and_ndmi_products() {
        let site = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("location-field-1").unwrap(),
            "Field",
            36.75,
            3.05,
            None,
        )
        .unwrap();
        let sites = EnvironmentalSiteRegister::new(vec![site.clone()]).unwrap();
        let register = EnvironmentalObservationRegister::new(vec![observation()], &sites).unwrap();

        let ndvi_scene = SatelliteScene::new(
            "scene-ndvi-alignment",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_086_400,
            Some(3.0),
            [2.9, 36.7, 3.2, 36.8],
            "https://catalogue.example/items/scene-ndvi-alignment",
        )
        .unwrap();
        let ndvi_evidence = SatelliteSceneEvidence::new(
            ndvi_scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B04",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B08",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
            ],
        )
        .unwrap();
        let ndvi =
            SatelliteNdviProduct::new(&ndvi_evidence, "B04", "B08", 80, 10, 2, -0.2, 0.8, 0.35)
                .unwrap();

        let ndmi_scene = SatelliteScene::new(
            "scene-ndmi-alignment",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_086_400,
            Some(3.0),
            [2.9, 36.7, 3.2, 36.8],
            "https://catalogue.example/items/scene-ndmi-alignment",
        )
        .unwrap();
        let ndmi_evidence = SatelliteSceneEvidence::new(
            ndmi_scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B08",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B11",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
            ],
        )
        .unwrap();
        let ndmi = SatelliteNdmiProduct::new(&ndmi_evidence, "B08", "B11", 80, 10, -0.4, 0.7, 0.25)
            .unwrap();

        let ndvi_matches = register.observations_aligned_with_ndvi(
            &site,
            &ndvi,
            EnvironmentalProvider::NasaPower,
            "relative_humidity",
        );
        let ndmi_matches = register.observations_aligned_with_ndmi(
            &site,
            &ndmi,
            EnvironmentalProvider::NasaPower,
            "relative_humidity",
        );
        assert_eq!(ndvi_matches.len(), 1);
        assert_eq!(ndmi_matches.len(), 1);
        assert_eq!(ndvi_matches[0].unit_code(), "%");
        assert_eq!(ndmi_matches[0].quality(), EnvironmentalQuality::Accepted);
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

    fn site(id: &str) -> EnvironmentalSite {
        EnvironmentalSite::new(
            EnvironmentalLocationId::parse(id).unwrap(),
            format!("Site {id}"),
            36.75,
            3.05,
            Some(120.0),
        )
        .unwrap()
    }

    fn sensor(id: &str, site_id: &str) -> EnvironmentalSensor {
        EnvironmentalSensor::new(
            id,
            EnvironmentalLocationId::parse(site_id).unwrap(),
            "weather-station",
            vec!["air_temperature".to_owned(), "relative_humidity".to_owned()],
            1_800_000_000,
            None,
        )
        .unwrap()
    }

    #[test]
    fn environmental_site_register_preserves_coordinates_and_rejects_unknown_lookup() {
        let sites = EnvironmentalSiteRegister::new(vec![site("site-1")]).unwrap();
        let found = sites
            .site(&EnvironmentalLocationId::parse("site-1").unwrap())
            .unwrap();

        assert_eq!(found.name(), "Site site-1");
        assert_eq!(found.latitude(), 36.75);
        assert_eq!(found.longitude(), 3.05);
        assert_eq!(found.elevation_m(), Some(120.0));
        assert!(matches!(
            sites.site(&EnvironmentalLocationId::parse("missing").unwrap()),
            Err(EnvironmentalContextError::SiteNotFound)
        ));
    }

    #[test]
    fn environmental_site_rejects_coordinates_outside_geographic_bounds() {
        let result = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("site-invalid").unwrap(),
            "Invalid site",
            91.0,
            3.0,
            None,
        );

        assert!(matches!(
            result,
            Err(EnvironmentalContextError::InvalidCoordinates)
        ));
    }

    #[test]
    fn environmental_site_register_rejects_duplicate_site_ids() {
        let result = EnvironmentalSiteRegister::new(vec![site("site-1"), site("site-1")]);

        assert!(matches!(
            result,
            Err(EnvironmentalContextError::DuplicateSite)
        ));
    }

    #[test]
    fn environmental_sensor_register_requires_a_known_site_and_unique_sensor_ids() {
        let sites = EnvironmentalSiteRegister::new(vec![site("site-1")]).unwrap();
        let valid =
            EnvironmentalSensorRegister::new(vec![sensor("sensor-1", "site-1")], &sites).unwrap();
        assert_eq!(valid.sensors().len(), 1);
        assert_eq!(
            valid.sensor("sensor-1").unwrap().site_id().as_str(),
            "site-1"
        );

        let unknown_site =
            EnvironmentalSensorRegister::new(vec![sensor("sensor-2", "site-missing")], &sites);
        assert!(matches!(
            unknown_site,
            Err(EnvironmentalContextError::SiteNotFound)
        ));

        let duplicate = EnvironmentalSensorRegister::new(
            vec![sensor("sensor-1", "site-1"), sensor("sensor-1", "site-1")],
            &sites,
        );
        assert!(matches!(
            duplicate,
            Err(EnvironmentalContextError::DuplicateSensor)
        ));
    }

    #[test]
    fn environmental_sensor_rejects_empty_parameters_and_reversed_lifecycle() {
        let empty_parameters = EnvironmentalSensor::new(
            "sensor-empty",
            EnvironmentalLocationId::parse("site-1").unwrap(),
            "weather-station",
            Vec::new(),
            1_800_000_000,
            None,
        );
        assert!(matches!(
            empty_parameters,
            Err(EnvironmentalContextError::InvalidSensorParameters)
        ));

        let reversed_lifecycle = EnvironmentalSensor::new(
            "sensor-reversed",
            EnvironmentalLocationId::parse("site-1").unwrap(),
            "weather-station",
            vec!["air_temperature".to_owned()],
            1_800_086_400,
            Some(1_800_000_000),
        );
        assert!(matches!(
            reversed_lifecycle,
            Err(EnvironmentalContextError::InvalidSensorLifecycle)
        ));
    }

    fn telemetry(id: &str, sensor_id: &str, parameter: &str) -> EnvironmentalTelemetry {
        EnvironmentalTelemetry::new(id, sensor_id, parameter, 22.4, "celsius", 1_800_086_400)
            .unwrap()
    }

    #[test]
    fn telemetry_register_accepts_only_configured_sensor_parameters() {
        let sites = EnvironmentalSiteRegister::new(vec![site("site-1")]).unwrap();
        let sensors =
            EnvironmentalSensorRegister::new(vec![sensor("sensor-1", "site-1")], &sites).unwrap();
        let valid = EnvironmentalTelemetryRegister::new(
            vec![telemetry("reading-1", "sensor-1", "air_temperature")],
            &sensors,
        )
        .unwrap();
        assert_eq!(valid.readings().len(), 1);
        assert_eq!(valid.reading("reading-1").unwrap().value(), 22.4);

        let invalid_parameter = EnvironmentalTelemetryRegister::new(
            vec![telemetry("reading-2", "sensor-1", "soil_nutrients")],
            &sensors,
        );
        assert!(matches!(
            invalid_parameter,
            Err(EnvironmentalContextError::InvalidTelemetryParameter)
        ));
    }

    #[test]
    fn telemetry_register_rejects_unknown_sensors_and_duplicate_reading_ids() {
        let sites = EnvironmentalSiteRegister::new(vec![site("site-1")]).unwrap();
        let sensors =
            EnvironmentalSensorRegister::new(vec![sensor("sensor-1", "site-1")], &sites).unwrap();

        let unknown_sensor = EnvironmentalTelemetryRegister::new(
            vec![telemetry("reading-1", "sensor-missing", "air_temperature")],
            &sensors,
        );
        assert!(matches!(
            unknown_sensor,
            Err(EnvironmentalContextError::SensorNotFound)
        ));

        let duplicate = EnvironmentalTelemetryRegister::new(
            vec![
                telemetry("reading-1", "sensor-1", "air_temperature"),
                telemetry("reading-1", "sensor-1", "relative_humidity"),
            ],
            &sensors,
        );
        assert!(matches!(
            duplicate,
            Err(EnvironmentalContextError::DuplicateTelemetry)
        ));
    }

    #[test]
    fn telemetry_rejects_invalid_values_units_and_sensor_lifecycle_times() {
        let invalid_value = EnvironmentalTelemetry::new(
            "reading-nan",
            "sensor-1",
            "air_temperature",
            f64::INFINITY,
            "celsius",
            1_800_086_400,
        );
        assert!(matches!(
            invalid_value,
            Err(EnvironmentalContextError::InvalidTelemetryValue)
        ));

        let invalid_unit = EnvironmentalTelemetry::new(
            "reading-unit",
            "sensor-1",
            "air_temperature",
            22.4,
            " ",
            1_800_086_400,
        );
        assert!(matches!(
            invalid_unit,
            Err(EnvironmentalContextError::InvalidTelemetryUnit)
        ));

        let sites = EnvironmentalSiteRegister::new(vec![site("site-1")]).unwrap();
        let retired_sensor = EnvironmentalSensorRegister::new(
            vec![EnvironmentalSensor::new(
                "sensor-retired",
                EnvironmentalLocationId::parse("site-1").unwrap(),
                "weather-station",
                vec!["air_temperature".to_owned()],
                1_800_000_000,
                Some(1_800_050_000),
            )
            .unwrap()],
            &sites,
        )
        .unwrap();
        let after_retirement = EnvironmentalTelemetryRegister::new(
            vec![telemetry(
                "reading-late",
                "sensor-retired",
                "air_temperature",
            )],
            &retired_sensor,
        );
        assert!(matches!(
            after_retirement,
            Err(EnvironmentalContextError::InvalidTelemetryTime)
        ));
    }

    #[test]
    fn environmental_observation_register_preserves_provider_evidence_and_rejects_unknown_sites() {
        let sites = EnvironmentalSiteRegister::new(vec![site("location-field-1")]).unwrap();
        let evidence = observation();

        let register =
            EnvironmentalObservationRegister::new(vec![evidence.clone()], &sites).unwrap();

        assert_eq!(register.observations().len(), 1);
        let stored = &register.observations()[0];
        assert_eq!(stored.id(), evidence.id());
        assert_eq!(stored.provider(), EnvironmentalProvider::NasaPower);
        assert_eq!(stored.dataset(), "POWER");
        assert_eq!(stored.parameter_code(), "relative_humidity");
        assert_eq!(stored.value(), 62.5);
        assert_eq!(stored.unit_code(), "%");
        assert_eq!(stored.observed_from(), 1_800_000_000);
        assert_eq!(stored.observed_until(), 1_800_086_400);
        assert_eq!(stored.retrieved_at(), 1_800_100_000);
        assert_eq!(stored.spatial_resolution_m(), Some(55_000.0));
        assert_eq!(stored.quality(), EnvironmentalQuality::Accepted);
        assert_eq!(stored.source_url(), evidence.source_url());

        let missing_site = EnvironmentalSiteRegister::default();
        assert!(matches!(
            EnvironmentalObservationRegister::new(vec![evidence], &missing_site),
            Err(EnvironmentalContextError::SiteNotFound)
        ));
    }

    #[test]
    fn environmental_observation_register_rejects_duplicate_ids_and_batch_append_is_atomic() {
        let sites = EnvironmentalSiteRegister::new(vec![site("location-field-1")]).unwrap();
        let first = observation();
        let register = EnvironmentalObservationRegister::new(vec![first.clone()], &sites).unwrap();

        assert!(matches!(
            EnvironmentalObservationRegister::new(vec![first.clone(), first.clone()], &sites),
            Err(EnvironmentalContextError::DuplicateObservation)
        ));
        assert!(matches!(
            register.append_batch(vec![first], &sites),
            Err(EnvironmentalContextError::DuplicateObservation)
        ));
        assert_eq!(register.observations().len(), 1);
    }
}

#[cfg(test)]
mod source_metadata_tests {
    use super::*;

    #[test]
    fn external_observation_retains_opaque_provider_metadata() {
        let record = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("metadata-observation").unwrap(),
            EnvironmentalLocationId::parse("metadata-field").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "air_temperature_mean",
            18.5,
            "degC",
            1_704_067_200,
            1_704_153_600,
            1_704_240_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily/point",
        )
        .unwrap()
        .with_source_metadata_json(r#"{"source_parameter":"T2M"}"#)
        .unwrap();

        assert_eq!(
            record.source_metadata_json(),
            Some(r#"{"source_parameter":"T2M"}"#)
        );
    }

    #[test]
    fn external_observation_preserves_json_whitespace_in_provider_metadata() {
        let metadata = "{\n  \"source_parameter\": \"T2M\",\n  \"units\": \"degC\"\n}";
        let record = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("metadata-formatted").unwrap(),
            EnvironmentalLocationId::parse("metadata-field").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "air_temperature_mean",
            18.5,
            "degC",
            1_704_067_200,
            1_704_153_600,
            1_704_240_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily/point",
        )
        .unwrap()
        .with_source_metadata_json(metadata)
        .unwrap();

        assert_eq!(record.source_metadata_json(), Some(metadata));
    }

    #[test]
    fn external_observation_rejects_non_json_control_characters_in_provider_metadata() {
        let record = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("metadata-control").unwrap(),
            EnvironmentalLocationId::parse("metadata-field").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "air_temperature_mean",
            18.5,
            "degC",
            1_704_067_200,
            1_704_153_600,
            1_704_240_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily/point",
        )
        .unwrap();

        assert_eq!(
            record.with_source_metadata_json("{\"source\":\"POWER\",\"value\":\"bad\u{0000}\"}"),
            Err(EnvironmentalContextError::InvalidProvenance)
        );
    }

    #[test]
    fn external_observation_rejects_blank_provider_metadata() {
        let record = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("metadata-blank").unwrap(),
            EnvironmentalLocationId::parse("metadata-field").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "air_temperature_mean",
            18.5,
            "degC",
            1_704_067_200,
            1_704_153_600,
            1_704_240_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily/point",
        )
        .unwrap();

        assert_eq!(
            record.with_source_metadata_json("  ").unwrap_err(),
            EnvironmentalContextError::InvalidProvenance
        );
    }
}

#[cfg(test)]
mod observation_upsert_tests {
    use super::*;

    fn sites() -> EnvironmentalSiteRegister {
        EnvironmentalSiteRegister::new(vec![EnvironmentalSite::new(
            EnvironmentalLocationId::parse("upsert-field").unwrap(),
            "Upsert Field",
            36.75,
            3.05,
            None,
        )
        .unwrap()])
        .unwrap()
    }

    fn observation(id: &str, value: f64) -> ExternalEnvironmentalObservation {
        ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse(id).unwrap(),
            EnvironmentalLocationId::parse("upsert-field").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "T2M",
            value,
            "C",
            1_000,
            1_500,
            1_700,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap()
    }

    #[test]
    fn upsert_replaces_matching_provider_ids_and_appends_new_observations() {
        let sites = sites();
        let current =
            EnvironmentalObservationRegister::new(vec![observation("power-1", 20.0)], &sites)
                .unwrap();

        let updated = current
            .upsert_batch(
                vec![observation("power-1", 24.0), observation("power-2", 25.0)],
                &sites,
            )
            .unwrap();

        assert_eq!(updated.observations().len(), 2);
        assert_eq!(
            updated
                .observation(&EnvironmentalObservationId::parse("power-1").unwrap())
                .unwrap()
                .value(),
            24.0
        );
        assert_eq!(current.observations()[0].value(), 20.0);
    }

    #[test]
    fn upsert_rejects_duplicate_ids_inside_incoming_batch_without_mutating_current() {
        let sites = sites();
        let current =
            EnvironmentalObservationRegister::new(vec![observation("power-1", 20.0)], &sites)
                .unwrap();

        assert_eq!(
            current.upsert_batch(
                vec![observation("power-2", 24.0), observation("power-2", 25.0)],
                &sites,
            ),
            Err(EnvironmentalContextError::DuplicateObservation)
        );
        assert_eq!(current.observations().len(), 1);
        assert_eq!(current.observations()[0].value(), 20.0);
    }
}

#[cfg(test)]
mod device_upsert_tests {
    use super::*;

    fn sites() -> EnvironmentalSiteRegister {
        EnvironmentalSiteRegister::new(vec![EnvironmentalSite::new(
            EnvironmentalLocationId::parse("device-site").unwrap(),
            "Device Site",
            36.75,
            3.05,
            None,
        )
        .unwrap()])
        .unwrap()
    }

    fn sensor(id: &str, sensor_type: &str) -> EnvironmentalSensor {
        EnvironmentalSensor::new(
            id,
            EnvironmentalLocationId::parse("device-site").unwrap(),
            sensor_type,
            vec!["air_temperature".to_owned()],
            1_000,
            None,
        )
        .unwrap()
    }

    fn telemetry(id: &str, value: f64) -> EnvironmentalTelemetry {
        EnvironmentalTelemetry::new(id, "device-sensor", "air_temperature", value, "degC", 1_500)
            .unwrap()
    }

    #[test]
    fn sensor_upsert_replaces_matching_id_and_appends_new_sensors_without_mutating_source() {
        let sites = sites();
        let current =
            EnvironmentalSensorRegister::new(vec![sensor("device-sensor", "station-v1")], &sites)
                .unwrap();
        let updated = current
            .upsert_batch(
                vec![
                    sensor("device-sensor", "station-v2"),
                    sensor("device-sensor-2", "soil-probe"),
                ],
                &sites,
            )
            .unwrap();

        assert_eq!(updated.sensors().len(), 2);
        assert_eq!(
            updated.sensor("device-sensor").unwrap().sensor_type(),
            "station-v2"
        );
        assert_eq!(
            current.sensor("device-sensor").unwrap().sensor_type(),
            "station-v1"
        );
    }

    #[test]
    fn sensor_upsert_rejects_duplicate_incoming_ids_atomically() {
        let sites = sites();
        let current =
            EnvironmentalSensorRegister::new(vec![sensor("device-sensor", "station-v1")], &sites)
                .unwrap();
        let result = current.upsert_batch(
            vec![
                sensor("new-sensor", "station"),
                sensor("new-sensor", "station"),
            ],
            &sites,
        );
        assert_eq!(result, Err(EnvironmentalContextError::DuplicateSensor));
        assert_eq!(current.sensors().len(), 1);
    }

    #[test]
    fn telemetry_upsert_revises_value_and_appends_new_reading_atomically() {
        let sites = sites();
        let sensors =
            EnvironmentalSensorRegister::new(vec![sensor("device-sensor", "station")], &sites)
                .unwrap();
        let current =
            EnvironmentalTelemetryRegister::new(vec![telemetry("reading-1", 18.0)], &sensors)
                .unwrap();
        let updated = current
            .upsert_batch(
                vec![telemetry("reading-1", 19.5), telemetry("reading-2", 20.0)],
                &sensors,
            )
            .unwrap();

        assert_eq!(updated.readings().len(), 2);
        assert_eq!(updated.reading("reading-1").unwrap().value(), 19.5);
        assert_eq!(current.reading("reading-1").unwrap().value(), 18.0);
    }

    #[test]
    fn telemetry_upsert_rejects_invalid_sensor_or_duplicate_incoming_ids() {
        let sites = sites();
        let sensors =
            EnvironmentalSensorRegister::new(vec![sensor("device-sensor", "station")], &sites)
                .unwrap();
        let current =
            EnvironmentalTelemetryRegister::new(vec![telemetry("reading-1", 18.0)], &sensors)
                .unwrap();

        let duplicate = current.upsert_batch(
            vec![telemetry("reading-2", 19.0), telemetry("reading-2", 20.0)],
            &sensors,
        );
        assert_eq!(
            duplicate,
            Err(EnvironmentalContextError::DuplicateTelemetry)
        );

        let invalid = EnvironmentalTelemetry::new(
            "reading-3",
            "missing-sensor",
            "air_temperature",
            21.0,
            "degC",
            1_500,
        )
        .unwrap();
        assert_eq!(
            current.upsert_batch(vec![invalid], &sensors),
            Err(EnvironmentalContextError::SensorNotFound)
        );
        assert_eq!(current.readings().len(), 1);
    }
}

#[cfg(test)]
mod sensor_lifecycle_revision_tests {
    use super::*;

    fn sites() -> EnvironmentalSiteRegister {
        EnvironmentalSiteRegister::new(vec![EnvironmentalSite::new(
            EnvironmentalLocationId::parse("lifecycle-site").unwrap(),
            "Lifecycle Site",
            36.75,
            3.05,
            None,
        )
        .unwrap()])
        .unwrap()
    }

    fn sensor(retired_at: Option<i64>) -> EnvironmentalSensor {
        EnvironmentalSensor::new(
            "lifecycle-sensor",
            EnvironmentalLocationId::parse("lifecycle-site").unwrap(),
            "weather-station",
            vec!["air_temperature".to_owned()],
            1_000,
            retired_at,
        )
        .unwrap()
    }

    fn reading(id: &str, observed_at: i64) -> EnvironmentalTelemetry {
        EnvironmentalTelemetry::new(
            id,
            "lifecycle-sensor",
            "air_temperature",
            21.0,
            "degC",
            observed_at,
        )
        .unwrap()
    }

    #[test]
    fn retirement_preserves_historical_readings_and_allows_reading_at_retirement_time() {
        let sites = sites();
        let active = EnvironmentalSensorRegister::new(vec![sensor(None)], &sites).unwrap();
        let history = EnvironmentalTelemetryRegister::new(
            vec![
                reading("before-retirement", 1_400),
                reading("at-retirement", 1_500),
            ],
            &active,
        )
        .unwrap();

        let retired = active
            .upsert_batch(vec![sensor(Some(1_500))], &sites)
            .unwrap();
        let retained = history.upsert_batch(Vec::new(), &retired).unwrap();

        assert_eq!(retained.readings().len(), 2);
        assert_eq!(
            retained.reading("before-retirement").unwrap().observed_at(),
            1_400
        );
        assert_eq!(
            retained.reading("at-retirement").unwrap().observed_at(),
            1_500
        );
    }

    #[test]
    fn retirement_revision_before_existing_reading_is_rejected_without_mutating_source() {
        let sites = sites();
        let active = EnvironmentalSensorRegister::new(vec![sensor(None)], &sites).unwrap();
        let history = EnvironmentalTelemetryRegister::new(
            vec![reading("historical-reading", 1_400)],
            &active,
        )
        .unwrap();

        let retired = active
            .upsert_batch(vec![sensor(Some(1_300))], &sites)
            .unwrap();
        let result = history.upsert_batch(Vec::new(), &retired);

        assert_eq!(result, Err(EnvironmentalContextError::InvalidTelemetryTime));
        assert_eq!(
            active.sensor("lifecycle-sensor").unwrap().retired_at(),
            None
        );
        assert_eq!(history.readings().len(), 1);
    }

    #[test]
    fn telemetry_after_retirement_is_rejected_while_existing_history_remains_valid() {
        let sites = sites();
        let active = EnvironmentalSensorRegister::new(vec![sensor(Some(1_500))], &sites).unwrap();
        let history = EnvironmentalTelemetryRegister::new(
            vec![reading("historical-reading", 1_400)],
            &active,
        )
        .unwrap();

        let after_retirement = history.upsert_batch(vec![reading("late-reading", 1_501)], &active);
        assert_eq!(
            after_retirement,
            Err(EnvironmentalContextError::InvalidTelemetryTime)
        );
        assert_eq!(history.readings().len(), 1);
    }
}

#[cfg(test)]
mod satellite_environmental_coverage_series_tests {
    use super::*;

    fn site() -> EnvironmentalSite {
        EnvironmentalSite::new(
            EnvironmentalLocationId::parse("coverage-site").unwrap(),
            "Coverage site",
            36.75,
            3.05,
            None,
        )
        .unwrap()
    }

    fn observation(quality: EnvironmentalQuality, id: &str) -> ExternalEnvironmentalObservation {
        ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse(id).unwrap(),
            EnvironmentalLocationId::parse("coverage-site").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "PRECTOTCORR",
            4.2,
            "mm",
            1_700_086_400,
            1_700_086_400,
            1_700_100_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            quality,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap()
    }

    fn ndvi(id: &str, acquired_at: i64) -> SatelliteNdviProduct {
        let scene = SatelliteScene::new(
            id,
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            acquired_at,
            Some(2.0),
            [3.0, 36.7, 3.1, 36.8],
            format!("https://catalogue.example/items/{id}"),
        )
        .unwrap();
        let evidence = SatelliteSceneEvidence::new(
            scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B04",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B08",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
            ],
        )
        .unwrap();
        SatelliteNdviProduct::new(&evidence, "B04", "B08", 80, 10, 0, -0.2, 0.8, 0.42).unwrap()
    }

    #[test]
    fn ndvi_pairs_require_one_accepted_spatially_and_temporally_aligned_record() {
        let site = site();
        let sites = EnvironmentalSiteRegister::new(vec![site.clone()]).unwrap();
        let register = EnvironmentalObservationRegister::new(
            vec![
                observation(EnvironmentalQuality::Accepted, "accepted-rain"),
                observation(EnvironmentalQuality::Suspect, "suspect-rain"),
            ],
            &sites,
        )
        .unwrap();

        let pairs = register.ndvi_environmental_pairs(
            &site,
            &[
                ndvi("matched-scene", 1_700_086_400),
                ndvi("gap-scene", 1_700_000_000),
            ],
            EnvironmentalProvider::NasaPower,
            "PRECTOTCORR",
        );

        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].scene_id(), "matched-scene");
        assert_eq!(pairs[0].index_code(), "NDVI");
        assert_eq!(pairs[0].observation_id(), "accepted-rain");
        assert_eq!(pairs[0].environmental_value(), 4.2);
        assert_eq!(pairs[0].environmental_unit(), "mm");
    }

    #[test]
    fn ndvi_pairs_reject_ambiguous_accepted_matches() {
        let site = site();
        let sites = EnvironmentalSiteRegister::new(vec![site.clone()]).unwrap();
        let register = EnvironmentalObservationRegister::new(
            vec![
                observation(EnvironmentalQuality::Accepted, "accepted-rain-a"),
                observation(EnvironmentalQuality::Accepted, "accepted-rain-b"),
            ],
            &sites,
        )
        .unwrap();

        let pairs = register.ndvi_environmental_pairs(
            &site,
            &[ndvi("ambiguous-scene", 1_700_086_400)],
            EnvironmentalProvider::NasaPower,
            "PRECTOTCORR",
        );
        assert!(pairs.is_empty());
    }

    fn pair(index_mean: f64, environmental_value: f64, unit: &str) -> SatelliteEnvironmentalPair {
        SatelliteEnvironmentalPair {
            scene_id: format!("scene-{index_mean}"),
            acquired_at: index_mean as i64,
            index_code: "NDVI",
            index_mean,
            observation_id: format!("obs-{index_mean}"),
            environmental_value,
            environmental_unit: unit.to_owned(),
        }
    }

    #[test]
    fn correlation_reports_strong_positive_association_with_sample_metadata() {
        let pairs = vec![
            pair(0.1, 1.0, "mm"),
            pair(0.2, 2.0, "mm"),
            pair(0.3, 3.0, "mm"),
            pair(0.4, 4.0, "mm"),
        ];
        let result = summarize_satellite_environmental_correlation(&pairs, 3).unwrap();
        assert_eq!(result.sample_count(), 4);
        assert_eq!(result.environmental_unit(), "mm");
        assert!((result.pearson_r() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn correlation_rejects_mixed_units_insufficient_samples_and_constant_axes() {
        assert_eq!(
            summarize_satellite_environmental_correlation(
                &[pair(0.1, 1.0, "mm"), pair(0.2, 2.0, "%")],
                2
            ),
            Err(SatelliteEnvironmentalCorrelationError::InsufficientSamples)
        );
        let mixed = vec![
            pair(0.1, 1.0, "mm"),
            pair(0.2, 2.0, "mm"),
            pair(0.3, 3.0, "%"),
        ];
        assert_eq!(
            summarize_satellite_environmental_correlation(&mixed, 3),
            Err(SatelliteEnvironmentalCorrelationError::InconsistentUnits)
        );
        let constant = vec![
            pair(0.2, 1.0, "mm"),
            pair(0.2, 2.0, "mm"),
            pair(0.2, 3.0, "mm"),
        ];
        assert_eq!(
            summarize_satellite_environmental_correlation(&constant, 3),
            Err(SatelliteEnvironmentalCorrelationError::ConstantSeries)
        );
    }

    #[test]
    fn correlation_rejects_mixed_satellite_indices() {
        let mut mixed = vec![
            pair(0.1, 1.0, "mm"),
            pair(0.2, 2.0, "mm"),
            pair(0.3, 3.0, "mm"),
        ];
        mixed[2].index_code = "NDMI";
        assert_eq!(
            summarize_satellite_environmental_correlation(&mixed, 3),
            Err(SatelliteEnvironmentalCorrelationError::InconsistentIndices)
        );
    }

    #[test]
    fn correlation_rejects_duplicate_scene_acquisitions() {
        let mut repeated = vec![
            pair(0.1, 1.0, "mm"),
            pair(0.2, 2.0, "mm"),
            pair(0.3, 3.0, "mm"),
        ];
        repeated[2].scene_id = repeated[0].scene_id.clone();
        assert_eq!(
            summarize_satellite_environmental_correlation(&repeated, 3),
            Err(SatelliteEnvironmentalCorrelationError::DuplicateScene)
        );
    }

    #[test]
    fn coverage_series_preserves_gaps_and_separates_quality_counts() {
        let site = site();
        let sites = EnvironmentalSiteRegister::new(vec![site.clone()]).unwrap();
        let register = EnvironmentalObservationRegister::new(
            vec![
                observation(EnvironmentalQuality::Accepted, "accepted-rain"),
                observation(EnvironmentalQuality::Suspect, "suspect-rain"),
            ],
            &sites,
        )
        .unwrap();

        let series = register.ndvi_environmental_coverage_series(
            &site,
            &[
                ndvi("later-scene", 1_700_086_400),
                ndvi("earlier-scene", 1_700_000_000),
            ],
            EnvironmentalProvider::NasaPower,
            "PRECTOTCORR",
        );

        assert_eq!(series.len(), 2);
        assert_eq!(series[0].scene_id(), "earlier-scene");
        assert_eq!(series[0].observation_count(), 0);
        assert_eq!(series[1].scene_id(), "later-scene");
        assert_eq!(series[1].index_code(), "NDVI");
        assert_eq!(series[1].index_mean(), 0.42);
        assert_eq!(series[1].observation_count(), 2);
        assert_eq!(series[1].accepted_count(), 1);
        assert_eq!(series[1].suspect_count(), 1);
        assert_eq!(series[1].no_data_count(), 0);
        assert_eq!(series[1].cloud_contaminated_count(), 0);
    }
}

#[cfg(test)]
mod environmental_identifier_validation_tests {
    use super::*;

    #[test]
    fn environmental_identifiers_reject_control_characters() {
        assert_eq!(
            EnvironmentalObservationId::parse("observation\nforged"),
            Err(EnvironmentalContextError::InvalidIdentifier)
        );
        assert_eq!(
            EnvironmentalLocationId::parse("site\u{007f}forged"),
            Err(EnvironmentalContextError::InvalidIdentifier)
        );
        assert_eq!(
            EnvironmentalSensorId::parse("sensor\u{001b}forged"),
            Err(EnvironmentalContextError::InvalidIdentifier)
        );
        assert_eq!(
            EnvironmentalTelemetryId::parse("reading\rforged"),
            Err(EnvironmentalContextError::InvalidIdentifier)
        );
    }
}
