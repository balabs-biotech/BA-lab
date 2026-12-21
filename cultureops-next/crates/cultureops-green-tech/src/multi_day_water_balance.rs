use super::{MultiDayWaterBalance, WaterBalanceDay, WaterBalanceError};

#[test]
fn multi_day_balance_carries_storage_forward_between_days() {
    let simulation = MultiDayWaterBalance::new(
        40.0,
        200.0,
        vec![
            WaterBalanceDay::new(20.0, 0.0, 0.0, 0.0, 30.0),
            WaterBalanceDay::new(0.0, 0.0, 0.0, 0.0, 25.0),
            WaterBalanceDay::new(10.0, 0.0, 0.0, 0.0, 15.0),
        ],
    )
    .unwrap();

    let results = simulation.calculate().unwrap();

    assert_eq!(results.len(), 3);
    assert_eq!(results[0].soil_water_storage_mm(), 30.0);
    assert_eq!(results[1].soil_water_storage_mm(), 5.0);
    assert_eq!(results[1].actual_evapotranspiration_mm(), 25.0);
    assert_eq!(results[2].soil_water_storage_mm(), 0.0);
    assert_eq!(results[2].actual_evapotranspiration_mm(), 15.0);
    assert_eq!(results[2].unmet_evapotranspiration_mm(), 0.0);
}

#[test]
fn multi_day_balance_reports_daily_unmet_demand_without_borrowing_future_rain() {
    let simulation = MultiDayWaterBalance::new(
        5.0,
        100.0,
        vec![
            WaterBalanceDay::new(0.0, 0.0, 0.0, 0.0, 12.0),
            WaterBalanceDay::new(30.0, 0.0, 0.0, 0.0, 10.0),
        ],
    )
    .unwrap();

    let results = simulation.calculate().unwrap();

    assert_eq!(results[0].actual_evapotranspiration_mm(), 5.0);
    assert_eq!(results[0].unmet_evapotranspiration_mm(), 7.0);
    assert_eq!(results[1].soil_water_storage_mm(), 20.0);
    assert_eq!(results[1].unmet_evapotranspiration_mm(), 0.0);
}

#[test]
fn multi_day_balance_rejects_empty_series_and_invalid_daily_losses() {
    assert_eq!(
        MultiDayWaterBalance::new(10.0, 100.0, vec![]),
        Err(WaterBalanceError::InvalidInput)
    );
    assert_eq!(
        MultiDayWaterBalance::new(
            10.0,
            100.0,
            vec![WaterBalanceDay::new(0.0, 0.0, 11.0, 0.0, 1.0)]
        ),
        Err(WaterBalanceError::InvalidInput)
    );
}

#[test]
fn multi_day_balance_conserves_mass_over_the_complete_period() {
    let simulation = MultiDayWaterBalance::new(
        70.0,
        80.0,
        vec![
            WaterBalanceDay::new(25.0, 10.0, 5.0, 8.0, 20.0),
            WaterBalanceDay::new(15.0, 0.0, 0.0, 4.0, 18.0),
            WaterBalanceDay::new(0.0, 20.0, 0.0, 0.0, 10.0),
        ],
    )
    .unwrap();

    let results = simulation.calculate().unwrap();
    let accounted: f64 = results
        .iter()
        .map(|result| {
            result.soil_water_storage_mm()
                + result.actual_evapotranspiration_mm()
                + result.deep_drainage_mm()
                + result.runoff_mm()
                + result.overflow_mm()
        })
        .sum();
    let inputs = 70.0 + 25.0 + 15.0 + 20.0 + 10.0;

    assert!((accounted - inputs).abs() < 1e-9);
}
