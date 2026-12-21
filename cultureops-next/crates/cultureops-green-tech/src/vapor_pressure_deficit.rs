//! Derived atmospheric dryness indicators for GreenTech agronomic context.

/// Validation errors for vapor pressure deficit inputs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VaporPressureDeficitError {
    InvalidTemperature,
    InvalidRelativeHumidity,
}

/// Calculates vapor pressure deficit (kPa) from air temperature (°C) and
/// relative humidity (%), using the FAO-style saturation vapour pressure
/// approximation. This is an atmospheric indicator, not a soil-water measure.
pub fn calculate_vapor_pressure_deficit_kpa(
    temperature_celsius: f64,
    relative_humidity_percent: f64,
) -> Result<f64, VaporPressureDeficitError> {
    if !temperature_celsius.is_finite() || !(-80.0..=80.0).contains(&temperature_celsius) {
        return Err(VaporPressureDeficitError::InvalidTemperature);
    }
    if !relative_humidity_percent.is_finite()
        || !(0.0..=100.0).contains(&relative_humidity_percent)
    {
        return Err(VaporPressureDeficitError::InvalidRelativeHumidity);
    }

    let saturation_vapour_pressure_kpa =
        0.6108 * ((17.27 * temperature_celsius) / (temperature_celsius + 237.3)).exp();
    let deficit = saturation_vapour_pressure_kpa * (1.0 - relative_humidity_percent / 100.0);

    Ok(if deficit == 0.0 { 0.0 } else { deficit })
}

#[cfg(test)]
mod tests {
    use super::{calculate_vapor_pressure_deficit_kpa, VaporPressureDeficitError};

    #[test]
    fn vapor_pressure_deficit_uses_temperature_and_relative_humidity() {
        let deficit = calculate_vapor_pressure_deficit_kpa(25.0, 50.0).unwrap();
        assert!((deficit - 1.584).abs() < 0.01);
    }

    #[test]
    fn saturated_air_has_zero_vapor_pressure_deficit() {
        assert_eq!(calculate_vapor_pressure_deficit_kpa(25.0, 100.0), Ok(0.0));
    }

    #[test]
    fn vapor_pressure_deficit_increases_with_temperature_at_fixed_humidity() {
        let cool = calculate_vapor_pressure_deficit_kpa(15.0, 60.0).unwrap();
        let warm = calculate_vapor_pressure_deficit_kpa(25.0, 60.0).unwrap();
        assert!(warm > cool);
    }

    #[test]
    fn vapor_pressure_deficit_decreases_with_humidity_at_fixed_temperature() {
        let dry = calculate_vapor_pressure_deficit_kpa(25.0, 40.0).unwrap();
        let humid = calculate_vapor_pressure_deficit_kpa(25.0, 80.0).unwrap();
        assert!(dry > humid);
    }

    #[test]
    fn zero_humidity_returns_saturation_vapour_pressure() {
        let deficit = calculate_vapor_pressure_deficit_kpa(25.0, 0.0).unwrap();
        assert!((deficit - 3.167).abs() < 0.01);
    }

    #[test]
    fn vapor_pressure_deficit_rejects_non_physical_inputs() {
        assert_eq!(
            calculate_vapor_pressure_deficit_kpa(f64::NAN, 50.0),
            Err(VaporPressureDeficitError::InvalidTemperature)
        );
        assert_eq!(
            calculate_vapor_pressure_deficit_kpa(25.0, 101.0),
            Err(VaporPressureDeficitError::InvalidRelativeHumidity)
        );
        assert_eq!(
            calculate_vapor_pressure_deficit_kpa(-80.1, 50.0),
            Err(VaporPressureDeficitError::InvalidTemperature)
        );
    }
}
