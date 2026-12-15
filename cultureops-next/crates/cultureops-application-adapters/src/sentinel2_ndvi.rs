//! Tests for Sentinel-2 surface-reflectance NDVI processing.

#[cfg(test)]
mod tests {
    use super::{calculate_sentinel2_ndvi, Sentinel2NdviError};

    #[test]
    fn calculates_ndvi_statistics_from_aligned_red_and_nir_samples() {
        let samples = [
            (Some(0.2), Some(0.6)),
            (Some(0.1), Some(0.3)),
            (Some(0.2), Some(0.2)),
        ];

        let result = calculate_sentinel2_ndvi(&samples).unwrap();

        assert_eq!(result.valid_pixels(), 3);
        assert_eq!(result.no_data_pixels(), 0);
        assert_eq!(result.zero_reflectance_pixels(), 0);
        assert!((result.minimum() - 0.0).abs() < 1e-12);
        assert!((result.maximum() - 0.5).abs() < 1e-12);
        assert!((result.mean() - (1.0 / 3.0)).abs() < 1e-12);
    }

    #[test]
    fn excludes_missing_and_zero_sum_pixels_without_fabricating_ndvi() {
        let samples = [
            (Some(0.2), Some(0.6)),
            (None, Some(0.4)),
            (Some(0.0), Some(0.0)),
            (Some(0.1), None),
        ];

        let result = calculate_sentinel2_ndvi(&samples).unwrap();

        assert_eq!(result.valid_pixels(), 1);
        assert_eq!(result.no_data_pixels(), 2);
        assert_eq!(result.zero_reflectance_pixels(), 1);
        assert!((result.mean() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn rejects_negative_or_non_finite_reflectance() {
        for invalid in [-0.01, f64::NAN, f64::INFINITY] {
            let samples = [(Some(invalid), Some(0.4))];
            assert_eq!(
                calculate_sentinel2_ndvi(&samples),
                Err(Sentinel2NdviError::InvalidReflectance)
            );
        }
    }

    #[test]
    fn rejects_an_image_window_without_any_valid_ndvi_pixel() {
        let samples = [(None, Some(0.4)), (Some(0.0), Some(0.0))];
        assert_eq!(
            calculate_sentinel2_ndvi(&samples),
            Err(Sentinel2NdviError::NoValidPixels)
        );
    }
}
