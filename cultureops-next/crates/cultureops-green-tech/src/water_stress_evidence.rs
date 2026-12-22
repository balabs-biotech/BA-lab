//! Time-aware correlation of root-zone, in-situ and canopy-moisture evidence.

use crate::{
    compare_ndmi_products, NasaPowerRootZoneStressSeries, SatelliteNdmiProduct,
    SoilWaterStressAssessment, SoilWaterStressLevel,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WaterEvidenceFreshness {
    Current,
    Stale,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WaterEvidenceAgreement {
    Consistent,
    Divergent,
    Insufficient,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoilSensorEvidence {
    observed_at: i64,
    water_content_m3_m3: f64,
}

impl SoilSensorEvidence {
    pub fn new(observed_at: i64, water_content_m3_m3: f64) -> Result<Self, WaterEvidenceError> {
        if !water_content_m3_m3.is_finite() || !(0.0..=1.0).contains(&water_content_m3_m3) {
            return Err(WaterEvidenceError::InvalidSensorValue);
        }
        Ok(Self {
            observed_at,
            water_content_m3_m3,
        })
    }
    pub fn observed_at(&self) -> i64 {
        self.observed_at
    }
    pub fn water_content_m3_m3(&self) -> f64 {
        self.water_content_m3_m3
    }
}

#[cfg(test)]
mod sensor_series_contract_tests {
    use super::*;
    #[test]
    fn sensor_series_selects_latest_observation_not_after_reference_time() {
        let series = SoilSensorEvidenceSeries::new(vec![
            SoilSensorEvidence::new(100, 0.21).unwrap(),
            SoilSensorEvidence::new(200, 0.19).unwrap(),
            SoilSensorEvidence::new(300, 0.17).unwrap(),
        ])
        .unwrap();

        assert_eq!(series.latest_at_or_before(250).unwrap().observed_at(), 200);
        assert!((series.change_since_first_m3_m3().unwrap() + 0.04).abs() < 1e-12);
    }

    #[test]
    fn sensor_series_rejects_empty_duplicate_and_out_of_order_observations() {
        assert_eq!(
            SoilSensorEvidenceSeries::new(vec![]),
            Err(WaterEvidenceError::EmptySensorSeries)
        );
        let duplicate = vec![
            SoilSensorEvidence::new(100, 0.2).unwrap(),
            SoilSensorEvidence::new(100, 0.19).unwrap(),
        ];
        assert_eq!(
            SoilSensorEvidenceSeries::new(duplicate),
            Err(WaterEvidenceError::NonChronologicalSensorSeries)
        );
        let out_of_order = vec![
            SoilSensorEvidence::new(200, 0.2).unwrap(),
            SoilSensorEvidence::new(100, 0.19).unwrap(),
        ];
        assert_eq!(
            SoilSensorEvidenceSeries::new(out_of_order),
            Err(WaterEvidenceError::NonChronologicalSensorSeries)
        );
    }
}

/// Ordered in-situ soil-moisture observations from one sensor stream.
#[derive(Clone, Debug, PartialEq)]
pub struct SoilSensorEvidenceSeries {
    observations: Vec<SoilSensorEvidence>,
}

impl SoilSensorEvidenceSeries {
    pub fn new(observations: Vec<SoilSensorEvidence>) -> Result<Self, WaterEvidenceError> {
        if observations.is_empty() {
            return Err(WaterEvidenceError::EmptySensorSeries);
        }
        if observations
            .windows(2)
            .any(|pair| pair[0].observed_at() >= pair[1].observed_at())
        {
            return Err(WaterEvidenceError::NonChronologicalSensorSeries);
        }
        Ok(Self { observations })
    }

    pub fn observations(&self) -> &[SoilSensorEvidence] {
        &self.observations
    }

    /// Returns the newest observation at or before the supplied timestamp.
    pub fn latest_at_or_before(&self, reference_time: i64) -> Option<&SoilSensorEvidence> {
        self.observations
            .iter()
            .rev()
            .find(|observation| observation.observed_at() <= reference_time)
    }

    /// Net volumetric-water-content change from the first to last observation.
    pub fn change_since_first_m3_m3(&self) -> Option<f64> {
        let first = self.observations.first()?;
        let last = self.observations.last()?;
        Some(last.water_content_m3_m3() - first.water_content_m3_m3())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanopyMoistureEvidence {
    acquired_at: i64,
    mean_ndmi: f64,
    mean_delta: Option<f64>,
}

impl CanopyMoistureEvidence {
    pub fn new(
        acquired_at: i64,
        mean_ndmi: f64,
        mean_delta: Option<f64>,
    ) -> Result<Self, WaterEvidenceError> {
        if !mean_ndmi.is_finite()
            || !(-1.0..=1.0).contains(&mean_ndmi)
            || mean_delta.is_some_and(|value| !value.is_finite() || !(-2.0..=2.0).contains(&value))
        {
            return Err(WaterEvidenceError::InvalidSatelliteValue);
        }
        Ok(Self {
            acquired_at,
            mean_ndmi,
            mean_delta,
        })
    }
    pub fn acquired_at(&self) -> i64 {
        self.acquired_at
    }
    pub fn mean_ndmi(&self) -> f64 {
        self.mean_ndmi
    }
    pub fn mean_delta(&self) -> Option<f64> {
        self.mean_delta
    }
}

/// Ordered Sentinel-2 canopy-moisture evidence. Each observation after the
/// first carries its NDMI change from the immediately preceding compatible scene.
#[derive(Clone, Debug, PartialEq)]
pub struct CanopyMoistureEvidenceSeries {
    observations: Vec<CanopyMoistureEvidence>,
}

impl CanopyMoistureEvidenceSeries {
    pub fn from_products(products: &[SatelliteNdmiProduct]) -> Result<Self, WaterEvidenceError> {
        if products.is_empty() {
            return Err(WaterEvidenceError::InvalidSatelliteSeries);
        }
        let mut ordered = products.iter().collect::<Vec<_>>();
        ordered.sort_by(|left, right| {
            left.acquired_at()
                .cmp(&right.acquired_at())
                .then_with(|| left.scene_id().cmp(right.scene_id()))
        });
        if ordered
            .windows(2)
            .any(|pair| pair[0].acquired_at() >= pair[1].acquired_at())
        {
            return Err(WaterEvidenceError::InvalidSatelliteSeries);
        }

        let mut observations = Vec::with_capacity(ordered.len());
        for (index, product) in ordered.iter().enumerate() {
            let mean_delta = if index == 0 {
                None
            } else {
                Some(
                    compare_ndmi_products(ordered[index - 1], product)
                        .map_err(|_| WaterEvidenceError::InvalidSatelliteSeries)?
                        .mean_delta(),
                )
            };
            observations.push(CanopyMoistureEvidence::new(
                product.acquired_at(),
                product.mean(),
                mean_delta,
            )?);
        }
        Ok(Self { observations })
    }

    pub fn observations(&self) -> &[CanopyMoistureEvidence] {
        &self.observations
    }

    /// Returns the newest Sentinel-2 observation not later than the reference time.
    pub fn latest_at_or_before(&self, reference_time: i64) -> Option<&CanopyMoistureEvidence> {
        self.observations
            .iter()
            .rev()
            .find(|observation| observation.acquired_at() <= reference_time)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WaterEvidenceError {
    InvalidSensorValue,
    InvalidSatelliteValue,
    InvalidReferenceTime,
    InvalidFreshnessWindow,
    EmptySensorSeries,
    NonChronologicalSensorSeries,
    InvalidSatelliteSeries,
    InvalidRootZoneDate,
}

/// Correlates independent evidence without treating NDMI as a soil sensor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterStressEvidenceAssessment {
    root_zone_level: SoilWaterStressLevel,
    sensor_observed_at: Option<i64>,
    sensor_water_content_m3_m3: Option<f64>,
    satellite_acquired_at: Option<i64>,
    satellite_mean_ndmi: Option<f64>,
    satellite_mean_delta: Option<f64>,
    sensor_freshness: Option<WaterEvidenceFreshness>,
    satellite_freshness: Option<WaterEvidenceFreshness>,
    sensor_agreement: Option<WaterEvidenceAgreement>,
    satellite_trend: Option<WaterEvidenceAgreement>,
}

impl WaterStressEvidenceAssessment {
    /// Correlates the latest sensor and satellite evidence available at one
    /// reference time. The two source streams retain independent freshness.
    pub fn correlate_evidence_series(
        root_zone: &SoilWaterStressAssessment,
        sensor_series: Option<&SoilSensorEvidenceSeries>,
        satellite_series: Option<&CanopyMoistureEvidenceSeries>,
        reference_time: i64,
        maximum_age_seconds: i64,
        sensor_tolerance_m3_m3: f64,
    ) -> Result<Self, WaterEvidenceError> {
        let sensor = sensor_series.and_then(|series| series.latest_at_or_before(reference_time));
        let satellite =
            satellite_series.and_then(|series| series.latest_at_or_before(reference_time));
        Self::correlate(
            root_zone,
            sensor,
            satellite,
            reference_time,
            maximum_age_seconds,
            sensor_tolerance_m3_m3,
        )
    }

    /// Correlates the latest sensor observation available at the reference time.
    /// Future sensor observations are never selected.
    pub fn correlate_series(
        root_zone: &SoilWaterStressAssessment,
        sensor_series: Option<&SoilSensorEvidenceSeries>,
        satellite: Option<&CanopyMoistureEvidence>,
        reference_time: i64,
        maximum_age_seconds: i64,
        sensor_tolerance_m3_m3: f64,
    ) -> Result<Self, WaterEvidenceError> {
        let sensor = sensor_series.and_then(|series| series.latest_at_or_before(reference_time));
        Self::correlate(
            root_zone,
            sensor,
            satellite,
            reference_time,
            maximum_age_seconds,
            sensor_tolerance_m3_m3,
        )
    }

    pub fn correlate(
        root_zone: &SoilWaterStressAssessment,
        sensor: Option<&SoilSensorEvidence>,
        satellite: Option<&CanopyMoistureEvidence>,
        reference_time: i64,
        maximum_age_seconds: i64,
        sensor_tolerance_m3_m3: f64,
    ) -> Result<Self, WaterEvidenceError> {
        if reference_time < 0 {
            return Err(WaterEvidenceError::InvalidReferenceTime);
        }
        if maximum_age_seconds < 0
            || !sensor_tolerance_m3_m3.is_finite()
            || sensor_tolerance_m3_m3 < 0.0
        {
            return Err(WaterEvidenceError::InvalidFreshnessWindow);
        }
        let sensor_freshness =
            sensor.map(|value| freshness(reference_time, value.observed_at, maximum_age_seconds));
        let sensor_agreement = sensor.zip(sensor_freshness).map(|(value, fresh)| {
            if fresh == WaterEvidenceFreshness::Stale {
                return WaterEvidenceAgreement::Insufficient;
            }
            let modelled = root_zone.current_water_content_m3_m3();
            if (modelled - value.water_content_m3_m3()).abs() <= sensor_tolerance_m3_m3 {
                WaterEvidenceAgreement::Consistent
            } else {
                WaterEvidenceAgreement::Divergent
            }
        });
        let satellite_freshness = satellite
            .map(|value| freshness(reference_time, value.acquired_at, maximum_age_seconds));
        let satellite_trend = satellite.zip(satellite_freshness).map(|(value, fresh)| {
            match (fresh, value.mean_delta) {
                (WaterEvidenceFreshness::Current, Some(delta))
                    if (delta < 0.0 && root_zone.level() != SoilWaterStressLevel::NoStress)
                        || (delta > 0.0 && root_zone.level() == SoilWaterStressLevel::NoStress) =>
                {
                    WaterEvidenceAgreement::Consistent
                }
                (WaterEvidenceFreshness::Current, Some(_)) => WaterEvidenceAgreement::Divergent,
                _ => WaterEvidenceAgreement::Insufficient,
            }
        });
        Ok(Self {
            root_zone_level: root_zone.level(),
            sensor_observed_at: sensor.map(SoilSensorEvidence::observed_at),
            sensor_water_content_m3_m3: sensor.map(SoilSensorEvidence::water_content_m3_m3),
            satellite_acquired_at: satellite.map(CanopyMoistureEvidence::acquired_at),
            satellite_mean_ndmi: satellite.map(CanopyMoistureEvidence::mean_ndmi),
            satellite_mean_delta: satellite.and_then(CanopyMoistureEvidence::mean_delta),
            sensor_freshness,
            satellite_freshness,
            sensor_agreement,
            satellite_trend,
        })
    }
    pub fn root_zone_level(&self) -> SoilWaterStressLevel {
        self.root_zone_level
    }
    pub fn sensor_observed_at(&self) -> Option<i64> {
        self.sensor_observed_at
    }
    pub fn sensor_water_content_m3_m3(&self) -> Option<f64> {
        self.sensor_water_content_m3_m3
    }
    pub fn satellite_acquired_at(&self) -> Option<i64> {
        self.satellite_acquired_at
    }
    pub fn satellite_mean_ndmi(&self) -> Option<f64> {
        self.satellite_mean_ndmi
    }
    pub fn satellite_mean_delta(&self) -> Option<f64> {
        self.satellite_mean_delta
    }
    pub fn sensor_freshness(&self) -> Option<WaterEvidenceFreshness> {
        self.sensor_freshness
    }
    pub fn satellite_freshness(&self) -> Option<WaterEvidenceFreshness> {
        self.satellite_freshness
    }
    pub fn sensor_agreement(&self) -> Option<WaterEvidenceAgreement> {
        self.sensor_agreement
    }
    pub fn satellite_trend(&self) -> Option<WaterEvidenceAgreement> {
        self.satellite_trend
    }
}

/// One daily root-zone assessment enriched with the latest independently dated
/// sensor and canopy evidence available by the end of that UTC day.
#[derive(Clone, Debug, PartialEq)]
pub struct DailyWaterStressEvidence {
    date: String,
    reference_time: i64,
    root_zone: SoilWaterStressAssessment,
    evidence: WaterStressEvidenceAssessment,
}
impl DailyWaterStressEvidence {
    pub fn date(&self) -> &str {
        &self.date
    }
    pub fn reference_time(&self) -> i64 {
        self.reference_time
    }
    pub fn root_zone(&self) -> &SoilWaterStressAssessment {
        &self.root_zone
    }
    pub fn evidence(&self) -> &WaterStressEvidenceAssessment {
        &self.evidence
    }
}

/// Daily join of modelled root-zone stress and independent in-situ / Sentinel-2
/// evidence. Missing streams remain absent, never zero-filled.
#[derive(Clone, Debug, PartialEq)]
pub struct WaterStressEvidenceTimeline {
    days: Vec<DailyWaterStressEvidence>,
}
impl WaterStressEvidenceTimeline {
    pub fn from_root_zone_series(
        root_zone: &NasaPowerRootZoneStressSeries,
        sensors: Option<&SoilSensorEvidenceSeries>,
        canopy: Option<&CanopyMoistureEvidenceSeries>,
        maximum_age_seconds: i64,
        sensor_tolerance_m3_m3: f64,
    ) -> Result<Self, WaterEvidenceError> {
        let mut days = Vec::with_capacity(root_zone.day_count());
        for dated in root_zone.assessments() {
            let reference_time = utc_day_end(dated.date())?;
            let evidence = WaterStressEvidenceAssessment::correlate_evidence_series(
                dated.assessment(),
                sensors,
                canopy,
                reference_time,
                maximum_age_seconds,
                sensor_tolerance_m3_m3,
            )?;
            days.push(DailyWaterStressEvidence {
                date: dated.date().to_owned(),
                reference_time,
                root_zone: *dated.assessment(),
                evidence,
            });
        }
        Ok(Self { days })
    }
    pub fn days(&self) -> &[DailyWaterStressEvidence] {
        &self.days
    }
    pub fn day_count(&self) -> usize {
        self.days.len()
    }
}

fn utc_day_end(date: &str) -> Result<i64, WaterEvidenceError> {
    if date.len() != 8 || !date.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(WaterEvidenceError::InvalidRootZoneDate);
    }
    let year = date[0..4]
        .parse::<i64>()
        .map_err(|_| WaterEvidenceError::InvalidRootZoneDate)?;
    let month = date[4..6]
        .parse::<i64>()
        .map_err(|_| WaterEvidenceError::InvalidRootZoneDate)?;
    let day = date[6..8]
        .parse::<i64>()
        .map_err(|_| WaterEvidenceError::InvalidRootZoneDate)?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return Err(WaterEvidenceError::InvalidRootZoneDate),
    };
    if year == 0 || !(1..=month_days).contains(&day) {
        return Err(WaterEvidenceError::InvalidRootZoneDate);
    }
    let adjusted_year = year - i64::from(month <= 2);
    let era = adjusted_year.div_euclid(400);
    let year_of_era = adjusted_year - era * 400;
    let adjusted_month = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * adjusted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days_since_epoch = era * 146_097 + day_of_era - 719_468;
    days_since_epoch
        .checked_mul(86_400)
        .and_then(|seconds| seconds.checked_add(86_399))
        .ok_or(WaterEvidenceError::InvalidRootZoneDate)
}

fn freshness(
    reference_time: i64,
    observed_at: i64,
    maximum_age_seconds: i64,
) -> WaterEvidenceFreshness {
    if observed_at <= reference_time
        && reference_time.saturating_sub(observed_at) <= maximum_age_seconds
    {
        WaterEvidenceFreshness::Current
    } else {
        WaterEvidenceFreshness::Stale
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteNdmiProduct, SatelliteScene,
        SatelliteSceneEvidence,
    };

    fn satellite_evidence(scene_id: &str, acquired_at: i64) -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            scene_id,
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            acquired_at,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            format!("https://catalogue.example/items/{scene_id}"),
        )
        .unwrap();
        SatelliteSceneEvidence::new(
            scene,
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
        .unwrap()
    }

    fn root_zone() -> SoilWaterStressAssessment {
        SoilWaterStressAssessment::assess(0.30, 0.10, 0.16, 600.0, 0.5).unwrap()
    }

    #[test]
    fn keeps_sensor_and_satellite_evidence_separate_and_marks_freshness() {
        let sensor = SoilSensorEvidence::new(990, 0.16).unwrap();
        let satellite = CanopyMoistureEvidence::new(980, 0.2, Some(-0.1)).unwrap();
        let result = WaterStressEvidenceAssessment::correlate(
            &root_zone(),
            Some(&sensor),
            Some(&satellite),
            1_000,
            100,
            0.05,
        )
        .unwrap();
        assert_eq!(
            result.sensor_freshness(),
            Some(WaterEvidenceFreshness::Current)
        );
        assert_eq!(
            result.satellite_freshness(),
            Some(WaterEvidenceFreshness::Current)
        );
        assert_eq!(
            result.satellite_trend(),
            Some(WaterEvidenceAgreement::Consistent)
        );
        assert_eq!(
            result.root_zone_level(),
            SoilWaterStressLevel::DevelopingStress
        );
    }

    #[test]
    fn correlation_uses_latest_sensor_reading_at_or_before_reference_time() {
        let series = SoilSensorEvidenceSeries::new(vec![
            SoilSensorEvidence::new(900, 0.25).unwrap(),
            SoilSensorEvidence::new(990, 0.16).unwrap(),
            SoilSensorEvidence::new(1_010, 0.30).unwrap(),
        ])
        .unwrap();

        let result = WaterStressEvidenceAssessment::correlate_series(
            &root_zone(),
            Some(&series),
            None,
            1_000,
            100,
            0.01,
        )
        .unwrap();

        assert_eq!(
            result.sensor_freshness(),
            Some(WaterEvidenceFreshness::Current)
        );
        assert_eq!(
            result.sensor_agreement(),
            Some(WaterEvidenceAgreement::Consistent)
        );
    }

    #[test]
    fn correlation_reports_insufficient_when_series_has_no_prior_reading() {
        let series =
            SoilSensorEvidenceSeries::new(vec![SoilSensorEvidence::new(1_010, 0.16).unwrap()])
                .unwrap();

        let result = WaterStressEvidenceAssessment::correlate_series(
            &root_zone(),
            Some(&series),
            None,
            1_000,
            100,
            0.01,
        )
        .unwrap();

        assert_eq!(result.sensor_freshness(), None);
        assert_eq!(result.sensor_agreement(), None);
    }

    #[test]
    fn sentinel_products_form_dated_canopy_series_with_pairwise_ndmi_changes() {
        let first_evidence = satellite_evidence("scene-first", 900);
        let second_evidence = satellite_evidence("scene-second", 990);
        let third_evidence = satellite_evidence("scene-third", 1_010);
        let products = vec![
            SatelliteNdmiProduct::new(&first_evidence, "B08", "B11", 90, 10, -0.2, 0.6, 0.25)
                .unwrap(),
            SatelliteNdmiProduct::new(&second_evidence, "B08", "B11", 90, 10, -0.2, 0.6, 0.15)
                .unwrap(),
            SatelliteNdmiProduct::new(&third_evidence, "B08", "B11", 90, 10, -0.2, 0.6, 0.30)
                .unwrap(),
        ];

        let series = CanopyMoistureEvidenceSeries::from_products(&products).unwrap();
        assert_eq!(series.observations().len(), 3);
        assert_eq!(
            series.latest_at_or_before(1_000).unwrap().acquired_at(),
            990
        );
        assert!(
            (series
                .latest_at_or_before(1_000)
                .unwrap()
                .mean_delta()
                .unwrap()
                + 0.10)
                .abs()
                < 1e-12
        );
        assert!(
            (series
                .latest_at_or_before(1_020)
                .unwrap()
                .mean_delta()
                .unwrap()
                - 0.15)
                .abs()
                < 1e-12
        );
    }

    #[test]
    fn root_zone_assessment_correlates_latest_sensor_and_sentinel_series() {
        let first_evidence = satellite_evidence("scene-first", 900);
        let second_evidence = satellite_evidence("scene-second", 990);
        let products = vec![
            SatelliteNdmiProduct::new(&first_evidence, "B08", "B11", 90, 10, -0.2, 0.6, 0.25)
                .unwrap(),
            SatelliteNdmiProduct::new(&second_evidence, "B08", "B11", 90, 10, -0.2, 0.6, 0.15)
                .unwrap(),
        ];
        let satellite_series = CanopyMoistureEvidenceSeries::from_products(&products).unwrap();
        let sensor_series = SoilSensorEvidenceSeries::new(vec![
            SoilSensorEvidence::new(900, 0.25).unwrap(),
            SoilSensorEvidence::new(990, 0.16).unwrap(),
            SoilSensorEvidence::new(1_010, 0.30).unwrap(),
        ])
        .unwrap();

        let assessment = WaterStressEvidenceAssessment::correlate_evidence_series(
            &root_zone(),
            Some(&sensor_series),
            Some(&satellite_series),
            1_000,
            100,
            0.01,
        )
        .unwrap();

        assert_eq!(
            assessment.sensor_agreement(),
            Some(WaterEvidenceAgreement::Consistent)
        );
        assert_eq!(
            assessment.satellite_trend(),
            Some(WaterEvidenceAgreement::Consistent)
        );
        assert_eq!(
            assessment.satellite_freshness(),
            Some(WaterEvidenceFreshness::Current)
        );
        assert_eq!(assessment.sensor_observed_at(), Some(990));
        assert_eq!(assessment.sensor_water_content_m3_m3(), Some(0.16));
        assert_eq!(assessment.satellite_acquired_at(), Some(990));
        assert_eq!(assessment.satellite_mean_ndmi(), Some(0.15));
        assert!((assessment.satellite_mean_delta().unwrap() + 0.10).abs() < 1e-12);
    }

    #[test]
    fn sentinel_series_rejects_incompatible_scene_coverage() {
        let first_evidence = satellite_evidence("scene-first", 900);
        let second_scene = SatelliteScene::new(
            "scene-other-area",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            990,
            Some(4.0),
            [-2.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/scene-other-area",
        )
        .unwrap();
        let second_evidence =
            SatelliteSceneEvidence::new(second_scene, first_evidence.assets().to_vec()).unwrap();
        let products = vec![
            SatelliteNdmiProduct::new(&first_evidence, "B08", "B11", 90, 10, -0.2, 0.6, 0.25)
                .unwrap(),
            SatelliteNdmiProduct::new(&second_evidence, "B08", "B11", 90, 10, -0.2, 0.6, 0.15)
                .unwrap(),
        ];

        assert_eq!(
            CanopyMoistureEvidenceSeries::from_products(&products),
            Err(WaterEvidenceError::InvalidSatelliteSeries)
        );
    }

    #[test]
    fn stale_or_missing_sources_do_not_become_zero_values() {
        let sensor = SoilSensorEvidence::new(100, 0.16).unwrap();
        let result = WaterStressEvidenceAssessment::correlate(
            &root_zone(),
            Some(&sensor),
            None,
            1_000,
            60,
            0.05,
        )
        .unwrap();
        assert_eq!(
            result.sensor_freshness(),
            Some(WaterEvidenceFreshness::Stale)
        );
        assert_eq!(
            result.sensor_agreement(),
            Some(WaterEvidenceAgreement::Insufficient)
        );
        assert_eq!(result.satellite_freshness(), None);
    }

    #[test]
    fn canopy_series_sorts_unsorted_sentinel_products_before_computing_deltas() {
        let first_evidence = satellite_evidence("scene-first", 900);
        let second_evidence = satellite_evidence("scene-second", 990);
        let first =
            SatelliteNdmiProduct::new(&first_evidence, "B08", "B11", 90, 10, -0.2, 0.6, 0.25)
                .unwrap();
        let second =
            SatelliteNdmiProduct::new(&second_evidence, "B08", "B11", 90, 10, -0.2, 0.6, 0.15)
                .unwrap();

        let series = CanopyMoistureEvidenceSeries::from_products(&[second, first]).unwrap();

        assert_eq!(series.observations()[0].acquired_at(), 900);
        assert_eq!(series.observations()[1].acquired_at(), 990);
        assert!((series.observations()[1].mean_delta().unwrap() + 0.10).abs() < 1e-12);
    }

    #[test]
    fn canopy_series_rejects_simultaneous_scene_acquisitions() {
        let first_evidence = satellite_evidence("scene-a", 990);
        let second_evidence = satellite_evidence("scene-b", 990);
        let products = vec![
            SatelliteNdmiProduct::new(&first_evidence, "B08", "B11", 90, 10, -0.2, 0.6, 0.25)
                .unwrap(),
            SatelliteNdmiProduct::new(&second_evidence, "B08", "B11", 90, 10, -0.2, 0.6, 0.15)
                .unwrap(),
        ];

        assert_eq!(
            CanopyMoistureEvidenceSeries::from_products(&products),
            Err(WaterEvidenceError::InvalidSatelliteSeries)
        );
    }

    #[test]
    fn rejects_invalid_values_and_future_evidence_is_stale() {
        assert_eq!(
            SoilSensorEvidence::new(10, 1.1),
            Err(WaterEvidenceError::InvalidSensorValue)
        );
        assert!(CanopyMoistureEvidence::new(10, 1.2, None).is_err());
        let satellite = CanopyMoistureEvidence::new(1_001, 0.2, Some(0.1)).unwrap();
        let result = WaterStressEvidenceAssessment::correlate(
            &root_zone(),
            None,
            Some(&satellite),
            1_000,
            60,
            0.05,
        )
        .unwrap();
        assert_eq!(
            result.satellite_freshness(),
            Some(WaterEvidenceFreshness::Stale)
        );
        assert_eq!(
            result.satellite_trend(),
            Some(WaterEvidenceAgreement::Insufficient)
        );
    }
}
