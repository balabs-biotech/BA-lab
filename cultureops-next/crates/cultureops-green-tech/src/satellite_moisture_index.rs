//! Reproducible satellite moisture-index summaries derived from source-band assets.

use crate::SatelliteSceneEvidence;

/// Stable processing identifier for the Sentinel-2 NDMI summary contract.
pub const SATELLITE_NDMI_ALGORITHM_VERSION: &str = "ndmi-v1";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SatelliteNdmiError {
    UnknownBandAsset,
    DuplicateBandAsset,
    NoValidPixels,
    PixelCountOverflow,
    InvalidStatistics,
    InvalidReflectance,
    ZeroReflectanceSum,
}

/// Normalized Difference Moisture Index: (NIR - SWIR) / (NIR + SWIR).
///
/// This is a canopy/vegetation water-content proxy, not a direct soil-moisture
/// measurement. Reflectance may use any consistent positive scale.
pub fn calculate_normalized_difference_moisture_index(
    nir_reflectance: f64,
    swir_reflectance: f64,
) -> Result<f64, SatelliteNdmiError> {
    if !nir_reflectance.is_finite()
        || !swir_reflectance.is_finite()
        || nir_reflectance < 0.0
        || swir_reflectance < 0.0
    {
        return Err(SatelliteNdmiError::InvalidReflectance);
    }
    let scale = nir_reflectance.max(swir_reflectance);
    if scale == 0.0 {
        return Err(SatelliteNdmiError::ZeroReflectanceSum);
    }
    let nir_scaled = nir_reflectance / scale;
    let swir_scaled = swir_reflectance / scale;
    Ok((nir_scaled - swir_scaled) / (nir_scaled + swir_scaled))
}

/// NDMI summary tied to the exact scene and NIR/SWIR assets used by the
/// raster-processing layer. Raster bytes remain in blob storage.
#[derive(Clone, Debug, PartialEq)]
pub struct SatelliteNdmiProduct {
    scene_id: String,
    acquired_at: i64,
    provider: crate::EnvironmentalProvider,
    collection: String,
    bbox_wgs84: [f64; 4],
    nir_asset_key: String,
    swir_asset_key: String,
    valid_pixels: usize,
    no_data_pixels: usize,
    minimum: f64,
    maximum: f64,
    mean: f64,
    algorithm_version: &'static str,
}

impl SatelliteNdmiProduct {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        evidence: &SatelliteSceneEvidence,
        nir_asset_key: impl Into<String>,
        swir_asset_key: impl Into<String>,
        valid_pixels: usize,
        no_data_pixels: usize,
        minimum: f64,
        maximum: f64,
        mean: f64,
    ) -> Result<Self, SatelliteNdmiError> {
        let nir_asset_key = nir_asset_key.into();
        let swir_asset_key = swir_asset_key.into();
        if nir_asset_key == swir_asset_key {
            return Err(SatelliteNdmiError::DuplicateBandAsset);
        }
        let has_asset = |key: &str| evidence.assets().iter().any(|asset| asset.key() == key);
        if !has_asset(&nir_asset_key) || !has_asset(&swir_asset_key) {
            return Err(SatelliteNdmiError::UnknownBandAsset);
        }
        if valid_pixels == 0 {
            return Err(SatelliteNdmiError::NoValidPixels);
        }
        valid_pixels
            .checked_add(no_data_pixels)
            .ok_or(SatelliteNdmiError::PixelCountOverflow)?;
        if !minimum.is_finite()
            || !maximum.is_finite()
            || !mean.is_finite()
            || minimum < -1.0
            || maximum > 1.0
            || minimum > mean
            || mean > maximum
        {
            return Err(SatelliteNdmiError::InvalidStatistics);
        }

        Ok(Self {
            scene_id: evidence.scene().id().as_str().to_owned(),
            acquired_at: evidence.scene().acquired_at(),
            provider: evidence.scene().provider(),
            collection: evidence.scene().collection().to_owned(),
            bbox_wgs84: evidence.scene().bbox_wgs84(),
            nir_asset_key,
            swir_asset_key,
            valid_pixels,
            no_data_pixels,
            minimum,
            maximum,
            mean,
            algorithm_version: SATELLITE_NDMI_ALGORITHM_VERSION,
        })
    }

    pub fn scene_id(&self) -> &str {
        &self.scene_id
    }
    pub fn acquired_at(&self) -> i64 {
        self.acquired_at
    }
    pub fn provider(&self) -> crate::EnvironmentalProvider {
        self.provider
    }
    pub fn collection(&self) -> &str {
        &self.collection
    }
    pub fn bbox_wgs84(&self) -> [f64; 4] {
        self.bbox_wgs84
    }
    pub fn nir_asset_key(&self) -> &str {
        &self.nir_asset_key
    }
    pub fn swir_asset_key(&self) -> &str {
        &self.swir_asset_key
    }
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
    pub fn algorithm_version(&self) -> &'static str {
        self.algorithm_version
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteScene};

    fn evidence() -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            "scene-ndmi-1",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_000_000,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/scene-ndmi-1",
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
    fn ndmi_uses_nir_and_swir_reflectance_and_is_scale_invariant() {
        let value = calculate_normalized_difference_moisture_index(0.6, 0.2).unwrap();
        let scaled = calculate_normalized_difference_moisture_index(6000.0, 2000.0).unwrap();
        assert!((value - 0.5).abs() < 1e-12);
        assert!((value - scaled).abs() < 1e-12);
        let large = calculate_normalized_difference_moisture_index(9.0e307, 1.0e307).unwrap();
        assert!((large - 0.8).abs() < 1e-12);
    }

    #[test]
    fn ndmi_rejects_invalid_and_zero_reflectance_inputs() {
        assert_eq!(
            calculate_normalized_difference_moisture_index(f64::NAN, 0.2),
            Err(SatelliteNdmiError::InvalidReflectance)
        );
        assert_eq!(
            calculate_normalized_difference_moisture_index(-0.1, 0.2),
            Err(SatelliteNdmiError::InvalidReflectance)
        );
        assert_eq!(
            calculate_normalized_difference_moisture_index(0.0, 0.0),
            Err(SatelliteNdmiError::ZeroReflectanceSum)
        );
    }

    #[test]
    fn ndmi_product_retains_scene_and_band_provenance() {
        let product =
            SatelliteNdmiProduct::new(&evidence(), "B08", "B11", 80, 10, -0.4, 0.7, 0.25).unwrap();
        assert_eq!(product.scene_id(), "scene-ndmi-1");
        assert_eq!(product.nir_asset_key(), "B08");
        assert_eq!(product.swir_asset_key(), "B11");
        assert_eq!(product.valid_pixels(), 80);
        assert_eq!(product.no_data_pixels(), 10);
        assert_eq!(product.mean(), 0.25);
        assert_eq!(product.algorithm_version(), "ndmi-v1");
    }

    #[test]
    fn ndmi_product_rejects_missing_bands_and_invalid_statistics() {
        assert_eq!(
            SatelliteNdmiProduct::new(&evidence(), "B08", "B12", 1, 0, 0.0, 0.2, 0.1),
            Err(SatelliteNdmiError::UnknownBandAsset)
        );
        assert_eq!(
            SatelliteNdmiProduct::new(&evidence(), "B08", "B11", 1, 0, -0.2, 1.1, 0.1),
            Err(SatelliteNdmiError::InvalidStatistics)
        );
    }
}
