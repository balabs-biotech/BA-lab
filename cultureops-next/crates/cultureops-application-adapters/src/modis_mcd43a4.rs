//! MCD43A4 NBAR reflectance calibration and vegetation-index contract.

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
