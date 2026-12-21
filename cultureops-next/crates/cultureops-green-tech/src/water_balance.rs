use super::{DailyWaterBalance, WaterBalanceError};

#[test]
fn water_balance_accounts_for_rain_irrigation_runoff_drainage_and_crop_demand() {
    let balance = DailyWaterBalance::new(80.0, 120.0, 15.0, 10.0, 5.0, 35.0, 500.0)
        .unwrap()
        .calculate()
        .unwrap();

    assert_eq!(balance.soil_water_storage_mm(), 65.0);
    assert_eq!(balance.actual_evapotranspiration_mm(), 35.0);
    assert_eq!(balance.unmet_evapotranspiration_mm(), 0.0);
    assert_eq!(balance.deep_drainage_mm(), 5.0);
    assert_eq!(balance.runoff_mm(), 10.0);
    assert_eq!(balance.overflow_mm(), 0.0);
}

#[test]
fn water_balance_limits_storage_to_capacity_and_reports_overflow() {
    let balance = DailyWaterBalance::new(90.0, 30.0, 0.0, 0.0, 0.0, 5.0, 100.0)
        .unwrap()
        .calculate()
        .unwrap();

    assert_eq!(balance.soil_water_storage_mm(), 100.0);
    assert_eq!(balance.overflow_mm(), 15.0);
}

#[test]
fn water_balance_reports_unmet_evapotranspiration_when_soil_water_is_exhausted() {
    let balance = DailyWaterBalance::new(12.0, 0.0, 0.0, 0.0, 0.0, 20.0, 500.0)
        .unwrap()
        .calculate()
        .unwrap();

    assert_eq!(balance.soil_water_storage_mm(), 0.0);
    assert_eq!(balance.actual_evapotranspiration_mm(), 12.0);
    assert_eq!(balance.unmet_evapotranspiration_mm(), 8.0);
}

#[test]
fn water_balance_rejects_non_finite_negative_and_inconsistent_inputs() {
    assert_eq!(
        DailyWaterBalance::new(f64::NAN, 10.0, 0.0, 0.0, 0.0, 2.0, 100.0),
        Err(WaterBalanceError::InvalidInput)
    );
    assert_eq!(
        DailyWaterBalance::new(10.0, -1.0, 0.0, 0.0, 0.0, 2.0, 100.0),
        Err(WaterBalanceError::InvalidInput)
    );
    assert_eq!(
        DailyWaterBalance::new(10.0, 2.0, 0.0, 13.0, 0.0, 2.0, 100.0),
        Err(WaterBalanceError::InvalidInput)
    );
    assert_eq!(
        DailyWaterBalance::new(10.0, 2.0, 0.0, 0.0, 0.0, 2.0, 0.0),
        Err(WaterBalanceError::InvalidInput)
    );
}

#[test]
fn water_balance_preserves_mass_conservation() {
    let balance = DailyWaterBalance::new(70.0, 25.0, 10.0, 5.0, 8.0, 20.0, 75.0)
        .unwrap()
        .calculate()
        .unwrap();

    let accounted = balance.soil_water_storage_mm()
        + balance.actual_evapotranspiration_mm()
        + balance.deep_drainage_mm()
        + balance.runoff_mm()
        + balance.overflow_mm();
    let available = 70.0 + 25.0 + 10.0;
    assert!((accounted - available).abs() < 1e-9);
}
