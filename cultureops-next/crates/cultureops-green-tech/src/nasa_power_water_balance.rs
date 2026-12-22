use std::collections::BTreeMap;

use super::{
    MultiDayWaterBalance, NasaPowerDailyValue, SoilWaterBalanceResult, SoilWaterStressAssessment,
    SoilWaterStressError, WaterBalanceDay, WaterBalanceError,
};

/// Field/model inputs that NASA POWER does not provide as precipitation.
#[derive(Clone, Debug, PartialEq)]
pub struct DailyWaterBalanceInputs {
    date: String,
    irrigation_mm: f64,
    runoff_mm: f64,
    deep_drainage_mm: f64,
    potential_evapotranspiration_mm: f64,
}

impl DailyWaterBalanceInputs {
    pub fn new(
        date: impl Into<String>,
        irrigation_mm: f64,
        runoff_mm: f64,
        deep_drainage_mm: f64,
        potential_evapotranspiration_mm: f64,
    ) -> Self {
        Self {
            date: date.into(),
            irrigation_mm,
            runoff_mm,
            deep_drainage_mm,
            potential_evapotranspiration_mm,
        }
    }

    pub fn date(&self) -> &str {
        &self.date
    }

    pub fn irrigation_mm(&self) -> f64 {
        self.irrigation_mm
    }

    pub fn runoff_mm(&self) -> f64 {
        self.runoff_mm
    }

    pub fn deep_drainage_mm(&self) -> f64 {
        self.deep_drainage_mm
    }

    pub fn potential_evapotranspiration_mm(&self) -> f64 {
        self.potential_evapotranspiration_mm
    }
}

/// One dated root-zone stress assessment derived from simulated bucket storage.
#[derive(Clone, Debug, PartialEq)]
pub struct DatedRootZoneStressAssessment {
    date: String,
    assessment: SoilWaterStressAssessment,
}

impl DatedRootZoneStressAssessment {
    pub fn date(&self) -> &str {
        &self.date
    }

    pub fn assessment(&self) -> &SoilWaterStressAssessment {
        &self.assessment
    }
}

/// Chronological root-zone stress series derived from a NASA POWER-driven water
/// balance. Storage is interpreted as plant-available water above wilting point.
#[derive(Clone, Debug, PartialEq)]
pub struct NasaPowerRootZoneStressSeries {
    assessments: Vec<DatedRootZoneStressAssessment>,
}

impl NasaPowerRootZoneStressSeries {
    pub fn assessments(&self) -> &[DatedRootZoneStressAssessment] {
        &self.assessments
    }

    pub fn dates(&self) -> Vec<&str> {
        self.assessments
            .iter()
            .map(DatedRootZoneStressAssessment::date)
            .collect()
    }

    pub fn day_count(&self) -> usize {
        self.assessments.len()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NasaPowerRootZoneStressError {
    InvalidSoilParameters(SoilWaterStressError),
    WaterBalance(WaterBalanceError),
}

/// Date alignment between NASA POWER precipitation and explicit daily field/model
/// inputs. Missing provider values are never zero-filled.
#[derive(Clone, Debug, PartialEq)]
pub struct NasaPowerWaterBalanceSeries {
    dates: Vec<String>,
    days: Vec<WaterBalanceDay>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NasaPowerWaterBalanceError {
    MissingPrecipitation,
    InvalidPrecipitationUnit,
    DuplicateDate,
    MissingDailyForcing,
    UnexpectedDailyForcing,
    InvalidDate,
    InvalidValue,
}

impl NasaPowerWaterBalanceSeries {
    pub fn from_daily_values(
        precipitation_values: &[NasaPowerDailyValue],
        daily_inputs: &[DailyWaterBalanceInputs],
    ) -> Result<Self, NasaPowerWaterBalanceError> {
        let mut precipitation_by_date = BTreeMap::new();
        for value in precipitation_values
            .iter()
            .filter(|value| value.parameter_code() == "PRECTOTCORR")
        {
            if !valid_power_date(value.date()) {
                return Err(NasaPowerWaterBalanceError::InvalidDate);
            }
            if value.unit_code() != "mm/day" {
                return Err(NasaPowerWaterBalanceError::InvalidPrecipitationUnit);
            }
            let amount = value
                .value()
                .ok_or(NasaPowerWaterBalanceError::MissingPrecipitation)?;
            if !amount.is_finite() || amount < 0.0 {
                return Err(NasaPowerWaterBalanceError::InvalidValue);
            }
            if precipitation_by_date
                .insert(value.date().to_owned(), amount)
                .is_some()
            {
                return Err(NasaPowerWaterBalanceError::DuplicateDate);
            }
        }
        if precipitation_by_date.is_empty() {
            return Err(NasaPowerWaterBalanceError::MissingPrecipitation);
        }
        let precipitation_dates = precipitation_by_date.keys().collect::<Vec<_>>();
        for pair in precipitation_dates.windows(2) {
            if next_power_date(pair[0]).as_deref() != Some(pair[1].as_str()) {
                return Err(NasaPowerWaterBalanceError::MissingPrecipitation);
            }
        }

        let mut inputs_by_date = BTreeMap::new();
        for input in daily_inputs {
            if !valid_power_date(input.date()) {
                return Err(NasaPowerWaterBalanceError::InvalidDate);
            }
            let values = [
                input.irrigation_mm,
                input.runoff_mm,
                input.deep_drainage_mm,
                input.potential_evapotranspiration_mm,
            ];
            if values
                .iter()
                .any(|value| !value.is_finite() || *value < 0.0)
            {
                return Err(NasaPowerWaterBalanceError::InvalidValue);
            }
            if inputs_by_date.insert(input.date.clone(), input).is_some() {
                return Err(NasaPowerWaterBalanceError::DuplicateDate);
            }
        }

        let mut dates = Vec::with_capacity(precipitation_by_date.len());
        let mut days = Vec::with_capacity(precipitation_by_date.len());
        for (date, precipitation_mm) in precipitation_by_date {
            let input = inputs_by_date
                .remove(&date)
                .ok_or(NasaPowerWaterBalanceError::MissingDailyForcing)?;
            dates.push(date);
            days.push(WaterBalanceDay::new(
                precipitation_mm,
                input.irrigation_mm,
                input.runoff_mm,
                input.deep_drainage_mm,
                input.potential_evapotranspiration_mm,
            ));
        }
        if !inputs_by_date.is_empty() {
            let first = dates.first().expect("precipitation series is non-empty");
            let last = dates.last().expect("precipitation series is non-empty");
            if inputs_by_date
                .keys()
                .any(|date| date.as_str() >= first.as_str() && date.as_str() <= last.as_str())
            {
                return Err(NasaPowerWaterBalanceError::MissingPrecipitation);
            }
            return Err(NasaPowerWaterBalanceError::UnexpectedDailyForcing);
        }

        Ok(Self { dates, days })
    }

    pub fn dates(&self) -> &[String] {
        &self.dates
    }

    pub fn day_count(&self) -> usize {
        self.days.len()
    }

    pub fn calculate(
        &self,
        initial_storage_mm: f64,
        storage_capacity_mm: f64,
    ) -> Result<Vec<SoilWaterBalanceResult>, super::WaterBalanceError> {
        MultiDayWaterBalance::new(initial_storage_mm, storage_capacity_mm, self.days.clone())?
            .calculate()
    }

    /// Converts simulated plant-available storage (mm) into root-zone volumetric
    /// water content using the supplied wilting point and effective root depth.
    /// The bucket capacity is fixed to total available water derived from FC/WP.
    pub fn assess_root_zone_stress(
        &self,
        initial_storage_mm: f64,
        field_capacity_m3_m3: f64,
        wilting_point_m3_m3: f64,
        effective_root_depth_mm: f64,
        depletion_fraction_threshold: f64,
    ) -> Result<NasaPowerRootZoneStressSeries, NasaPowerRootZoneStressError> {
        let reference = SoilWaterStressAssessment::assess(
            field_capacity_m3_m3,
            wilting_point_m3_m3,
            field_capacity_m3_m3,
            effective_root_depth_mm,
            depletion_fraction_threshold,
        )
        .map_err(NasaPowerRootZoneStressError::InvalidSoilParameters)?;
        let capacity = reference.total_available_water_mm();
        let water_results = self
            .calculate(initial_storage_mm, capacity)
            .map_err(NasaPowerRootZoneStressError::WaterBalance)?;

        let assessments = self
            .dates
            .iter()
            .zip(water_results)
            .map(|(date, result)| {
                let water_content =
                    wilting_point_m3_m3 + result.soil_water_storage_mm() / effective_root_depth_mm;
                let assessment = SoilWaterStressAssessment::assess(
                    field_capacity_m3_m3,
                    wilting_point_m3_m3,
                    water_content,
                    effective_root_depth_mm,
                    depletion_fraction_threshold,
                )
                .map_err(NasaPowerRootZoneStressError::InvalidSoilParameters)?;
                Ok(DatedRootZoneStressAssessment {
                    date: date.clone(),
                    assessment,
                })
            })
            .collect::<Result<Vec<_>, NasaPowerRootZoneStressError>>()?;

        Ok(NasaPowerRootZoneStressSeries { assessments })
    }
}

fn next_power_date(value: &str) -> Option<String> {
    if !valid_power_date(value) {
        return None;
    }
    let year = value[0..4].parse::<u32>().ok()?;
    let month = value[4..6].parse::<u32>().ok()?;
    let day = value[6..8].parse::<u32>().ok()?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    let (next_year, next_month, next_day) = if day < days_in_month {
        (year, month, day + 1)
    } else if month < 12 {
        (year, month + 1, 1)
    } else {
        (year.checked_add(1)?, 1, 1)
    };
    Some(format!("{next_year:04}{next_month:02}{next_day:02}"))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        NasaPowerCommunity, NasaPowerDailyParameterSeries, NasaPowerDailyPointRequest,
        NasaPowerDailyResponse, NasaPowerParameter,
    };

    fn normalized_precipitation() -> Vec<NasaPowerDailyValue> {
        let request = NasaPowerDailyPointRequest::new(
            36.75,
            3.05,
            "20260101",
            "20260103",
            NasaPowerCommunity::Ag,
            vec![NasaPowerParameter::PrecipitationCorrected],
        )
        .unwrap();
        NasaPowerDailyResponse::new(vec![NasaPowerDailyParameterSeries::new(
            "PRECTOTCORR",
            "mm/day",
            [("20260101", 4.0), ("20260102", 0.0), ("20260103", 8.5)],
        )])
        .normalize(&request)
        .unwrap()
    }

    fn supplements() -> Vec<DailyWaterBalanceInputs> {
        vec![
            DailyWaterBalanceInputs::new("20260101", 2.0, 0.0, 0.0, 5.0),
            DailyWaterBalanceInputs::new("20260102", 0.0, 0.0, 0.0, 5.0),
            DailyWaterBalanceInputs::new("20260103", 0.0, 0.0, 0.0, 5.0),
        ]
    }

    #[test]
    fn nasa_power_precipitation_is_joined_by_date_to_explicit_field_forcing() {
        let series = NasaPowerWaterBalanceSeries::from_daily_values(
            &normalized_precipitation(),
            &supplements(),
        )
        .unwrap();

        assert_eq!(series.day_count(), 3);
        assert_eq!(
            series
                .dates()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            vec!["20260101", "20260102", "20260103"]
        );
        let results = series.calculate(10.0, 100.0).unwrap();
        assert_eq!(results[0].soil_water_storage_mm(), 11.0);
        assert_eq!(results[1].soil_water_storage_mm(), 6.0);
        assert_eq!(results[2].soil_water_storage_mm(), 9.5);
    }

    #[test]
    fn nasa_power_series_produces_dated_root_zone_stress_from_simulated_storage() {
        let series = NasaPowerWaterBalanceSeries::from_daily_values(
            &normalized_precipitation(),
            &supplements(),
        )
        .unwrap();

        let stress = series
            .assess_root_zone_stress(50.0, 0.30, 0.10, 600.0, 0.5)
            .unwrap();

        assert_eq!(stress.day_count(), 3);
        assert_eq!(stress.dates(), vec!["20260101", "20260102", "20260103"]);
        assert!(
            (stress.assessments()[0]
                .assessment()
                .current_water_content_m3_m3()
                - 0.185)
                .abs()
                < 1e-9
        );
        assert!(
            (stress.assessments()[1]
                .assessment()
                .current_water_content_m3_m3()
                - (0.10 + 46.0 / 600.0))
                .abs()
                < 1e-9
        );
        assert_eq!(
            stress.assessments()[0].assessment().level(),
            crate::SoilWaterStressLevel::DevelopingStress
        );
    }

    #[test]
    fn nasa_power_root_zone_stress_rejects_invalid_soil_parameters() {
        let series = NasaPowerWaterBalanceSeries::from_daily_values(
            &normalized_precipitation(),
            &supplements(),
        )
        .unwrap();

        assert!(series
            .assess_root_zone_stress(50.0, 0.10, 0.30, 600.0, 0.5)
            .is_err());
        assert!(series
            .assess_root_zone_stress(121.0, 0.30, 0.10, 600.0, 0.5)
            .is_err());
    }

    #[test]
    fn nasa_power_water_balance_rejects_missing_daily_precipitation() {
        let mut values = normalized_precipitation();
        values.remove(1);
        assert_eq!(
            NasaPowerWaterBalanceSeries::from_daily_values(&values, &supplements()),
            Err(NasaPowerWaterBalanceError::MissingPrecipitation)
        );
    }

    #[test]
    fn nasa_power_water_balance_rejects_gaps_in_the_daily_precipitation_series() {
        let request = NasaPowerDailyPointRequest::new(
            36.75,
            3.05,
            "20260101",
            "20260103",
            NasaPowerCommunity::Ag,
            vec![NasaPowerParameter::PrecipitationCorrected],
        )
        .unwrap();
        let values = NasaPowerDailyResponse::new(vec![NasaPowerDailyParameterSeries::new(
            "PRECTOTCORR",
            "mm/day",
            [("20260101", 4.0), ("20260103", 8.5)],
        )])
        .normalize(&request)
        .unwrap();
        let inputs = vec![
            DailyWaterBalanceInputs::new("20260101", 0.0, 0.0, 0.0, 5.0),
            DailyWaterBalanceInputs::new("20260103", 0.0, 0.0, 0.0, 5.0),
        ];

        assert_eq!(
            NasaPowerWaterBalanceSeries::from_daily_values(&values, &inputs),
            Err(NasaPowerWaterBalanceError::MissingPrecipitation)
        );
    }

    #[test]
    fn nasa_power_water_balance_rejects_missing_or_duplicate_supplement_dates() {
        let values = normalized_precipitation();
        let mut missing = supplements();
        missing.remove(1);
        assert_eq!(
            NasaPowerWaterBalanceSeries::from_daily_values(&values, &missing),
            Err(NasaPowerWaterBalanceError::MissingDailyForcing)
        );

        let mut duplicate = supplements();
        duplicate.push(DailyWaterBalanceInputs::new("20260101", 0.0, 0.0, 0.0, 1.0));
        assert_eq!(
            NasaPowerWaterBalanceSeries::from_daily_values(&values, &duplicate),
            Err(NasaPowerWaterBalanceError::DuplicateDate)
        );
    }

    #[test]
    fn nasa_power_water_balance_rejects_unusable_values_and_wrong_units() {
        let request = NasaPowerDailyPointRequest::new(
            36.75,
            3.05,
            "20260101",
            "20260101",
            NasaPowerCommunity::Ag,
            vec![NasaPowerParameter::PrecipitationCorrected],
        )
        .unwrap();
        let missing = NasaPowerDailyResponse::new(vec![NasaPowerDailyParameterSeries::new(
            "PRECTOTCORR",
            "mm/day",
            [("20260101", -999.0)],
        )])
        .normalize(&request)
        .unwrap();
        assert_eq!(
            NasaPowerWaterBalanceSeries::from_daily_values(
                &missing,
                &[DailyWaterBalanceInputs::new("20260101", 0.0, 0.0, 0.0, 1.0)]
            ),
            Err(NasaPowerWaterBalanceError::MissingPrecipitation)
        );

        let wrong_unit = NasaPowerDailyResponse::new(vec![NasaPowerDailyParameterSeries::new(
            "PRECTOTCORR",
            "inches/day",
            [("20260101", 1.0)],
        )])
        .normalize(&request)
        .unwrap();
        assert_eq!(
            NasaPowerWaterBalanceSeries::from_daily_values(
                &wrong_unit,
                &[DailyWaterBalanceInputs::new("20260101", 0.0, 0.0, 0.0, 1.0)]
            ),
            Err(NasaPowerWaterBalanceError::InvalidPrecipitationUnit)
        );
    }
    #[test]
    fn daily_water_evidence_joins_sensor_stream_without_using_future_or_stale_values_as_current() {
        let root_zone = NasaPowerWaterBalanceSeries::from_daily_values(
            &normalized_precipitation(),
            &supplements(),
        )
        .unwrap()
        .assess_root_zone_stress(50.0, 0.30, 0.10, 600.0, 0.5)
        .unwrap();
        let sensors = crate::SoilSensorEvidenceSeries::new(vec![
            crate::SoilSensorEvidence::new(1_767_268_800, 0.185).unwrap(),
            crate::SoilSensorEvidence::new(1_767_441_600, 0.18).unwrap(),
        ])
        .unwrap();

        let timeline = crate::WaterStressEvidenceTimeline::from_root_zone_series(
            &root_zone,
            Some(&sensors),
            None,
            86_400,
            0.01,
        )
        .unwrap();

        assert_eq!(timeline.day_count(), 3);
        assert_eq!(timeline.days()[0].date(), "20260101");
        assert_eq!(timeline.days()[0].reference_time(), 1_767_311_999);
        assert_eq!(
            timeline.days()[0].evidence().sensor_freshness(),
            Some(crate::WaterEvidenceFreshness::Current)
        );
        assert_eq!(
            timeline.days()[1].evidence().sensor_freshness(),
            Some(crate::WaterEvidenceFreshness::Stale)
        );
        assert_eq!(
            timeline.days()[2].evidence().sensor_freshness(),
            Some(crate::WaterEvidenceFreshness::Current)
        );
        assert_eq!(
            timeline.days()[2].evidence().sensor_agreement(),
            Some(crate::WaterEvidenceAgreement::Consistent)
        );
        assert_eq!(
            timeline.days()[0].evidence().sensor_observed_at(),
            Some(1_767_268_800)
        );
        assert_eq!(
            timeline.days()[1].evidence().sensor_observed_at(),
            Some(1_767_268_800)
        );
        assert_eq!(
            timeline.days()[2].evidence().sensor_observed_at(),
            Some(1_767_441_600)
        );
        assert_eq!(timeline.days()[0].evidence().satellite_acquired_at(), None);
    }
}
