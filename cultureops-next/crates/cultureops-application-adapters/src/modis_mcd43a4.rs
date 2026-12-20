//! MCD43A4 Nadir BRDF-Adjusted Reflectance (NBAR) helpers.
//!
//! This module handles the product's native packed reflectance samples only.
//! HDF4 container decoding and extraction of the Nadir_Reflectance SDS remain
//! the responsibility of a platform-specific raster adapter.

/// Spectral bands in the MCD43A4 Nadir_Reflectance SDS (one-based product index).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mcd43a4Band {
    Blue,
    Red,
    NearInfrared,
    Green,
    ShortwaveInfrared1,
    ShortwaveInfrared2,
    ShortwaveInfrared3,
}

impl Mcd43a4Band {
    /// Returns the one-based band index in the product's seven-band dimension.
    pub const fn product_index(self) -> usize {
        match self {
            Self::Blue => 1,
            Self::Red => 2,
            Self::NearInfrared => 3,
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

/// Calculates NDVI from the MCD43A4 Red (band 2) and NIR (band 3) raw samples.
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
        assert_eq!(Mcd43a4Band::Red.product_index(), 2);
        assert_eq!(Mcd43a4Band::NearInfrared.product_index(), 3);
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
