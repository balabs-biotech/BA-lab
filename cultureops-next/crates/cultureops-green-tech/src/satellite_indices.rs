//! Validated derived products calculated from satellite scene assets.

use crate::SatelliteSceneEvidence;

/// Validation failures for a derived satellite NDVI product.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SatelliteNdviError {
    UnknownBandAsset,
    DuplicateBandAsset,
    NoValidPixels,
    PixelCountOverflow,
    InvalidStatistics,
    InvalidTemporalComparison,
    InsufficientTemporalSamples,
}

/// Stable processing identifier for the current NDVI calculation contract.
pub const SATELLITE_NDVI_ALGORITHM_VERSION: &str = "ndvi-v1";

/// NDVI summary tied to the exact scene and source-band assets used to derive it.
/// Raster bytes remain in the blob store; this record stores reproducible provenance
/// and summary statistics only.
#[derive(Clone, Debug, PartialEq)]
pub struct SatelliteNdviProduct {
    scene_id: String,
    acquired_at: i64,
    provider: crate::EnvironmentalProvider,
    collection: String,
    bbox_wgs84: [f64; 4],
    red_asset_key: String,
    nir_asset_key: String,
    red_band_id: String,
    nir_band_id: String,
    valid_pixels: usize,
    no_data_pixels: usize,
    zero_reflectance_pixels: usize,
    minimum: f64,
    maximum: f64,
    mean: f64,
    algorithm_version: &'static str,
}

impl SatelliteNdviProduct {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        evidence: &SatelliteSceneEvidence,
        red_asset_key: impl Into<String>,
        nir_asset_key: impl Into<String>,
        valid_pixels: usize,
        no_data_pixels: usize,
        zero_reflectance_pixels: usize,
        minimum: f64,
        maximum: f64,
        mean: f64,
    ) -> Result<Self, SatelliteNdviError> {
        let red_asset_key = red_asset_key.into();
        let nir_asset_key = nir_asset_key.into();
        if red_asset_key == nir_asset_key {
            return Err(SatelliteNdviError::DuplicateBandAsset);
        }
        Self::new_with_band_provenance(
            evidence,
            red_asset_key.clone(),
            nir_asset_key.clone(),
            red_asset_key,
            nir_asset_key,
            valid_pixels,
            no_data_pixels,
            zero_reflectance_pixels,
            minimum,
            maximum,
            mean,
        )
    }

    /// Builds a product when both spectral bands are stored in one physical
    /// source asset, as with the MCD43A4 HDF4 Nadir_Reflectance SDS.
    #[allow(clippy::too_many_arguments)]
    pub fn new_from_shared_asset(
        evidence: &SatelliteSceneEvidence,
        asset_key: impl Into<String>,
        red_band_id: impl Into<String>,
        nir_band_id: impl Into<String>,
        valid_pixels: usize,
        no_data_pixels: usize,
        zero_reflectance_pixels: usize,
        minimum: f64,
        maximum: f64,
        mean: f64,
    ) -> Result<Self, SatelliteNdviError> {
        let asset_key = asset_key.into();
        let red_band_id = red_band_id.into();
        let nir_band_id = nir_band_id.into();
        if red_band_id == nir_band_id {
            return Err(SatelliteNdviError::DuplicateBandAsset);
        }
        Self::new_with_band_provenance(
            evidence,
            asset_key.clone(),
            asset_key,
            red_band_id,
            nir_band_id,
            valid_pixels,
            no_data_pixels,
            zero_reflectance_pixels,
            minimum,
            maximum,
            mean,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn new_with_band_provenance(
        evidence: &SatelliteSceneEvidence,
        red_asset_key: String,
        nir_asset_key: String,
        red_band_id: String,
        nir_band_id: String,
        valid_pixels: usize,
        no_data_pixels: usize,
        zero_reflectance_pixels: usize,
        minimum: f64,
        maximum: f64,
        mean: f64,
    ) -> Result<Self, SatelliteNdviError> {
        let has_asset = |key: &str| evidence.assets().iter().any(|asset| asset.key() == key);
        if !has_asset(&red_asset_key) || !has_asset(&nir_asset_key) {
            return Err(SatelliteNdviError::UnknownBandAsset);
        }
        if valid_pixels == 0 {
            return Err(SatelliteNdviError::NoValidPixels);
        }
        valid_pixels
            .checked_add(no_data_pixels)
            .and_then(|count| count.checked_add(zero_reflectance_pixels))
            .ok_or(SatelliteNdviError::PixelCountOverflow)?;
        if !minimum.is_finite()
            || !maximum.is_finite()
            || !mean.is_finite()
            || minimum < -1.0
            || maximum > 1.0
            || minimum > mean
            || mean > maximum
        {
            return Err(SatelliteNdviError::InvalidStatistics);
        }

        Ok(Self {
            scene_id: evidence.scene().id().as_str().to_owned(),
            acquired_at: evidence.scene().acquired_at(),
            provider: evidence.scene().provider(),
            collection: evidence.scene().collection().to_owned(),
            bbox_wgs84: evidence.scene().bbox_wgs84(),
            red_asset_key,
            nir_asset_key,
            red_band_id,
            nir_band_id,
            valid_pixels,
            no_data_pixels,
            zero_reflectance_pixels,
            minimum,
            maximum,
            mean,
            algorithm_version: SATELLITE_NDVI_ALGORITHM_VERSION,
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
    /// Geographic extent [west, south, east, north] of the source scene.
    pub fn bbox_wgs84(&self) -> [f64; 4] {
        self.bbox_wgs84
    }
    pub fn red_asset_key(&self) -> &str {
        &self.red_asset_key
    }
    pub fn nir_asset_key(&self) -> &str {
        &self.nir_asset_key
    }
    pub fn red_band_id(&self) -> &str {
        &self.red_band_id
    }
    pub fn nir_band_id(&self) -> &str {
        &self.nir_band_id
    }
    pub fn valid_pixels(&self) -> usize {
        self.valid_pixels
    }
    pub fn no_data_pixels(&self) -> usize {
        self.no_data_pixels
    }
    pub fn zero_reflectance_pixels(&self) -> usize {
        self.zero_reflectance_pixels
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

/// A summary-level change between two strictly ordered NDVI acquisitions.
/// This is not a pixel-wise raster difference: source rasters are not held here.
#[derive(Clone, Debug, PartialEq)]
pub struct SatelliteNdviTemporalChange {
    earlier_scene_id: String,
    later_scene_id: String,
    elapsed_seconds: i64,
    minimum_delta: f64,
    maximum_delta: f64,
    mean_delta: f64,
    valid_pixel_delta: i128,
    no_data_pixel_delta: i128,
    zero_reflectance_pixel_delta: i128,
}

impl SatelliteNdviTemporalChange {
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
    pub fn valid_pixel_delta(&self) -> i128 {
        self.valid_pixel_delta
    }
    pub fn no_data_pixel_delta(&self) -> i128 {
        self.no_data_pixel_delta
    }
    pub fn zero_reflectance_pixel_delta(&self) -> i128 {
        self.zero_reflectance_pixel_delta
    }
}

/// Compares aggregate NDVI statistics; positive deltas mean the later summary is higher.
pub fn compare_ndvi_products(
    earlier: &SatelliteNdviProduct,
    later: &SatelliteNdviProduct,
) -> Result<SatelliteNdviTemporalChange, SatelliteNdviError> {
    if earlier.red_asset_key != later.red_asset_key
        || earlier.nir_asset_key != later.nir_asset_key
        || earlier.red_band_id != later.red_band_id
        || earlier.nir_band_id != later.nir_band_id
        || earlier.provider != later.provider
        || earlier.collection != later.collection
        || earlier.bbox_wgs84 != later.bbox_wgs84
        || earlier.algorithm_version != later.algorithm_version
    {
        return Err(SatelliteNdviError::InvalidTemporalComparison);
    }

    let elapsed_seconds = later
        .acquired_at
        .checked_sub(earlier.acquired_at)
        .filter(|elapsed| *elapsed > 0)
        .ok_or(SatelliteNdviError::InvalidTemporalComparison)?;
    Ok(SatelliteNdviTemporalChange {
        earlier_scene_id: earlier.scene_id.clone(),
        later_scene_id: later.scene_id.clone(),
        elapsed_seconds,
        minimum_delta: later.minimum - earlier.minimum,
        maximum_delta: later.maximum - earlier.maximum,
        mean_delta: later.mean - earlier.mean,
        valid_pixel_delta: later.valid_pixels as i128 - earlier.valid_pixels as i128,
        no_data_pixel_delta: later.no_data_pixels as i128 - earlier.no_data_pixels as i128,
        zero_reflectance_pixel_delta: later.zero_reflectance_pixels as i128
            - earlier.zero_reflectance_pixels as i128,
    })
}

/// A statistical trend over compatible, strictly chronological NDVI summaries.
/// The slope is a linear-regression estimate in mean-NDVI units per day; it is
/// an observation trend, not a claim about ecological cause or ground truth.
#[derive(Clone, Debug, PartialEq)]
pub struct SatelliteNdviTrend {
    first_scene_id: String,
    last_scene_id: String,
    sample_count: usize,
    elapsed_seconds: i64,
    start_mean_ndvi: f64,
    end_mean_ndvi: f64,
    net_mean_delta: f64,
    mean_delta_per_day: f64,
    minimum_observed_mean: f64,
    maximum_observed_mean: f64,
}

impl SatelliteNdviTrend {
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
    pub fn start_mean_ndvi(&self) -> f64 {
        self.start_mean_ndvi
    }
    pub fn end_mean_ndvi(&self) -> f64 {
        self.end_mean_ndvi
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

/// Summarizes a chronological series of comparable NDVI products.
/// At least two acquisitions are required; incompatible scenes or non-increasing
/// acquisition times are rejected rather than silently sorted or mixed.
pub fn summarize_ndvi_trend(
    products: &[SatelliteNdviProduct],
) -> Result<SatelliteNdviTrend, SatelliteNdviError> {
    if products.len() < 2 {
        return Err(SatelliteNdviError::InsufficientTemporalSamples);
    }
    for pair in products.windows(2) {
        compare_ndvi_products(&pair[0], &pair[1])?;
    }

    let first = products
        .first()
        .ok_or(SatelliteNdviError::InsufficientTemporalSamples)?;
    let last = products
        .last()
        .ok_or(SatelliteNdviError::InsufficientTemporalSamples)?;
    let elapsed_seconds = last
        .acquired_at
        .checked_sub(first.acquired_at)
        .filter(|elapsed| *elapsed > 0)
        .ok_or(SatelliteNdviError::InvalidTemporalComparison)?;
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
    let start_mean_ndvi = first.mean;
    let end_mean_ndvi = last.mean;
    let minimum_observed_mean = products
        .iter()
        .map(|product| product.mean)
        .fold(f64::INFINITY, f64::min);
    let maximum_observed_mean = products
        .iter()
        .map(|product| product.mean)
        .fold(f64::NEG_INFINITY, f64::max);

    Ok(SatelliteNdviTrend {
        first_scene_id: first.scene_id.clone(),
        last_scene_id: last.scene_id.clone(),
        sample_count: products.len(),
        elapsed_seconds,
        start_mean_ndvi,
        end_mean_ndvi,
        net_mean_delta: end_mean_ndvi - start_mean_ndvi,
        mean_delta_per_day,
        minimum_observed_mean,
        maximum_observed_mean,
    })
}

// Tests for durable Sentinel-2 vegetation-index products.

#[cfg(test)]
mod tests {
    use super::{SatelliteNdviError, SatelliteNdviProduct};
    use crate::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteScene, SatelliteSceneEvidence,
    };

    fn evidence() -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            "scene-ndvi-1",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_000_000,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/scene-ndvi-1",
        )
        .unwrap();
        SatelliteSceneEvidence::new(
            scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B04",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B08",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
            ],
        )
        .unwrap()
    }

    #[test]
    fn product_keeps_scene_and_red_nir_asset_provenance_with_valid_statistics() {
        let product =
            SatelliteNdviProduct::new(&evidence(), "B04", "B08", 80, 10, 2, -0.2, 0.8, 0.35)
                .unwrap();

        assert_eq!(product.scene_id(), "scene-ndvi-1");
        assert_eq!(product.acquired_at(), 1_800_000_000);
        assert_eq!(product.red_asset_key(), "B04");
        assert_eq!(product.nir_asset_key(), "B08");
        assert_eq!(product.valid_pixels(), 80);
        assert_eq!(product.no_data_pixels(), 10);
        assert_eq!(product.zero_reflectance_pixels(), 2);
        assert_eq!(product.minimum(), -0.2);
        assert_eq!(product.maximum(), 0.8);
        assert_eq!(product.mean(), 0.35);
        assert_eq!(product.algorithm_version(), "ndvi-v1");
    }

    #[test]
    fn product_rejects_assets_not_present_in_scene_evidence() {
        assert_eq!(
            SatelliteNdviProduct::new(&evidence(), "B04", "B11", 1, 0, 0, 0.1, 0.2, 0.15),
            Err(SatelliteNdviError::UnknownBandAsset)
        );
    }

    #[test]
    fn product_rejects_the_same_asset_for_both_bands() {
        assert_eq!(
            SatelliteNdviProduct::new(&evidence(), "B04", "B04", 1, 0, 0, 0.1, 0.2, 0.15),
            Err(SatelliteNdviError::DuplicateBandAsset)
        );
    }

    #[test]
    fn product_rejects_invalid_counts_and_statistics() {
        let scene = evidence();
        assert_eq!(
            SatelliteNdviProduct::new(&scene, "B04", "B08", 0, 1, 0, 0.0, 0.0, 0.0),
            Err(SatelliteNdviError::NoValidPixels)
        );
        assert_eq!(
            SatelliteNdviProduct::new(&scene, "B04", "B08", 2, 0, 0, -0.2, 0.8, 0.9),
            Err(SatelliteNdviError::InvalidStatistics)
        );
        assert_eq!(
            SatelliteNdviProduct::new(&scene, "B04", "B08", usize::MAX, 1, 0, 0.0, 0.0, 0.0),
            Err(SatelliteNdviError::PixelCountOverflow)
        );
    }
}

#[cfg(test)]
mod temporal_ndvi_tests {
    use super::{compare_ndvi_products, SatelliteNdviProduct};
    use crate::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteScene, SatelliteSceneEvidence,
    };

    fn product(id: &str, acquired_at: i64, mean: f64) -> SatelliteNdviProduct {
        let scene = SatelliteScene::new(
            id,
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            acquired_at,
            Some(3.0),
            [-1.0, 35.0, 2.0, 37.0],
            format!("https://catalogue.example/items/{id}"),
        )
        .unwrap();
        let evidence = SatelliteSceneEvidence::new(
            scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B04",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B08",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
            ],
        )
        .unwrap();
        SatelliteNdviProduct::new(&evidence, "B04", "B08", 80, 10, 2, -0.2, 0.8, mean).unwrap()
    }

    #[test]
    fn temporal_comparison_reports_summary_delta_and_pixel_coverage_change() {
        let earlier = product("earlier", 1_700_000_000, 0.25);
        let later = product("later", 1_800_000_000, 0.40);

        let change = compare_ndvi_products(&earlier, &later).unwrap();

        assert_eq!(change.earlier_scene_id(), "earlier");
        assert_eq!(change.later_scene_id(), "later");
        assert_eq!(change.elapsed_seconds(), 100_000_000);
        assert!((change.mean_delta() - 0.15).abs() < 1e-12);
        assert_eq!(change.valid_pixel_delta(), 0);
        assert_eq!(change.no_data_pixel_delta(), 0);
        assert_eq!(change.zero_reflectance_pixel_delta(), 0);
    }

    #[test]
    fn temporal_comparison_rejects_different_band_definitions() {
        let earlier = product("earlier", 1_700_000_000, 0.25);
        let scene = SatelliteScene::new(
            "later-different-bands",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_000_000,
            Some(3.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/later-different-bands",
        )
        .unwrap();
        let evidence = SatelliteSceneEvidence::new(
            scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B03",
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
        .unwrap();
        let later =
            SatelliteNdviProduct::new(&evidence, "B03", "B11", 80, 10, 2, -0.2, 0.8, 0.4).unwrap();

        assert_eq!(
            compare_ndvi_products(&earlier, &later),
            Err(super::SatelliteNdviError::InvalidTemporalComparison)
        );
    }

    #[test]
    fn temporal_comparison_rejects_different_spatial_footprints() {
        let earlier = product("earlier", 1_700_000_000, 0.25);
        let scene = SatelliteScene::new(
            "later-other-footprint",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_000_000,
            Some(3.0),
            [-2.0, 35.0, 1.0, 37.0],
            "https://catalogue.example/items/later-other-footprint",
        )
        .unwrap();
        let evidence = SatelliteSceneEvidence::new(
            scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B04",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B08",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
            ],
        )
        .unwrap();
        let later =
            SatelliteNdviProduct::new(&evidence, "B04", "B08", 80, 10, 2, -0.2, 0.8, 0.4).unwrap();

        assert_eq!(
            compare_ndvi_products(&earlier, &later),
            Err(super::SatelliteNdviError::InvalidTemporalComparison)
        );
    }

    #[test]
    fn temporal_comparison_rejects_same_or_reverse_acquisition_order() {
        let first = product("first", 1_800_000_000, 0.25);
        let same_time = product("same-time", 1_800_000_000, 0.30);
        let earlier = product("earlier", 1_700_000_000, 0.30);

        assert!(compare_ndvi_products(&first, &same_time).is_err());
        assert!(compare_ndvi_products(&first, &earlier).is_err());
    }
}

#[cfg(test)]
mod ndvi_change_record_tests {
    use super::{SatelliteNdviChangeRecord, SatelliteNdviChangeRecordError};

    #[test]
    fn change_record_keeps_compact_geospatial_provenance_and_pixel_counts() {
        let record = SatelliteNdviChangeRecord::new(
            "scene-before",
            1_700_000_000,
            "scene-after",
            1_800_000_000,
            "EPSG:32631",
            2,
            1,
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
            0.05,
            1,
            1,
            0,
            0,
        )
        .unwrap();

        assert_eq!(record.earlier_scene_id(), "scene-before");
        assert_eq!(record.later_scene_id(), "scene-after");
        assert_eq!(record.crs(), "EPSG:32631");
        assert_eq!(record.width(), 2);
        assert_eq!(record.height(), 1);
        assert_eq!(record.improved_pixels(), 1);
        assert_eq!(record.degraded_pixels(), 1);
        assert_eq!(record.total_pixels(), 2);
        assert_eq!(record.algorithm_version(), "ndvi-change-v1");
    }

    #[test]
    fn change_record_rejects_non_chronological_or_inconsistent_pixel_counts() {
        assert_eq!(
            SatelliteNdviChangeRecord::new(
                "scene-after",
                1_800_000_000,
                "scene-before",
                1_700_000_000,
                "EPSG:32631",
                1,
                1,
                [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
                0.05,
                1,
                0,
                0,
                0,
            ),
            Err(SatelliteNdviChangeRecordError::InvalidChronology)
        );
        assert_eq!(
            SatelliteNdviChangeRecord::new(
                "scene-before",
                1_700_000_000,
                "scene-after",
                1_800_000_000,
                "EPSG:32631",
                2,
                1,
                [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
                0.05,
                1,
                0,
                0,
                0,
            ),
            Err(SatelliteNdviChangeRecordError::InvalidPixelCounts)
        );
    }
}

/// Stable processing identifier for the current NDVI raster-change classification.
pub const SATELLITE_NDVI_CHANGE_ALGORITHM_VERSION: &str = "ndvi-change-v1";

/// Compact, provenance-linked result of a georeferenced NDVI raster comparison.
/// Pixel arrays are intentionally excluded; only the grid and classified counts persist.
#[derive(Clone, Debug, PartialEq)]
pub struct SatelliteNdviChangeRecord {
    earlier_scene_id: String,
    earlier_acquired_at: i64,
    later_scene_id: String,
    later_acquired_at: i64,
    crs: String,
    width: usize,
    height: usize,
    affine_transform: [f64; 6],
    stable_threshold: f64,
    algorithm_version: &'static str,
    improved_pixels: usize,
    degraded_pixels: usize,
    stable_pixels: usize,
    no_data_pixels: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SatelliteNdviChangeRecordError {
    InvalidSceneIdentity,
    InvalidChronology,
    InvalidSpatialGrid,
    InvalidThreshold,
    InvalidPixelCounts,
}

impl SatelliteNdviChangeRecord {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        earlier_scene_id: impl Into<String>,
        earlier_acquired_at: i64,
        later_scene_id: impl Into<String>,
        later_acquired_at: i64,
        crs: impl Into<String>,
        width: usize,
        height: usize,
        affine_transform: [f64; 6],
        stable_threshold: f64,
        improved_pixels: usize,
        degraded_pixels: usize,
        stable_pixels: usize,
        no_data_pixels: usize,
    ) -> Result<Self, SatelliteNdviChangeRecordError> {
        let earlier_scene_id = earlier_scene_id.into();
        let later_scene_id = later_scene_id.into();
        let crs = crs.into();
        if earlier_scene_id.trim().is_empty()
            || later_scene_id.trim().is_empty()
            || earlier_scene_id == later_scene_id
        {
            return Err(SatelliteNdviChangeRecordError::InvalidSceneIdentity);
        }
        if later_acquired_at <= earlier_acquired_at {
            return Err(SatelliteNdviChangeRecordError::InvalidChronology);
        }
        if crs.trim().is_empty()
            || width == 0
            || height == 0
            || affine_transform.iter().any(|value| !value.is_finite())
            || (affine_transform[0] * affine_transform[4]
                - affine_transform[1] * affine_transform[3])
                .abs()
                <= f64::EPSILON
        {
            return Err(SatelliteNdviChangeRecordError::InvalidSpatialGrid);
        }
        if !stable_threshold.is_finite() || stable_threshold < 0.0 {
            return Err(SatelliteNdviChangeRecordError::InvalidThreshold);
        }
        let total_pixels = width
            .checked_mul(height)
            .ok_or(SatelliteNdviChangeRecordError::InvalidPixelCounts)?;
        let classified_pixels = improved_pixels
            .checked_add(degraded_pixels)
            .and_then(|count| count.checked_add(stable_pixels))
            .and_then(|count| count.checked_add(no_data_pixels))
            .ok_or(SatelliteNdviChangeRecordError::InvalidPixelCounts)?;
        if classified_pixels != total_pixels {
            return Err(SatelliteNdviChangeRecordError::InvalidPixelCounts);
        }
        Ok(Self {
            earlier_scene_id,
            earlier_acquired_at,
            later_scene_id,
            later_acquired_at,
            crs,
            width,
            height,
            affine_transform,
            stable_threshold,
            algorithm_version: SATELLITE_NDVI_CHANGE_ALGORITHM_VERSION,
            improved_pixels,
            degraded_pixels,
            stable_pixels,
            no_data_pixels,
        })
    }

    pub fn earlier_scene_id(&self) -> &str {
        &self.earlier_scene_id
    }
    pub fn earlier_acquired_at(&self) -> i64 {
        self.earlier_acquired_at
    }
    pub fn later_scene_id(&self) -> &str {
        &self.later_scene_id
    }
    pub fn later_acquired_at(&self) -> i64 {
        self.later_acquired_at
    }
    pub fn crs(&self) -> &str {
        &self.crs
    }
    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }
    pub fn affine_transform(&self) -> [f64; 6] {
        self.affine_transform
    }
    pub fn stable_threshold(&self) -> f64 {
        self.stable_threshold
    }
    pub fn algorithm_version(&self) -> &'static str {
        self.algorithm_version
    }
    pub fn improved_pixels(&self) -> usize {
        self.improved_pixels
    }
    pub fn degraded_pixels(&self) -> usize {
        self.degraded_pixels
    }
    pub fn stable_pixels(&self) -> usize {
        self.stable_pixels
    }
    pub fn no_data_pixels(&self) -> usize {
        self.no_data_pixels
    }
    pub fn total_pixels(&self) -> usize {
        self.width * self.height
    }
}

#[cfg(test)]
mod ndvi_trend_tests {
    use super::{summarize_ndvi_trend, SatelliteNdviProduct};
    use crate::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteScene, SatelliteSceneEvidence,
    };

    fn product(id: &str, acquired_at: i64, mean: f64) -> SatelliteNdviProduct {
        let scene = SatelliteScene::new(
            id,
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            acquired_at,
            Some(3.0),
            [-1.0, 35.0, 2.0, 37.0],
            format!("https://catalogue.example/items/{id}"),
        )
        .unwrap();
        let evidence = SatelliteSceneEvidence::new(
            scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B04",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B08",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
            ],
        )
        .unwrap();
        SatelliteNdviProduct::new(&evidence, "B04", "B08", 80, 10, 2, -0.2, 0.8, mean).unwrap()
    }

    #[test]
    fn trend_summarizes_chronological_samples_and_regression_rate() {
        let day = 86_400_i64;
        let samples = [
            product("trend-0", 1_700_000_000, 0.2),
            product("trend-10", 1_700_000_000 + 10 * day, 0.4),
            product("trend-30", 1_700_000_000 + 30 * day, 0.3),
        ];

        let trend = summarize_ndvi_trend(&samples).unwrap();

        assert_eq!(trend.first_scene_id(), "trend-0");
        assert_eq!(trend.last_scene_id(), "trend-30");
        assert_eq!(trend.sample_count(), 3);
        assert_eq!(trend.elapsed_seconds(), 30 * day);
        assert!((trend.net_mean_delta() - 0.1).abs() < 1e-12);
        assert!((trend.mean_delta_per_day() - 0.002142857142857143).abs() < 1e-12);
        assert!((trend.minimum_observed_mean() - 0.2).abs() < 1e-12);
        assert!((trend.maximum_observed_mean() - 0.4).abs() < 1e-12);
    }

    #[test]
    fn trend_requires_two_samples_and_strict_chronological_order() {
        let first = product("trend-first", 1_700_000_000, 0.2);
        let later = product("trend-later", 1_700_086_400, 0.3);
        let earlier = product("trend-earlier", 1_699_913_600, 0.1);

        assert!(summarize_ndvi_trend(std::slice::from_ref(&first)).is_err());
        assert!(summarize_ndvi_trend(&[later, earlier]).is_err());
    }
    #[test]
    fn trend_rejects_samples_from_different_spatial_footprints() {
        let earlier = product("trend-valid", 1_700_000_000, 0.2);
        let scene = SatelliteScene::new(
            "trend-other-footprint",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_700_086_400,
            Some(3.0),
            [-2.0, 35.0, 1.0, 37.0],
            "https://catalogue.example/items/trend-other-footprint",
        )
        .unwrap();
        let evidence = SatelliteSceneEvidence::new(
            scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B04",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B08",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
            ],
        )
        .unwrap();
        let later =
            SatelliteNdviProduct::new(&evidence, "B04", "B08", 80, 10, 2, -0.2, 0.8, 0.3).unwrap();

        assert!(summarize_ndvi_trend(&[earlier, later]).is_err());
    }
}

#[cfg(test)]
mod shared_asset_band_tests {
    use super::{compare_ndvi_products, SatelliteNdviError, SatelliteNdviProduct};
    use crate::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteScene, SatelliteSceneEvidence,
    };

    fn modis_evidence(id: &str, acquired_at: i64) -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            id,
            EnvironmentalProvider::NasaModis,
            "MCD43A4_061",
            acquired_at,
            Some(0.0),
            [-1.0, 35.0, 2.0, 37.0],
            format!("https://catalogue.example/items/{id}"),
        )
        .unwrap();
        SatelliteSceneEvidence::new(
            scene,
            vec![SatelliteAssetDescriptor::new(
                "data",
                Some("application/x-hdf".to_owned()),
                vec!["data".to_owned()],
            )
            .unwrap()],
        )
        .unwrap()
    }

    #[test]
    fn modis_red_and_nir_bands_can_share_one_physical_hdf_asset() {
        let evidence = modis_evidence("modis-1", 1_800_000_000);
        let product = SatelliteNdviProduct::new_from_shared_asset(
            &evidence,
            "data",
            "Nadir_Reflectance[1]",
            "Nadir_Reflectance[2]",
            80,
            10,
            2,
            -0.2,
            0.8,
            0.35,
        )
        .unwrap();

        assert_eq!(product.red_asset_key(), "data");
        assert_eq!(product.nir_asset_key(), "data");
        assert_eq!(product.red_band_id(), "Nadir_Reflectance[1]");
        assert_eq!(product.nir_band_id(), "Nadir_Reflectance[2]");
        assert_eq!(product.valid_pixels(), 80);
    }

    #[test]
    fn shared_asset_product_rejects_identical_internal_band_identifiers() {
        assert_eq!(
            SatelliteNdviProduct::new_from_shared_asset(
                &modis_evidence("modis-2", 1_800_000_000),
                "data",
                "Nadir_Reflectance[1]",
                "Nadir_Reflectance[1]",
                1,
                0,
                0,
                0.1,
                0.2,
                0.15,
            ),
            Err(SatelliteNdviError::DuplicateBandAsset)
        );
    }

    #[test]
    fn temporal_comparison_rejects_different_internal_band_mappings() {
        let earlier = SatelliteNdviProduct::new_from_shared_asset(
            &modis_evidence("modis-before", 1_700_000_000),
            "data",
            "Nadir_Reflectance[1]",
            "Nadir_Reflectance[2]",
            80,
            10,
            2,
            -0.2,
            0.8,
            0.35,
        )
        .unwrap();
        let later = SatelliteNdviProduct::new_from_shared_asset(
            &modis_evidence("modis-after", 1_800_000_000),
            "data",
            "Nadir_Reflectance[2]",
            "Nadir_Reflectance[1]",
            80,
            10,
            2,
            -0.2,
            0.8,
            0.40,
        )
        .unwrap();

        assert_eq!(
            compare_ndvi_products(&earlier, &later),
            Err(SatelliteNdviError::InvalidTemporalComparison)
        );
    }
}
