//! MCD43A4 Nadir BRDF-Adjusted Reflectance (NBAR) helpers.
//!
//! This module handles the product's native packed reflectance samples only.
//! HDF4 container decoding and extraction of the Nadir_Reflectance SDS remain
//! the responsibility of a platform-specific raster adapter.

/// Spectral bands in the MCD43A4 Nadir_Reflectance SDS (one-based product index).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mcd43a4Band {
    Red,
    NearInfrared,
    Blue,
    Green,
    ShortwaveInfrared1,
    ShortwaveInfrared2,
    ShortwaveInfrared3,
}

impl Mcd43a4Band {
    /// Returns the one-based band index in the product's seven-band dimension.
    pub const fn product_index(self) -> usize {
        match self {
            Self::Red => 1,
            Self::NearInfrared => 2,
            Self::Blue => 3,
            Self::Green => 4,
            Self::ShortwaveInfrared1 => 5,
            Self::ShortwaveInfrared2 => 6,
            Self::ShortwaveInfrared3 => 7,
        }
    }
}

/// Converts one MCD43A4 signed 16-bit NBAR sample to unitless reflectance.
///
/// Collection 6.1 Nadir_Reflectance uses valid samples 0..=32766, fill value
/// 32767, scale factor 0.0001, and zero offset. Values outside the valid range
/// are treated as absent rather than silently interpreted as reflectance.
pub fn calibrate_mcd43a4_nbar(raw: i16) -> Option<f64> {
    if !(0..=32_766).contains(&raw) {
        return None;
    }
    Some(f64::from(raw) * 0.0001)
}

/// Calculates NDVI from the MCD43A4 Red (band 1) and NIR (band 2) raw samples.
///
/// The samples are calibrated before calculation. Fill/invalid samples and a
/// non-positive reflectance sum produce no index.
pub fn calculate_mcd43a4_ndvi(red_raw: i16, nir_raw: i16) -> Option<f64> {
    let red = calibrate_mcd43a4_nbar(red_raw)?;
    let nir = calibrate_mcd43a4_nbar(nir_raw)?;
    let denominator = nir + red;
    if !denominator.is_finite() || denominator <= 0.0 {
        return None;
    }
    let ndvi = (nir - red) / denominator;
    ndvi.is_finite().then_some(ndvi)
}

#[cfg(test)]
mod tests {
    use super::{calculate_mcd43a4_ndvi, calibrate_mcd43a4_nbar, Mcd43a4Band};

    #[test]
    fn mcd43a4_maps_red_and_near_infrared_to_the_product_band_indices() {
        assert_eq!(Mcd43a4Band::Red.product_index(), 1);
        assert_eq!(Mcd43a4Band::NearInfrared.product_index(), 2);
    }

    #[test]
    fn mcd43a4_applies_nbar_scale_and_rejects_fill_and_out_of_range_samples() {
        assert_eq!(calibrate_mcd43a4_nbar(5000), Some(0.5));
        assert_eq!(calibrate_mcd43a4_nbar(32767), None);
        assert_eq!(calibrate_mcd43a4_nbar(-1), None);
    }

    #[test]
    fn mcd43a4_ndvi_uses_calibrated_red_and_nir_reflectance() {
        let ndvi = calculate_mcd43a4_ndvi(2000, 6000).unwrap();
        assert!((ndvi - 0.5).abs() < 1e-12);
    }

    #[test]
    fn mcd43a4_ndvi_rejects_fill_values_and_zero_reflectance_sum() {
        assert_eq!(calculate_mcd43a4_ndvi(32767, 6000), None);
        assert_eq!(calculate_mcd43a4_ndvi(0, 0), None);
    }
}

/// Failures while accumulating NDVI from decoded MCD43A4 red/NIR sample windows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mcd43a4NdviAccumulationError {
    MismatchedWindowLengths,
    CounterOverflow,
    NoValidPixels,
}

/// Bounded-memory statistics for a complete MCD43A4 scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mcd43a4NdviStatistics {
    valid_pixels: usize,
    no_data_pixels: usize,
    zero_reflectance_pixels: usize,
    minimum: f64,
    maximum: f64,
    mean: f64,
}

impl Mcd43a4NdviStatistics {
    pub fn valid_pixels(self) -> usize {
        self.valid_pixels
    }
    pub fn no_data_pixels(self) -> usize {
        self.no_data_pixels
    }
    pub fn zero_reflectance_pixels(self) -> usize {
        self.zero_reflectance_pixels
    }
    pub fn minimum(self) -> f64 {
        self.minimum
    }
    pub fn maximum(self) -> f64 {
        self.maximum
    }
    pub fn mean(self) -> f64 {
        self.mean
    }
}

/// Streaming accumulator; decoded windows can be released immediately after
/// push_window returns. It retains counters and running statistics only.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mcd43a4NdviAccumulator {
    valid_pixels: usize,
    no_data_pixels: usize,
    zero_reflectance_pixels: usize,
    minimum: Option<f64>,
    maximum: Option<f64>,
    mean: f64,
}

impl Mcd43a4NdviAccumulator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds aligned raw Red (band 1) and NIR (band 2) samples from one HDF4 SDS
    /// window. Invalid/fill samples are counted as NoData; valid zero-sum
    /// reflectance is tracked separately and never divided.
    pub fn push_window(
        &mut self,
        red_samples: &[i16],
        nir_samples: &[i16],
    ) -> Result<(), Mcd43a4NdviAccumulationError> {
        if red_samples.len() != nir_samples.len() {
            return Err(Mcd43a4NdviAccumulationError::MismatchedWindowLengths);
        }

        for (&red_raw, &nir_raw) in red_samples.iter().zip(nir_samples) {
            let Some(red) = calibrate_mcd43a4_nbar(red_raw) else {
                self.no_data_pixels = self
                    .no_data_pixels
                    .checked_add(1)
                    .ok_or(Mcd43a4NdviAccumulationError::CounterOverflow)?;
                continue;
            };
            let Some(nir) = calibrate_mcd43a4_nbar(nir_raw) else {
                self.no_data_pixels = self
                    .no_data_pixels
                    .checked_add(1)
                    .ok_or(Mcd43a4NdviAccumulationError::CounterOverflow)?;
                continue;
            };
            let denominator = red + nir;
            if denominator <= 0.0 {
                self.zero_reflectance_pixels = self
                    .zero_reflectance_pixels
                    .checked_add(1)
                    .ok_or(Mcd43a4NdviAccumulationError::CounterOverflow)?;
                continue;
            }

            let ndvi = (nir - red) / denominator;
            let next_count = self
                .valid_pixels
                .checked_add(1)
                .ok_or(Mcd43a4NdviAccumulationError::CounterOverflow)?;
            self.mean += (ndvi - self.mean) / next_count as f64;
            self.minimum = Some(self.minimum.map_or(ndvi, |value| value.min(ndvi)));
            self.maximum = Some(self.maximum.map_or(ndvi, |value| value.max(ndvi)));
            self.valid_pixels = next_count;
        }
        Ok(())
    }

    pub fn finish(self) -> Result<Mcd43a4NdviStatistics, Mcd43a4NdviAccumulationError> {
        if self.valid_pixels == 0 {
            return Err(Mcd43a4NdviAccumulationError::NoValidPixels);
        }
        Ok(Mcd43a4NdviStatistics {
            valid_pixels: self.valid_pixels,
            no_data_pixels: self.no_data_pixels,
            zero_reflectance_pixels: self.zero_reflectance_pixels,
            minimum: self.minimum.unwrap_or(self.mean),
            maximum: self.maximum.unwrap_or(self.mean),
            mean: self.mean,
        })
    }
}

#[cfg(test)]
mod accumulation_tests {
    use super::{Mcd43a4NdviAccumulationError as Error, Mcd43a4NdviAccumulator};

    #[test]
    fn accumulator_combines_windows_without_retaining_pixel_arrays() {
        let mut accumulator = Mcd43a4NdviAccumulator::new();
        accumulator
            .push_window(&[2000, 1000], &[6000, 3000])
            .unwrap();
        accumulator.push_window(&[3000], &[5000]).unwrap();

        let statistics = accumulator.finish().unwrap();
        assert_eq!(statistics.valid_pixels(), 3);
        assert_eq!(statistics.no_data_pixels(), 0);
        assert_eq!(statistics.zero_reflectance_pixels(), 0);
        assert!((statistics.minimum() - 0.25).abs() < 1e-12);
        assert!((statistics.maximum() - 0.5).abs() < 1e-12);
        assert!((statistics.mean() - (0.5 + 0.5 + 0.25) / 3.0).abs() < 1e-12);
    }

    #[test]
    fn accumulator_distinguishes_fill_samples_from_zero_reflectance() {
        let mut accumulator = Mcd43a4NdviAccumulator::new();
        accumulator
            .push_window(&[32767, 0, 2000], &[6000, 0, 6000])
            .unwrap();

        let statistics = accumulator.finish().unwrap();
        assert_eq!(statistics.valid_pixels(), 1);
        assert_eq!(statistics.no_data_pixels(), 1);
        assert_eq!(statistics.zero_reflectance_pixels(), 1);
        assert!((statistics.mean() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn accumulator_rejects_misaligned_red_and_nir_windows() {
        let mut accumulator = Mcd43a4NdviAccumulator::new();
        assert_eq!(
            accumulator.push_window(&[2000, 3000], &[6000]),
            Err(Error::MismatchedWindowLengths)
        );
    }

    #[test]
    fn accumulator_requires_at_least_one_valid_pixel() {
        let mut accumulator = Mcd43a4NdviAccumulator::new();
        accumulator.push_window(&[32767, 0], &[6000, 0]).unwrap();
        assert_eq!(accumulator.finish(), Err(Error::NoValidPixels));
    }
}
