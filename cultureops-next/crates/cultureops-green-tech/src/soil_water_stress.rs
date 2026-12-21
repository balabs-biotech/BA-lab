//! Root-zone depletion and FAO-style crop water-stress assessment.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SoilWaterStressLevel {
    NoStress,
    DevelopingStress,
    SevereStress,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoilWaterStressAssessment {
    total_available_water_mm: f64,
    readily_available_water_mm: f64,
    current_depletion_mm: f64,
    current_water_content_m3_m3: f64,
    depletion_fraction: f64,
    stress_coefficient: f64,
    net_irrigation_to_threshold_mm: f64,
    level: SoilWaterStressLevel,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SoilWaterStressError {
    InvalidInput,
}

impl SoilWaterStressAssessment {
    pub fn assess(
        field_capacity_m3_m3: f64,
        wilting_point_m3_m3: f64,
        current_water_content_m3_m3: f64,
        effective_root_depth_mm: f64,
        depletion_fraction_threshold: f64,
    ) -> Result<Self, SoilWaterStressError> {
        if [
            field_capacity_m3_m3,
            wilting_point_m3_m3,
            current_water_content_m3_m3,
            effective_root_depth_mm,
            depletion_fraction_threshold,
        ]
        .iter()
        .any(|value| !value.is_finite())
            || wilting_point_m3_m3 < 0.0
            || field_capacity_m3_m3 <= wilting_point_m3_m3
            || current_water_content_m3_m3 < wilting_point_m3_m3
            || current_water_content_m3_m3 > field_capacity_m3_m3
            || effective_root_depth_mm <= 0.0
            || !(0.0..1.0).contains(&depletion_fraction_threshold)
        {
            return Err(SoilWaterStressError::InvalidInput);
        }

        let total_available_water_mm =
            (field_capacity_m3_m3 - wilting_point_m3_m3) * effective_root_depth_mm;
        let readily_available_water_mm = depletion_fraction_threshold * total_available_water_mm;
        let current_depletion_mm =
            (field_capacity_m3_m3 - current_water_content_m3_m3) * effective_root_depth_mm;
        let depletion_fraction = current_depletion_mm / total_available_water_mm;
        let net_irrigation_to_threshold_mm =
            (current_depletion_mm - readily_available_water_mm).max(0.0);
        let stress_coefficient = if current_depletion_mm <= readily_available_water_mm {
            1.0
        } else {
            ((total_available_water_mm - current_depletion_mm)
                / (total_available_water_mm - readily_available_water_mm))
                .clamp(0.0, 1.0)
        };
        let level = if current_depletion_mm <= readily_available_water_mm {
            SoilWaterStressLevel::NoStress
        } else if stress_coefficient > 0.5 {
            SoilWaterStressLevel::DevelopingStress
        } else {
            SoilWaterStressLevel::SevereStress
        };

        Ok(Self {
            total_available_water_mm,
            readily_available_water_mm,
            current_depletion_mm,
            current_water_content_m3_m3,
            depletion_fraction,
            stress_coefficient,
            net_irrigation_to_threshold_mm,
            level,
        })
    }

    pub fn total_available_water_mm(&self) -> f64 {
        self.total_available_water_mm
    }
    pub fn readily_available_water_mm(&self) -> f64 {
        self.readily_available_water_mm
    }
    pub fn current_water_content_m3_m3(&self) -> f64 {
        self.current_water_content_m3_m3
    }

    pub fn current_depletion_mm(&self) -> f64 {
        self.current_depletion_mm
    }
    pub fn depletion_fraction(&self) -> f64 {
        self.depletion_fraction
    }
    pub fn stress_coefficient(&self) -> f64 {
        self.stress_coefficient
    }
    pub fn net_irrigation_to_threshold_mm(&self) -> f64 {
        self.net_irrigation_to_threshold_mm
    }
    pub fn level(&self) -> SoilWaterStressLevel {
        self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_root_zone_available_water_and_threshold() {
        let result = SoilWaterStressAssessment::assess(0.30, 0.10, 0.24, 600.0, 0.5).unwrap();
        assert!((result.total_available_water_mm() - 120.0).abs() < 1e-9);
        assert!((result.readily_available_water_mm() - 60.0).abs() < 1e-9);
        assert!((result.current_depletion_mm() - 36.0).abs() < 1e-9);
        assert_eq!(result.level(), SoilWaterStressLevel::NoStress);
        assert_eq!(result.stress_coefficient(), 1.0);
        assert_eq!(result.net_irrigation_to_threshold_mm(), 0.0);
    }

    #[test]
    fn computes_developing_stress_and_net_irrigation_to_threshold() {
        let result = SoilWaterStressAssessment::assess(0.30, 0.10, 0.16, 600.0, 0.5).unwrap();
        assert!((result.current_depletion_mm() - 84.0).abs() < 1e-9);
        assert!((result.stress_coefficient() - 0.6).abs() < 1e-9);
        assert!((result.net_irrigation_to_threshold_mm() - 24.0).abs() < 1e-9);
        assert_eq!(result.level(), SoilWaterStressLevel::DevelopingStress);
    }

    #[test]
    fn identifies_severe_stress_at_wilting_point_without_exceeding_zero_coefficient() {
        let result = SoilWaterStressAssessment::assess(0.30, 0.10, 0.10, 600.0, 0.5).unwrap();
        assert_eq!(result.stress_coefficient(), 0.0);
        assert_eq!(result.level(), SoilWaterStressLevel::SevereStress);
        assert!((result.net_irrigation_to_threshold_mm() - 60.0).abs() < 1e-9);
    }

    #[test]
    fn rejects_invalid_soil_and_root_zone_inputs() {
        for inputs in [
            (0.1, 0.2, 0.15, 600.0, 0.5),
            (0.3, 0.1, 0.31, 600.0, 0.5),
            (0.3, 0.1, 0.09, 600.0, 0.5),
            (0.3, 0.1, 0.2, 0.0, 0.5),
            (0.3, 0.1, 0.2, 600.0, 1.0),
            (0.3, 0.1, f64::NAN, 600.0, 0.5),
        ] {
            assert_eq!(
                SoilWaterStressAssessment::assess(inputs.0, inputs.1, inputs.2, inputs.3, inputs.4),
                Err(SoilWaterStressError::InvalidInput)
            );
        }
    }
}
