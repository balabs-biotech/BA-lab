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
    InvalidTemporalComparison,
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

/// Comparable change between two compatible NDMI acquisitions.
/// Positive deltas mean the later scene has a higher NDMI summary.
#[derive(Clone, Debug, PartialEq)]
pub struct SatelliteNdmiTemporalChange {
    earlier_scene_id: String,
    later_scene_id: String,
    elapsed_seconds: i64,
    minimum_delta: f64,
    maximum_delta: f64,
    mean_delta: f64,
}

impl SatelliteNdmiTemporalChange {
    pub fn earlier_scene_id(&self) -> &str {
        &self.earlier_scene_id
    }
    pub fn later_scene_id(&self) -> &str {
        &self.later_scene_id
    }
    pub fn elapsed_seconds(&self) -> i64 {
        self.elapsed_seconds
    }
    pub fn minimum_delta(&self) -> f64 {
        self.minimum_delta
    }
    pub fn maximum_delta(&self) -> f64 {
        self.maximum_delta
    }
    pub fn mean_delta(&self) -> f64 {
        self.mean_delta
    }
}

/// Compares NDMI summaries only when source bands, scene coverage, provider,
/// collection and algorithm version match. This is a canopy-water proxy trend,
/// not a direct soil-moisture or irrigation recommendation.
pub fn compare_ndmi_products(
    earlier: &SatelliteNdmiProduct,
    later: &SatelliteNdmiProduct,
) -> Result<SatelliteNdmiTemporalChange, SatelliteNdmiError> {
    if earlier.nir_asset_key != later.nir_asset_key
        || earlier.swir_asset_key != later.swir_asset_key
        || earlier.provider != later.provider
        || earlier.collection != later.collection
        || earlier.bbox_wgs84 != later.bbox_wgs84
        || earlier.algorithm_version != later.algorithm_version
    {
        return Err(SatelliteNdmiError::InvalidTemporalComparison);
    }
    let elapsed_seconds = later
        .acquired_at
        .checked_sub(earlier.acquired_at)
        .filter(|elapsed| *elapsed > 0)
        .ok_or(SatelliteNdmiError::InvalidTemporalComparison)?;
    Ok(SatelliteNdmiTemporalChange {
        earlier_scene_id: earlier.scene_id.clone(),
        later_scene_id: later.scene_id.clone(),
        elapsed_seconds,
        minimum_delta: later.minimum - earlier.minimum,
        maximum_delta: later.maximum - earlier.maximum,
        mean_delta: later.mean - earlier.mean,
    })
}

/// Statistical summary of a chronological, spatially comparable NDMI series.
#[derive(Clone, Debug, PartialEq)]
pub struct SatelliteNdmiTrend {
    first_scene_id: String,
    last_scene_id: String,
    sample_count: usize,
    elapsed_seconds: i64,
    start_mean_ndmi: f64,
    end_mean_ndmi: f64,
    net_mean_delta: f64,
    mean_delta_per_day: f64,
    minimum_observed_mean: f64,
    maximum_observed_mean: f64,
}

impl SatelliteNdmiTrend {
    pub fn first_scene_id(&self) -> &str {
        &self.first_scene_id
    }
    pub fn last_scene_id(&self) -> &str {
        &self.last_scene_id
    }
    pub fn sample_count(&self) -> usize {
        self.sample_count
    }
    pub fn elapsed_seconds(&self) -> i64 {
        self.elapsed_seconds
    }
    pub fn start_mean_ndmi(&self) -> f64 {
        self.start_mean_ndmi
    }
    pub fn end_mean_ndmi(&self) -> f64 {
        self.end_mean_ndmi
    }
    pub fn net_mean_delta(&self) -> f64 {
        self.net_mean_delta
    }
    pub fn mean_delta_per_day(&self) -> f64 {
        self.mean_delta_per_day
    }
    pub fn minimum_observed_mean(&self) -> f64 {
        self.minimum_observed_mean
    }
    pub fn maximum_observed_mean(&self) -> f64 {
        self.maximum_observed_mean
    }
}

/// Summarizes NDMI acquisitions without mixing providers, footprints or band mappings.
pub fn summarize_ndmi_trend(
    products: &[SatelliteNdmiProduct],
) -> Result<SatelliteNdmiTrend, SatelliteNdmiError> {
    if products.len() < 2 {
        return Err(SatelliteNdmiError::InvalidTemporalComparison);
    }
    for pair in products.windows(2) {
        compare_ndmi_products(&pair[0], &pair[1])?;
    }
    let first = products
        .first()
        .ok_or(SatelliteNdmiError::InvalidTemporalComparison)?;
    let last = products
        .last()
        .ok_or(SatelliteNdmiError::InvalidTemporalComparison)?;
    let elapsed_seconds = last
        .acquired_at
        .checked_sub(first.acquired_at)
        .filter(|elapsed| *elapsed > 0)
        .ok_or(SatelliteNdmiError::InvalidTemporalComparison)?;
    let points = products
        .iter()
        .map(|product| {
            (
                (product.acquired_at - first.acquired_at) as f64 / 86_400.0,
                product.mean,
            )
        })
        .collect::<Vec<_>>();
    let count = points.len() as f64;
    let mean_x = points.iter().map(|(x, _)| x).sum::<f64>() / count;
    let mean_y = points.iter().map(|(_, y)| y).sum::<f64>() / count;
    let covariance = points
        .iter()
        .map(|(x, y)| (x - mean_x) * (y - mean_y))
        .sum::<f64>();
    let variance = points
        .iter()
        .map(|(x, _)| (x - mean_x).powi(2))
        .sum::<f64>();
    let mean_delta_per_day = covariance / variance;
    let minimum_observed_mean = products
        .iter()
        .map(|product| product.mean)
        .fold(f64::INFINITY, f64::min);
    let maximum_observed_mean = products
        .iter()
        .map(|product| product.mean)
        .fold(f64::NEG_INFINITY, f64::max);
    Ok(SatelliteNdmiTrend {
        first_scene_id: first.scene_id.clone(),
        last_scene_id: last.scene_id.clone(),
        sample_count: products.len(),
        elapsed_seconds,
        start_mean_ndmi: first.mean,
        end_mean_ndmi: last.mean,
        net_mean_delta: last.mean - first.mean,
        mean_delta_per_day,
        minimum_observed_mean,
        maximum_observed_mean,
    })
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
    fn ndmi_trend_requires_comparable_chronological_acquisitions_and_reports_regression() {
        let first_evidence = evidence();
        let first =
            SatelliteNdmiProduct::new(&first_evidence, "B08", "B11", 80, 10, -0.4, 0.7, 0.2)
                .unwrap();
        let second_scene = SatelliteScene::new(
            "scene-ndmi-trend-second",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_086_400,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/scene-ndmi-trend-second",
        )
        .unwrap();
        let second_evidence =
            SatelliteSceneEvidence::new(second_scene, first_evidence.assets().to_vec()).unwrap();
        let second =
            SatelliteNdmiProduct::new(&second_evidence, "B08", "B11", 80, 10, -0.4, 0.7, 0.3)
                .unwrap();
        let trend = summarize_ndmi_trend(&[first.clone(), second.clone()]).unwrap();
        assert_eq!(trend.first_scene_id(), "scene-ndmi-1");
        assert_eq!(trend.last_scene_id(), "scene-ndmi-trend-second");
        assert_eq!(trend.sample_count(), 2);
        assert_eq!(trend.elapsed_seconds(), 86_400);
        assert!((trend.mean_delta_per_day() - 0.1).abs() < 1e-12);
        assert!(summarize_ndmi_trend(std::slice::from_ref(&first)).is_err());
        assert!(summarize_ndmi_trend(&[second, first]).is_err());
    }

    #[test]
    fn ndmi_temporal_comparison_reports_signed_change_for_compatible_scenes() {
        let earlier_evidence = evidence();
        let earlier =
            SatelliteNdmiProduct::new(&earlier_evidence, "B08", "B11", 80, 10, -0.4, 0.7, 0.25)
                .unwrap();
        let later_scene = SatelliteScene::new(
            "scene-ndmi-later",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_900_000_000,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/scene-ndmi-later",
        )
        .unwrap();
        let later_evidence =
            SatelliteSceneEvidence::new(later_scene, earlier_evidence.assets().to_vec()).unwrap();
        let later =
            SatelliteNdmiProduct::new(&later_evidence, "B08", "B11", 75, 15, -0.2, 0.8, 0.40)
                .unwrap();
        let change = compare_ndmi_products(&earlier, &later).unwrap();
        assert_eq!(change.earlier_scene_id(), "scene-ndmi-1");
        assert_eq!(change.later_scene_id(), "scene-ndmi-later");
        assert_eq!(change.elapsed_seconds(), 100_000_000);
        assert!((change.mean_delta() - 0.15).abs() < 1e-12);
    }

    #[test]
    fn ndmi_temporal_comparison_rejects_incompatible_or_non_chronological_scenes() {
        let earlier_evidence = evidence();
        let earlier =
            SatelliteNdmiProduct::new(&earlier_evidence, "B08", "B11", 80, 10, -0.4, 0.7, 0.25)
                .unwrap();
        assert_eq!(
            compare_ndmi_products(&earlier, &earlier),
            Err(SatelliteNdmiError::InvalidTemporalComparison)
        );
        let later_scene = SatelliteScene::new(
            "scene-ndmi-other-coverage",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_900_000_000,
            Some(4.0),
            [-2.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/scene-ndmi-other-coverage",
        )
        .unwrap();
        let later_evidence =
            SatelliteSceneEvidence::new(later_scene, earlier_evidence.assets().to_vec()).unwrap();
        let later =
            SatelliteNdmiProduct::new(&later_evidence, "B08", "B11", 80, 10, -0.3, 0.8, 0.3)
                .unwrap();
        assert_eq!(
            compare_ndmi_products(&earlier, &later),
            Err(SatelliteNdmiError::InvalidTemporalComparison)
        );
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
