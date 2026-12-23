use std::collections::BTreeMap;

use super::{
    calculate_fao56_reference_evapotranspiration_mm, convert_wind_speed_to_two_metres,
    Fao56DailyWeather, NasaPowerDailyValue, ReferenceEvapotranspirationError,
};

#[derive(Clone, Debug, PartialEq)]
pub struct NasaPowerFao56Day {
    date: String,
    weather: Fao56DailyWeather,
}

impl NasaPowerFao56Day {
    pub fn date(&self) -> &str {
        &self.date
    }

    pub fn weather(&self) -> &Fao56DailyWeather {
        &self.weather
    }

    pub fn reference_et0_mm_day(&self) -> Result<f64, ReferenceEvapotranspirationError> {
        calculate_fao56_reference_evapotranspiration_mm(&self.weather)
    }

    /// Builds crop evapotranspiration demand (ETc = ET0 × Kc) for the
    /// existing water-balance adapter. Kc remains an explicit crop input.
    pub fn to_crop_water_balance_input(
        &self,
        crop_coefficient: f64,
        irrigation_mm: f64,
        runoff_mm: f64,
        deep_drainage_mm: f64,
    ) -> Result<super::DailyWaterBalanceInputs, NasaPowerFao56Error> {
        if !crop_coefficient.is_finite() || crop_coefficient < 0.0 {
            return Err(NasaPowerFao56Error::InvalidCropCoefficient);
        }
        let reference_et0 = self
            .reference_et0_mm_day()
            .map_err(NasaPowerFao56Error::InvalidWeather)?;
        Ok(super::DailyWaterBalanceInputs::new(
            self.date.clone(),
            irrigation_mm,
            runoff_mm,
            deep_drainage_mm,
            reference_et0 * crop_coefficient,
        ))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NasaPowerFao56Series {
    days: Vec<NasaPowerFao56Day>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NasaPowerFao56Error {
    MissingParameter,
    InvalidCropCoefficient,
    InvalidUnit,
    MissingValue,
    DuplicateDate,
    MissingDailyObservation,
    InvalidDate,
    InvalidValue,
    InvalidWeather(ReferenceEvapotranspirationError),
}

impl NasaPowerFao56Series {
    pub fn from_daily_values(
        values: &[NasaPowerDailyValue],
        elevation_m: f64,
        latitude_degrees: f64,
    ) -> Result<Self, NasaPowerFao56Error> {
        let expected = [
            ("T2M", "C"),
            ("T2M_MIN", "C"),
            ("T2M_MAX", "C"),
            ("RH2M", "%"),
            ("WS10M", "m/s"),
            ("WS2M", "m/s"),
            ("ALLSKY_SFC_SW_DWN", "kW-hr/m^2/day"),
        ];
        let mut indexed: BTreeMap<String, BTreeMap<&str, f64>> = BTreeMap::new();

        for value in values {
            let Some((code, unit)) = expected
                .iter()
                .find(|(code, _)| *code == value.parameter_code())
            else {
                continue;
            };
            if value.unit_code() != *unit {
                return Err(NasaPowerFao56Error::InvalidUnit);
            }
            if !valid_date(value.date()) {
                return Err(NasaPowerFao56Error::InvalidDate);
            }
            let number = value.value().ok_or(NasaPowerFao56Error::MissingValue)?;
            if !number.is_finite() || number == -999.0 {
                return Err(NasaPowerFao56Error::MissingValue);
            }
            if indexed
                .entry(value.date().to_owned())
                .or_default()
                .insert(code, number)
                .is_some()
            {
                return Err(NasaPowerFao56Error::DuplicateDate);
            }
        }

        if indexed.is_empty() {
            return Err(NasaPowerFao56Error::MissingParameter);
        }

        let mut days = Vec::with_capacity(indexed.len());
        for (date, parameters) in indexed {
            if expected
                .iter()
                .filter(|(code, _)| *code != "WS10M" && *code != "WS2M")
                .any(|(code, _)| !parameters.contains_key(code))
                || (!parameters.contains_key("WS10M") && !parameters.contains_key("WS2M"))
            {
                return Err(NasaPowerFao56Error::MissingParameter);
            }
            let day_of_year = day_of_year(&date).ok_or(NasaPowerFao56Error::InvalidDate)?;
            let wind_2m = if let Some(wind_2m) = parameters.get("WS2M") {
                *wind_2m
            } else {
                convert_wind_speed_to_two_metres(parameters["WS10M"], 10.0)
                    .map_err(NasaPowerFao56Error::InvalidWeather)?
            };
            let weather = Fao56DailyWeather::new(
                parameters["T2M"],
                parameters["T2M_MIN"],
                parameters["T2M_MAX"],
                parameters["RH2M"],
                wind_2m,
                parameters["ALLSKY_SFC_SW_DWN"] * 3.6,
                elevation_m,
                latitude_degrees,
                day_of_year,
            )
            .map_err(NasaPowerFao56Error::InvalidWeather)?;
            days.push(NasaPowerFao56Day { date, weather });
        }

        let dates = days.iter().map(|day| day.date.as_str()).collect::<Vec<_>>();
        for pair in dates.windows(2) {
            if next_date(pair[0]).as_deref() != Some(pair[1]) {
                return Err(NasaPowerFao56Error::MissingDailyObservation);
            }
        }

        Ok(Self { days })
    }

    pub fn days(&self) -> &[NasaPowerFao56Day] {
        &self.days
    }

    pub fn day_count(&self) -> usize {
        self.days.len()
    }

    pub fn reference_et0_mm_day(&self) -> Result<Vec<f64>, ReferenceEvapotranspirationError> {
        self.days
            .iter()
            .map(NasaPowerFao56Day::reference_et0_mm_day)
            .collect()
    }
}

fn valid_date(value: &str) -> bool {
    day_of_year(value).is_some()
}

fn day_of_year(value: &str) -> Option<u16> {
    if value.len() != 8 || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let year = value[0..4].parse::<u32>().ok()?;
    let month = value[4..6].parse::<u32>().ok()?;
    let day = value[6..8].parse::<u32>().ok()?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if year == 0 || !(1..=12).contains(&month) || day == 0 || day > month_days[(month - 1) as usize]
    {
        return None;
    }
    Some(month_days[..(month - 1) as usize].iter().sum::<u32>() as u16 + day as u16)
}

fn next_date(value: &str) -> Option<String> {
    let year = value[0..4].parse::<u32>().ok()?;
    let month = value[4..6].parse::<u32>().ok()?;
    let day = value[6..8].parse::<u32>().ok()?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let max_day = *month_days.get((month.checked_sub(1)?) as usize)?;
    if day < max_day {
        Some(format!("{year:04}{month:02}{:02}", day + 1))
    } else if month < 12 {
        Some(format!("{year:04}{:02}01", month + 1))
    } else {
        Some(format!("{:04}0101", year.checked_add(1)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        NasaPowerCommunity, NasaPowerDailyParameterSeries, NasaPowerDailyPointRequest,
        NasaPowerDailyResponse, NasaPowerParameter,
    };

    fn normalized() -> Vec<NasaPowerDailyValue> {
        let request = NasaPowerDailyPointRequest::new(
            36.75,
            3.05,
            "20260629",
            "20260701",
            NasaPowerCommunity::Ag,
            vec![
                NasaPowerParameter::TemperatureAt2M,
                NasaPowerParameter::TemperatureMinimumAt2M,
                NasaPowerParameter::TemperatureMaximumAt2M,
                NasaPowerParameter::RelativeHumidityAt2M,
                NasaPowerParameter::WindSpeedAt10M,
                NasaPowerParameter::AllSkySurfaceShortwaveRadiation,
            ],
        )
        .unwrap();
        NasaPowerDailyResponse::new(vec![
            NasaPowerDailyParameterSeries::new(
                "T2M",
                "C",
                [("20260629", 24.0), ("20260630", 25.0), ("20260701", 26.0)],
            ),
            NasaPowerDailyParameterSeries::new(
                "T2M_MIN",
                "C",
                [("20260629", 17.0), ("20260630", 18.0), ("20260701", 19.0)],
            ),
            NasaPowerDailyParameterSeries::new(
                "T2M_MAX",
                "C",
                [("20260629", 30.0), ("20260630", 31.0), ("20260701", 32.0)],
            ),
            NasaPowerDailyParameterSeries::new(
                "RH2M",
                "%",
                [("20260629", 55.0), ("20260630", 58.0), ("20260701", 60.0)],
            ),
            NasaPowerDailyParameterSeries::new(
                "WS10M",
                "m/s",
                [("20260629", 2.0), ("20260630", 2.5), ("20260701", 3.0)],
            ),
            NasaPowerDailyParameterSeries::new(
                "ALLSKY_SFC_SW_DWN",
                "kW-hr/m^2/day",
                [("20260629", 6.0), ("20260630", 6.5), ("20260701", 7.0)],
            ),
        ])
        .normalize(&request)
        .unwrap()
    }

    #[test]
    fn nasa_power_daily_weather_is_joined_by_date_and_converted_to_fao_units() {
        let series = NasaPowerFao56Series::from_daily_values(&normalized(), 100.0, 36.75).unwrap();
        assert_eq!(series.day_count(), 3);
        assert_eq!(series.days()[0].date(), "20260629");
        assert_eq!(series.days()[0].weather().day_of_year(), 180);
        assert!((series.days()[0].weather().solar_radiation_mj_m2_day() - 21.6).abs() < 1e-9);
        assert!((series.days()[0].weather().wind_speed_2m_m_s() - 1.496).abs() < 0.002);
        assert!(series
            .reference_et0_mm_day()
            .unwrap()
            .iter()
            .all(|value| *value > 0.0));
    }

    #[test]
    fn fao56_reference_et_is_converted_to_crop_demand_only_with_explicit_kc() {
        let series = NasaPowerFao56Series::from_daily_values(&normalized(), 100.0, 36.75).unwrap();
        let day = &series.days()[0];
        let reference_et0 = day.reference_et0_mm_day().unwrap();
        let crop_input = day
            .to_crop_water_balance_input(1.2, 2.0, 0.5, 0.25)
            .unwrap();

        assert_eq!(crop_input.date(), day.date());
        assert!((crop_input.potential_evapotranspiration_mm() - reference_et0 * 1.2).abs() < 1e-9);
        assert_eq!(crop_input.irrigation_mm(), 2.0);
        assert_eq!(crop_input.runoff_mm(), 0.5);
        assert_eq!(crop_input.deep_drainage_mm(), 0.25);
    }

    #[test]
    fn nasa_power_weather_and_rainfall_feed_the_sequential_crop_water_balance() {
        let weather = NasaPowerFao56Series::from_daily_values(&normalized(), 100.0, 36.75).unwrap();
        let crop_inputs = weather
            .days()
            .iter()
            .map(|day| day.to_crop_water_balance_input(1.1, 2.0, 0.0, 0.0).unwrap())
            .collect::<Vec<_>>();

        let request = NasaPowerDailyPointRequest::new(
            36.75,
            3.05,
            "20260629",
            "20260701",
            NasaPowerCommunity::Ag,
            vec![NasaPowerParameter::PrecipitationCorrected],
        )
        .unwrap();
        let rainfall = NasaPowerDailyResponse::new(vec![NasaPowerDailyParameterSeries::new(
            "PRECTOTCORR",
            "mm/day",
            [("20260629", 4.0), ("20260630", 0.0), ("20260701", 8.0)],
        )])
        .normalize(&request)
        .unwrap();

        let forcing =
            super::super::NasaPowerWaterBalanceSeries::from_daily_values(&rainfall, &crop_inputs)
                .unwrap();
        let results = forcing.calculate(50.0, 120.0).unwrap();

        assert_eq!(forcing.day_count(), 3);
        assert_eq!(results.len(), 3);
        assert!(results
            .iter()
            .all(|result| result.soil_water_storage_mm() >= 0.0));
    }

    #[test]
    fn crop_water_balance_input_rejects_invalid_crop_coefficient() {
        let series = NasaPowerFao56Series::from_daily_values(&normalized(), 100.0, 36.75).unwrap();
        assert_eq!(
            series.days()[0].to_crop_water_balance_input(f64::NAN, 0.0, 0.0, 0.0),
            Err(NasaPowerFao56Error::InvalidCropCoefficient)
        );
        assert_eq!(
            series.days()[0].to_crop_water_balance_input(-0.1, 0.0, 0.0, 0.0),
            Err(NasaPowerFao56Error::InvalidCropCoefficient)
        );
    }

    #[test]
    fn nasa_power_fao56_rejects_missing_parameters_values_and_wrong_units() {
        let mut values = normalized();
        values.retain(|value| value.parameter_code() != "RH2M");
        assert_eq!(
            NasaPowerFao56Series::from_daily_values(&values, 100.0, 36.75),
            Err(NasaPowerFao56Error::MissingParameter)
        );

        let request = NasaPowerDailyPointRequest::new(
            36.75,
            3.05,
            "20260629",
            "20260701",
            NasaPowerCommunity::Ag,
            vec![
                NasaPowerParameter::TemperatureAt2M,
                NasaPowerParameter::TemperatureMinimumAt2M,
                NasaPowerParameter::TemperatureMaximumAt2M,
                NasaPowerParameter::RelativeHumidityAt2M,
                NasaPowerParameter::WindSpeedAt10M,
                NasaPowerParameter::AllSkySurfaceShortwaveRadiation,
            ],
        )
        .unwrap();
        let wrong_unit = NasaPowerDailyResponse::new(vec![
            NasaPowerDailyParameterSeries::new("T2M", "C", [("20260629", 24.0)]),
            NasaPowerDailyParameterSeries::new("T2M_MIN", "C", [("20260629", 17.0)]),
            NasaPowerDailyParameterSeries::new("T2M_MAX", "C", [("20260629", 30.0)]),
            NasaPowerDailyParameterSeries::new("RH2M", "%", [("20260629", 55.0)]),
            NasaPowerDailyParameterSeries::new("WS10M", "km/h", [("20260629", 2.0)]),
            NasaPowerDailyParameterSeries::new(
                "ALLSKY_SFC_SW_DWN",
                "kW-hr/m^2/day",
                [("20260629", 6.0)],
            ),
        ])
        .normalize(&request)
        .unwrap();
        assert_eq!(
            NasaPowerFao56Series::from_daily_values(&wrong_unit, 100.0, 36.75),
            Err(NasaPowerFao56Error::InvalidUnit)
        );
    }

    #[test]
    fn nasa_power_fao56_rejects_missing_days_and_duplicate_parameter_dates() {
        let mut values = normalized();
        values.retain(|value| value.date() != "20260630");
        assert_eq!(
            NasaPowerFao56Series::from_daily_values(&values, 100.0, 36.75),
            Err(NasaPowerFao56Error::MissingDailyObservation)
        );

        let mut values = normalized();
        values.push(values[0].clone());
        assert_eq!(
            NasaPowerFao56Series::from_daily_values(&values, 100.0, 36.75),
            Err(NasaPowerFao56Error::DuplicateDate)
        );
    }
    #[test]
    fn accepts_nasa_power_two_metre_wind_without_height_conversion() {
        let mut values = normalized();
        values.retain(|value| value.parameter_code() != "WS10M");
        values.extend([
            NasaPowerDailyValue::from_observation("20260629", "WS2M", "m/s", Some(2.0)),
            NasaPowerDailyValue::from_observation("20260630", "WS2M", "m/s", Some(2.2)),
            NasaPowerDailyValue::from_observation("20260701", "WS2M", "m/s", Some(2.4)),
        ]);
        let series = NasaPowerFao56Series::from_daily_values(&values, 100.0, 36.75).unwrap();
        assert_eq!(series.day_count(), 3);
        assert!(series.reference_et0_mm_day().unwrap()[0] > 0.0);
    }
}
