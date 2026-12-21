use super::{DailyWaterBalance, SoilWaterBalanceResult, WaterBalanceError};

/// Daily forcing values for a sequential soil-water simulation, in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterBalanceDay {
    precipitation_mm: f64,
    irrigation_mm: f64,
    runoff_mm: f64,
    deep_drainage_mm: f64,
    potential_evapotranspiration_mm: f64,
}

impl WaterBalanceDay {
    pub fn new(
        precipitation_mm: f64,
        irrigation_mm: f64,
        runoff_mm: f64,
        deep_drainage_mm: f64,
        potential_evapotranspiration_mm: f64,
    ) -> Self {
        Self {
            precipitation_mm,
            irrigation_mm,
            runoff_mm,
            deep_drainage_mm,
            potential_evapotranspiration_mm,
        }
    }
}

/// Ordered multi-day simulation. Each day's final storage becomes the next
/// day's initial storage; no future rainfall is borrowed by earlier days.
#[derive(Clone, Debug, PartialEq)]
pub struct MultiDayWaterBalance {
    initial_storage_mm: f64,
    storage_capacity_mm: f64,
    days: Vec<WaterBalanceDay>,
}

impl MultiDayWaterBalance {
    pub fn new(
        initial_storage_mm: f64,
        storage_capacity_mm: f64,
        days: Vec<WaterBalanceDay>,
    ) -> Result<Self, WaterBalanceError> {
        if days.is_empty() {
            return Err(WaterBalanceError::InvalidInput);
        }

        let mut storage = initial_storage_mm;
        for day in &days {
            let result = DailyWaterBalance::new(
                storage,
                day.precipitation_mm,
                day.irrigation_mm,
                day.runoff_mm,
                day.deep_drainage_mm,
                day.potential_evapotranspiration_mm,
                storage_capacity_mm,
            )?
            .calculate()?;
            storage = result.soil_water_storage_mm();
        }

        Ok(Self {
            initial_storage_mm,
            storage_capacity_mm,
            days,
        })
    }

    /// Returns one result per input day, in the same order as supplied.
    pub fn calculate(&self) -> Result<Vec<SoilWaterBalanceResult>, WaterBalanceError> {
        let mut storage = self.initial_storage_mm;
        let mut results = Vec::with_capacity(self.days.len());

        for day in &self.days {
            let result = DailyWaterBalance::new(
                storage,
                day.precipitation_mm,
                day.irrigation_mm,
                day.runoff_mm,
                day.deep_drainage_mm,
                day.potential_evapotranspiration_mm,
                self.storage_capacity_mm,
            )?
            .calculate()?;
            storage = result.soil_water_storage_mm();
            results.push(result);
        }

        Ok(results)
    }

    pub fn day_count(&self) -> usize {
        self.days.len()
    }
}

#[cfg(test)]
mod tests {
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
        assert_eq!(results[1].soil_water_storage_mm(), 25.0);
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
        let final_storage = results.last().unwrap().soil_water_storage_mm();
        let accounted: f64 = results
            .iter()
            .map(|result| {
                result.actual_evapotranspiration_mm()
                    + result.deep_drainage_mm()
                    + result.runoff_mm()
                    + result.overflow_mm()
            })
            .sum::<f64>()
            + final_storage;
        let inputs = 70.0 + 25.0 + 15.0 + 20.0 + 10.0;

        assert!((accounted - inputs).abs() < 1e-9);
    }
}
