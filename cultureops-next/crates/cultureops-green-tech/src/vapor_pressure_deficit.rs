//! Derived atmospheric dryness indicators for GreenTech agronomic context.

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
            calculate_vapor_pressure_deficit_kpa(-80.0, 50.0),
            Err(VaporPressureDeficitError::InvalidTemperature)
        );
    }
}
