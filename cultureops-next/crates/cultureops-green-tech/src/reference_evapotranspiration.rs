/// Daily meteorological inputs for FAO-56 reference evapotranspiration (ET₀).
///
/// Solar radiation is expressed in MJ m⁻² day⁻¹, wind speed at 2 m in m s⁻¹,
/// temperatures in °C, elevation in metres and latitude in decimal degrees.
/// The caller is responsible for converting NASA POWER's 10 m wind to 2 m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fao56DailyWeather {
    mean_temperature_c: f64,
    minimum_temperature_c: f64,
    maximum_temperature_c: f64,
    mean_relative_humidity_percent: f64,
    wind_speed_2m_m_s: f64,
    solar_radiation_mj_m2_day: f64,
    elevation_m: f64,
    latitude_degrees: f64,
    day_of_year: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReferenceEvapotranspirationError {
    InvalidInput,
}

impl Fao56DailyWeather {
    pub fn wind_speed_2m_m_s(&self) -> f64 {
        self.wind_speed_2m_m_s
    }

    pub fn solar_radiation_mj_m2_day(&self) -> f64 {
        self.solar_radiation_mj_m2_day
    }

    pub fn day_of_year(&self) -> u16 {
        self.day_of_year
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        mean_temperature_c: f64,
        minimum_temperature_c: f64,
        maximum_temperature_c: f64,
        mean_relative_humidity_percent: f64,
        wind_speed_2m_m_s: f64,
        solar_radiation_mj_m2_day: f64,
        elevation_m: f64,
        latitude_degrees: f64,
        day_of_year: u16,
    ) -> Result<Self, ReferenceEvapotranspirationError> {
        let values = [
            mean_temperature_c,
            minimum_temperature_c,
            maximum_temperature_c,
            mean_relative_humidity_percent,
            wind_speed_2m_m_s,
            solar_radiation_mj_m2_day,
            elevation_m,
            latitude_degrees,
        ];
        if values.iter().any(|value| !value.is_finite())
            || !(-80.0..=60.0).contains(&minimum_temperature_c)
            || !(-80.0..=60.0).contains(&mean_temperature_c)
            || !(-80.0..=60.0).contains(&maximum_temperature_c)
            || minimum_temperature_c > mean_temperature_c
            || mean_temperature_c > maximum_temperature_c
            || !(0.0..=100.0).contains(&mean_relative_humidity_percent)
            || !(0.0..=75.0).contains(&wind_speed_2m_m_s)
            || !(0.0..=50.0).contains(&solar_radiation_mj_m2_day)
            || !(-500.0..=9000.0).contains(&elevation_m)
            || !(-90.0..=90.0).contains(&latitude_degrees)
            || !(1..=366).contains(&day_of_year)
        {
            return Err(ReferenceEvapotranspirationError::InvalidInput);
        }

        Ok(Self {
            mean_temperature_c,
            minimum_temperature_c,
            maximum_temperature_c,
            mean_relative_humidity_percent,
            wind_speed_2m_m_s,
            solar_radiation_mj_m2_day,
            elevation_m,
            latitude_degrees,
            day_of_year,
        })
    }
}

/// Converts wind speed measured at a known height to the FAO-56 2 m height.
///
/// Uses the logarithmic wind profile in FAO-56 equation 47. The measurement
/// height must be above the surface roughness domain represented by the
/// standard equation; supported input heights are 0.1 to 100 metres.
pub fn convert_wind_speed_to_two_metres(
    wind_speed_m_s: f64,
    measurement_height_m: f64,
) -> Result<f64, ReferenceEvapotranspirationError> {
    if !wind_speed_m_s.is_finite()
        || !measurement_height_m.is_finite()
        || !(0.0..=75.0).contains(&wind_speed_m_s)
        || !(0.1..=100.0).contains(&measurement_height_m)
    {
        return Err(ReferenceEvapotranspirationError::InvalidInput);
    }

    let logarithm_argument = 67.8 * measurement_height_m - 5.42;
    if logarithm_argument <= 1.0 {
        return Err(ReferenceEvapotranspirationError::InvalidInput);
    }
    let converted = wind_speed_m_s * 4.87 / logarithm_argument.ln();
    if converted.is_finite() {
        Ok(converted)
    } else {
        Err(ReferenceEvapotranspirationError::InvalidInput)
    }
}

/// Calculates daily FAO-56 Penman-Monteith reference ET₀ in mm/day.
///
/// This implementation uses mean relative humidity to estimate actual vapour
/// pressure and assumes daily soil heat flux G = 0. It computes extraterrestrial
/// radiation and clear-sky radiation from latitude, day of year and elevation.
/// It is a reference-grass estimate, not crop ET; crop coefficients are separate.
pub fn calculate_fao56_reference_evapotranspiration_mm(
    weather: &Fao56DailyWeather,
) -> Result<f64, ReferenceEvapotranspirationError> {
    let t_mean = weather.mean_temperature_c;
    let t_min = weather.minimum_temperature_c;
    let t_max = weather.maximum_temperature_c;
    let rh = weather.mean_relative_humidity_percent / 100.0;
    let u2 = weather.wind_speed_2m_m_s;
    let rs = weather.solar_radiation_mj_m2_day;

    let saturation_vapour_pressure =
        |temperature_c: f64| 0.6108 * (17.27 * temperature_c / (temperature_c + 237.3)).exp();
    let es = (saturation_vapour_pressure(t_min) + saturation_vapour_pressure(t_max)) / 2.0;
    let ea = es * rh;
    let delta = 4098.0 * saturation_vapour_pressure(t_mean) / (t_mean + 237.3).powi(2);
    let pressure = 101.3 * ((293.0 - 0.0065 * weather.elevation_m) / 293.0).powf(5.26);
    let gamma = 0.000665 * pressure;

    let latitude = weather.latitude_degrees.to_radians();
    let inverse_distance =
        1.0 + 0.033 * (2.0 * std::f64::consts::PI * weather.day_of_year as f64 / 365.0).cos();
    let solar_declination =
        0.409 * (2.0 * std::f64::consts::PI * weather.day_of_year as f64 / 365.0 - 1.39).sin();
    let sunset_argument = (-latitude.tan() * solar_declination.tan()).clamp(-1.0, 1.0);
    let sunset_angle = sunset_argument.acos();
    let extraterrestrial_radiation = (24.0 * 60.0 / std::f64::consts::PI)
        * 0.0820
        * inverse_distance
        * (sunset_angle * latitude.sin() * solar_declination.sin()
            + latitude.cos() * solar_declination.cos() * sunset_angle.sin());
    let ra = extraterrestrial_radiation.max(0.0);
    let rso = (0.75 + 2.0e-5 * weather.elevation_m) * ra;
    let net_shortwave = 0.77 * rs;

    let cloudiness = if rso > 1.0e-9 {
        (1.35 * (rs / rso).clamp(0.0, 1.0) - 0.35).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let t_min_k = t_min + 273.16;
    let t_max_k = t_max + 273.16;
    let net_longwave = 4.903e-9
        * ((t_max_k.powi(4) + t_min_k.powi(4)) / 2.0)
        * (0.34 - 0.14 * ea.max(0.0).sqrt())
        * cloudiness;
    let net_radiation = net_shortwave - net_longwave;

    let aerodynamic = gamma * (900.0 / (t_mean + 273.0)) * u2 * (es - ea).max(0.0);
    let radiative = 0.408 * delta * net_radiation;
    let denominator = delta + gamma * (1.0 + 0.34 * u2);
    let et0 = (radiative + aerodynamic) / denominator;

    if !et0.is_finite() {
        return Err(ReferenceEvapotranspirationError::InvalidInput);
    }
    Ok(et0.max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weather() -> Fao56DailyWeather {
        Fao56DailyWeather::new(20.6, 12.3, 28.9, 64.0, 2.0, 22.07, 100.0, 45.0, 180).unwrap()
    }

    #[test]
    fn converts_nasa_power_ten_metre_wind_to_two_metres() {
        let converted = convert_wind_speed_to_two_metres(2.0, 10.0).unwrap();
        assert!((converted - 1.496).abs() < 0.002);
    }

    #[test]
    fn wind_conversion_rejects_invalid_measurement_height_and_speed() {
        assert_eq!(
            convert_wind_speed_to_two_metres(-1.0, 10.0),
            Err(ReferenceEvapotranspirationError::InvalidInput)
        );
        assert_eq!(
            convert_wind_speed_to_two_metres(2.0, 0.0),
            Err(ReferenceEvapotranspirationError::InvalidInput)
        );
    }

    #[test]
    fn fao56_reference_et_is_positive_for_warm_sunny_conditions() {
        let et0 = calculate_fao56_reference_evapotranspiration_mm(&weather()).unwrap();
        assert!(et0 > 0.0 && et0 < 15.0);
    }

    #[test]
    fn fao56_reference_et_increases_with_solar_radiation() {
        let baseline = weather();
        let sunny =
            Fao56DailyWeather::new(20.6, 12.3, 28.9, 64.0, 2.0, 28.0, 100.0, 45.0, 180).unwrap();
        assert!(
            calculate_fao56_reference_evapotranspiration_mm(&sunny).unwrap()
                > calculate_fao56_reference_evapotranspiration_mm(&baseline).unwrap()
        );
    }

    #[test]
    fn fao56_reference_et_rejects_inconsistent_temperatures_and_invalid_inputs() {
        assert_eq!(
            Fao56DailyWeather::new(20.0, 22.0, 28.0, 60.0, 2.0, 20.0, 100.0, 45.0, 180),
            Err(ReferenceEvapotranspirationError::InvalidInput)
        );
        assert_eq!(
            Fao56DailyWeather::new(20.0, 10.0, 28.0, 101.0, 2.0, 20.0, 100.0, 45.0, 180),
            Err(ReferenceEvapotranspirationError::InvalidInput)
        );
        assert_eq!(
            Fao56DailyWeather::new(20.0, 10.0, 28.0, 60.0, 2.0, 20.0, 100.0, 91.0, 180),
            Err(ReferenceEvapotranspirationError::InvalidInput)
        );
    }

    #[test]
    fn fao56_reference_et_handles_polar_day_length_and_zero_radiation() {
        let polar = Fao56DailyWeather::new(5.0, 0.0, 10.0, 70.0, 1.0, 0.0, 0.0, 69.0, 172).unwrap();
        let et0 = calculate_fao56_reference_evapotranspiration_mm(&polar).unwrap();
        assert!(et0.is_finite() && et0 >= 0.0);
    }
}
