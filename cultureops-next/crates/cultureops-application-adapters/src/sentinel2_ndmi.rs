//! Sentinel-2 NDMI calculation from aligned near-infrared and SWIR reflectance samples.

use cultureops_green_tech::{
    calculate_normalized_difference_moisture_index, SatelliteNdmiError, SatelliteNdmiProduct,
    SatelliteSceneEvidence,
};

use crate::{Sentinel2RasterBand, Sentinel2RasterGrid};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sentinel2NdmiError {
    UnexpectedBandIdentity,
    InvalidRasterWindow,
    MismatchedBandDimensions,
    MismatchedBandGrid,
    InvalidSpatialGrid,
    InvalidReflectance,
    StatisticsOverflow,
    NoValidPixels,
    InvalidProduct,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sentinel2NdmiStatistics {
    valid_pixels: usize,
    no_data_pixels: usize,
    minimum: f64,
    maximum: f64,
    mean: f64,
}

impl Sentinel2NdmiStatistics {
    pub fn valid_pixels(&self) -> usize {
        self.valid_pixels
    }
    pub fn no_data_pixels(&self) -> usize {
        self.no_data_pixels
    }
    pub fn minimum(&self) -> f64 {
        self.minimum
    }
    pub fn maximum(&self) -> f64 {
        self.maximum
    }
    pub fn mean(&self) -> f64 {
        self.mean
    }
}

/// Calculates NDMI from aligned Sentinel-2 B08 (NIR) and B11 (SWIR) samples.
///
/// Sentinel-2 B08 has a native 10 m resolution while B11 has a native 20 m
/// resolution. The caller must explicitly resample one band onto the other's
/// grid before calling this function. This adapter validates matching
/// dimensions and georeferencing; it never silently resamples pixels.
///
/// Missing pixels and zero-sum reflectance remain excluded from the statistics.
pub fn calculate_sentinel2_ndmi_from_bands(
    nir: &Sentinel2RasterBand,
    swir: &Sentinel2RasterBand,
) -> Result<Sentinel2NdmiStatistics, Sentinel2NdmiError> {
    if nir.asset_key() != "B08" || swir.asset_key() != "B11" {
        return Err(Sentinel2NdmiError::UnexpectedBandIdentity);
    }
    if nir.width() == 0 || nir.height() == 0 || swir.width() == 0 || swir.height() == 0 {
        return Err(Sentinel2NdmiError::InvalidRasterWindow);
    }
    let nir_count = nir
        .width()
        .checked_mul(nir.height())
        .ok_or(Sentinel2NdmiError::InvalidRasterWindow)?;
    let swir_count = swir
        .width()
        .checked_mul(swir.height())
        .ok_or(Sentinel2NdmiError::InvalidRasterWindow)?;
    if nir.samples().len() != nir_count || swir.samples().len() != swir_count {
        return Err(Sentinel2NdmiError::InvalidRasterWindow);
    }
    if nir.width() != swir.width() || nir.height() != swir.height() {
        return Err(Sentinel2NdmiError::MismatchedBandDimensions);
    }
    match (nir.grid(), swir.grid()) {
        (Some(nir_grid), Some(swir_grid)) => {
            if !valid_grid(nir_grid, nir.width(), nir.height())
                || !valid_grid(swir_grid, swir.width(), swir.height())
            {
                return Err(Sentinel2NdmiError::InvalidSpatialGrid);
            }
            let same_transform = nir_grid
                .transform()
                .iter()
                .zip(swir_grid.transform())
                .all(|(left, right)| (left - right).abs() <= 1e-9);
            if !nir_grid.crs().eq_ignore_ascii_case(swir_grid.crs()) || !same_transform {
                return Err(Sentinel2NdmiError::MismatchedBandGrid);
            }
        }
        (None, None) => {}
        _ => return Err(Sentinel2NdmiError::MismatchedBandGrid),
    }

    let mut valid_pixels = 0usize;
    let mut no_data_pixels = 0usize;
    let mut minimum = f64::INFINITY;
    let mut maximum = f64::NEG_INFINITY;
    let mut sum = 0.0_f64;

    for (nir_sample, swir_sample) in nir.samples().iter().zip(swir.samples()) {
        let (Some(nir_value), Some(swir_value)) = (nir_sample, swir_sample) else {
            no_data_pixels = no_data_pixels
                .checked_add(1)
                .ok_or(Sentinel2NdmiError::StatisticsOverflow)?;
            continue;
        };
        let index = match calculate_normalized_difference_moisture_index(*nir_value, *swir_value) {
            Ok(value) => value,
            Err(SatelliteNdmiError::ZeroReflectanceSum) => {
                no_data_pixels = no_data_pixels
                    .checked_add(1)
                    .ok_or(Sentinel2NdmiError::StatisticsOverflow)?;
                continue;
            }
            Err(_) => return Err(Sentinel2NdmiError::InvalidReflectance),
        };
        valid_pixels = valid_pixels
            .checked_add(1)
            .ok_or(Sentinel2NdmiError::StatisticsOverflow)?;
        sum += index;
        if !sum.is_finite() {
            return Err(Sentinel2NdmiError::StatisticsOverflow);
        }
        minimum = minimum.min(index);
        maximum = maximum.max(index);
    }

    if valid_pixels == 0 {
        return Err(Sentinel2NdmiError::NoValidPixels);
    }
    Ok(Sentinel2NdmiStatistics {
        valid_pixels,
        no_data_pixels,
        minimum,
        maximum,
        mean: sum / valid_pixels as f64,
    })
}

/// Binds calculated raster statistics to the exact Sentinel-2 scene and B08/B11 assets.
pub fn build_sentinel2_ndmi_product_from_statistics(
    evidence: &SatelliteSceneEvidence,
    statistics: &Sentinel2NdmiStatistics,
) -> Result<SatelliteNdmiProduct, Sentinel2NdmiError> {
    SatelliteNdmiProduct::new(
        evidence,
        "B08",
        "B11",
        statistics.valid_pixels(),
        statistics.no_data_pixels(),
        statistics.minimum(),
        statistics.maximum(),
        statistics.mean(),
    )
    .map_err(|_| Sentinel2NdmiError::InvalidProduct)
}

fn valid_grid(grid: &Sentinel2RasterGrid, width: usize, height: usize) -> bool {
    if grid.crs().trim().is_empty() || !grid.transform().iter().all(|value| value.is_finite()) {
        return false;
    }
    let transform = grid.transform();
    let determinant = transform[0] * transform[4] - transform[1] * transform[3];
    determinant.is_finite() && determinant.abs() > f64::EPSILON && width > 0 && height > 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sentinel2RasterGrid;
    use cultureops_green_tech::{EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteScene};

    fn evidence() -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            "sentinel-ndmi-scene",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_000_000,
            Some(2.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/sentinel-ndmi-scene",
        )
        .unwrap();
        SatelliteSceneEvidence::new(
            scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B08",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B11",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
            ],
        )
        .unwrap()
    }

    #[test]
    fn aligned_b08_b11_samples_produce_ndmi_statistics_and_scene_product() {
        let grid = Sentinel2RasterGrid::new(
            "EPSG:32631",
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_000_000.0],
        );
        let nir = Sentinel2RasterBand::new_georeferenced(
            "B08",
            2,
            2,
            vec![Some(0.6), Some(0.4), None, Some(0.2)],
            grid.clone(),
        );
        let swir = Sentinel2RasterBand::new_georeferenced(
            "B11",
            2,
            2,
            vec![Some(0.2), Some(0.4), Some(0.1), Some(0.1)],
            grid,
        );
        let stats = calculate_sentinel2_ndmi_from_bands(&nir, &swir).unwrap();
        assert_eq!(stats.valid_pixels(), 3);
        assert_eq!(stats.no_data_pixels(), 1);
        assert!((stats.mean() - (0.5 + 0.0 + (1.0 / 3.0)) / 3.0).abs() < 1e-12);
        let product = build_sentinel2_ndmi_product_from_statistics(&evidence(), &stats).unwrap();
        assert_eq!(product.nir_asset_key(), "B08");
        assert_eq!(product.swir_asset_key(), "B11");
        assert_eq!(product.valid_pixels(), 3);
    }

    #[test]
    fn ndmi_rejects_wrong_band_identity_and_misaligned_grids() {
        let nir = Sentinel2RasterBand::new("B04", 1, 1, vec![Some(0.5)]);
        let swir = Sentinel2RasterBand::new("B11", 1, 1, vec![Some(0.2)]);
        assert_eq!(
            calculate_sentinel2_ndmi_from_bands(&nir, &swir),
            Err(Sentinel2NdmiError::UnexpectedBandIdentity)
        );
        let nir = Sentinel2RasterBand::new_georeferenced(
            "B08",
            1,
            1,
            vec![Some(0.5)],
            Sentinel2RasterGrid::new(
                "EPSG:32631",
                [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_000_000.0],
            ),
        );
        let swir = Sentinel2RasterBand::new_georeferenced(
            "B11",
            1,
            1,
            vec![Some(0.2)],
            Sentinel2RasterGrid::new(
                "EPSG:32631",
                [20.0, 0.0, 500_000.0, 0.0, -20.0, 4_000_000.0],
            ),
        );
        assert_eq!(
            calculate_sentinel2_ndmi_from_bands(&nir, &swir),
            Err(Sentinel2NdmiError::MismatchedBandGrid)
        );
    }
}
