use super::{calculate_fao56_reference_evapotranspiration_mm, Fao56DailyWeather, ReferenceEvapotranspirationError};

#[cfg(test)]
mod tests {
    use super::*;

    fn weather() -> Fao56DailyWeather {
        Fao56DailyWeather::new(
            20.6, 12.3, 28.9, 64.0, 2.0, 22.07, 100.0, 45.0, 180,
        ).unwrap()
    }

    #[test]
    fn fao56_reference_et_is_positive_for_warm_sunny_conditions() {
        let et0 = calculate_fao56_reference_evapotranspiration_mm(&weather()).unwrap();
        assert!(et0 > 0.0 && et0 < 15.0);
    }

    #[test]
    fn fao56_reference_et_increases_with_solar_radiation() {
        let baseline = weather();
        let sunny = Fao56DailyWeather::new(
            20.6, 12.3, 28.9, 64.0, 2.0, 28.0, 100.0, 45.0, 180,
        ).unwrap();
        assert!(calculate_fao56_reference_evapotranspiration_mm(&sunny).unwrap()
            > calculate_fao56_reference_evapotranspiration_mm(&baseline).unwrap());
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
        let polar = Fao56DailyWeather::new(
            5.0, 0.0, 10.0, 70.0, 1.0, 0.0, 0.0, 69.0, 172,
        ).unwrap();
        let et0 = calculate_fao56_reference_evapotranspiration_mm(&polar).unwrap();
        assert!(et0.is_finite() && et0 >= 0.0);
    }
}
