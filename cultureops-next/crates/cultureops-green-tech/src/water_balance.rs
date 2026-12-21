/// Input data for a one-day soil-water bucket balance, all depths in mm.
///
/// Runoff and deep drainage are supplied as measured or independently modelled
/// losses. Potential evapotranspiration is treated as atmospheric demand; actual
/// evapotranspiration is capped by the water available in the bucket.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DailyWaterBalance {
    initial_storage_mm: f64,
    precipitation_mm: f64,
    irrigation_mm: f64,
    runoff_mm: f64,
    deep_drainage_mm: f64,
    potential_evapotranspiration_mm: f64,
    storage_capacity_mm: f64,
}

/// Invalid, non-finite, negative or physically inconsistent water-balance input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WaterBalanceError {
    InvalidInput,
}

/// Calculated daily water balance and its conserved water-depth components.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoilWaterBalanceResult {
    soil_water_storage_mm: f64,
    actual_evapotranspiration_mm: f64,
    unmet_evapotranspiration_mm: f64,
    runoff_mm: f64,
    deep_drainage_mm: f64,
    overflow_mm: f64,
}

impl DailyWaterBalance {
    /// Creates a daily balance. Initial storage must not exceed capacity;
    /// runoff and drainage together cannot exceed initial storage plus inputs.
    pub fn new(
        initial_storage_mm: f64,
        precipitation_mm: f64,
        irrigation_mm: f64,
        runoff_mm: f64,
        deep_drainage_mm: f64,
        potential_evapotranspiration_mm: f64,
        storage_capacity_mm: f64,
    ) -> Result<Self, WaterBalanceError> {
        let values = [
            initial_storage_mm,
            precipitation_mm,
            irrigation_mm,
            runoff_mm,
            deep_drainage_mm,
            potential_evapotranspiration_mm,
            storage_capacity_mm,
        ];
        if values
            .iter()
            .any(|value| !value.is_finite() || *value < 0.0)
            || storage_capacity_mm <= 0.0
            || initial_storage_mm > storage_capacity_mm
            || runoff_mm + deep_drainage_mm > initial_storage_mm + precipitation_mm + irrigation_mm
        {
            return Err(WaterBalanceError::InvalidInput);
        }

        Ok(Self {
            initial_storage_mm,
            precipitation_mm,
            irrigation_mm,
            runoff_mm,
            deep_drainage_mm,
            potential_evapotranspiration_mm,
            storage_capacity_mm,
        })
    }

    /// Calculates a conservative bucket balance without assuming soil texture,
    /// rooting depth, crop coefficient or a precipitation/runoff model.
    pub fn calculate(self) -> Result<SoilWaterBalanceResult, WaterBalanceError> {
        let water_after_losses =
            self.initial_storage_mm + self.precipitation_mm + self.irrigation_mm
                - self.runoff_mm
                - self.deep_drainage_mm;
        let actual_evapotranspiration_mm =
            self.potential_evapotranspiration_mm.min(water_after_losses);
        let unmet_evapotranspiration_mm =
            self.potential_evapotranspiration_mm - actual_evapotranspiration_mm;
        let remaining_storage = water_after_losses - actual_evapotranspiration_mm;
        let soil_water_storage_mm = remaining_storage.min(self.storage_capacity_mm);
        let overflow_mm = remaining_storage - soil_water_storage_mm;

        Ok(SoilWaterBalanceResult {
            soil_water_storage_mm,
            actual_evapotranspiration_mm,
            unmet_evapotranspiration_mm,
            runoff_mm: self.runoff_mm,
            deep_drainage_mm: self.deep_drainage_mm,
            overflow_mm,
        })
    }
}

impl SoilWaterBalanceResult {
    pub fn soil_water_storage_mm(&self) -> f64 {
        self.soil_water_storage_mm
    }

    pub fn actual_evapotranspiration_mm(&self) -> f64 {
        self.actual_evapotranspiration_mm
    }

    pub fn unmet_evapotranspiration_mm(&self) -> f64 {
        self.unmet_evapotranspiration_mm
    }

    pub fn runoff_mm(&self) -> f64 {
        self.runoff_mm
    }

    pub fn deep_drainage_mm(&self) -> f64 {
        self.deep_drainage_mm
    }

    pub fn overflow_mm(&self) -> f64 {
        self.overflow_mm
    }
}

#[cfg(test)]
mod tests {
    use super::{DailyWaterBalance, WaterBalanceError};

    #[test]
    fn water_balance_accounts_for_rain_irrigation_runoff_drainage_and_crop_demand() {
        let balance = DailyWaterBalance::new(80.0, 120.0, 15.0, 10.0, 5.0, 35.0, 500.0)
            .unwrap()
            .calculate()
            .unwrap();

        assert_eq!(balance.soil_water_storage_mm(), 165.0);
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
}
