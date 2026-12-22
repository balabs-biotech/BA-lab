//! MCD43A4 Nadir BRDF-Adjusted Reflectance (NBAR) helpers.
//!
//! This module handles the product's native packed reflectance samples only.
//! HDF4 container decoding and extraction of the Nadir_Reflectance SDS remain
//! the responsibility of a platform-specific raster adapter.

use cultureops_green_tech::{SatelliteNdviProduct, SatelliteSceneEvidence};

use crate::StacDownloadedAsset;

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

/// Per-band MCD43A2 V6.1 inversion quality for one spectral band.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mcd43a2BandQuality {
    BestFullInversion,
    GoodFullInversion,
    MagnitudeInversionWithSevenOrMoreObservations,
    MagnitudeInversionWithTwoToSixObservations,
    Fill,
}

impl Mcd43a2BandQuality {
    /// Decodes the V6.1 per-band quality byte; 255 is the SDS fill marker.
    pub const fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::BestFullInversion),
            1 => Some(Self::GoodFullInversion),
            2 => Some(Self::MagnitudeInversionWithSevenOrMoreObservations),
            3 => Some(Self::MagnitudeInversionWithTwoToSixObservations),
            4 | 255 => Some(Self::Fill),
            _ => None,
        }
    }

    pub const fn is_full_inversion(self) -> bool {
        matches!(self, Self::BestFullInversion | Self::GoodFullInversion)
    }
}

/// Explicit quality policy applied to both Red (band 1) and NIR (band 2).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mcd43a2QualityPolicy {
    /// Keep only best/good full BRDF inversions; reject magnitude inversions.
    FullInversionsOnly,
}

/// Returns whether both NDVI input bands satisfy the selected MCD43A2 policy.
/// Unknown and fill quality codes are always rejected.
pub fn mcd43a2_ndvi_quality_is_acceptable(
    red_quality: u8,
    nir_quality: u8,
    policy: Mcd43a2QualityPolicy,
) -> bool {
    let (Some(red), Some(nir)) = (
        Mcd43a2BandQuality::from_raw(red_quality),
        Mcd43a2BandQuality::from_raw(nir_quality),
    ) else {
        return false;
    };

    match policy {
        Mcd43a2QualityPolicy::FullInversionsOnly => {
            red.is_full_inversion() && nir.is_full_inversion()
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
    fn mcd43a2_band_quality_classifies_only_full_inversions_as_full_quality() {
        use super::Mcd43a2BandQuality;

        assert_eq!(
            Mcd43a2BandQuality::from_raw(0),
            Some(Mcd43a2BandQuality::BestFullInversion)
        );
        assert_eq!(
            Mcd43a2BandQuality::from_raw(1),
            Some(Mcd43a2BandQuality::GoodFullInversion)
        );
        assert_eq!(
            Mcd43a2BandQuality::from_raw(2),
            Some(Mcd43a2BandQuality::MagnitudeInversionWithSevenOrMoreObservations)
        );
        assert_eq!(
            Mcd43a2BandQuality::from_raw(3),
            Some(Mcd43a2BandQuality::MagnitudeInversionWithTwoToSixObservations)
        );
        assert_eq!(
            Mcd43a2BandQuality::from_raw(4),
            Some(Mcd43a2BandQuality::Fill)
        );
        assert_eq!(
            Mcd43a2BandQuality::from_raw(255),
            Some(Mcd43a2BandQuality::Fill)
        );
        assert_eq!(Mcd43a2BandQuality::from_raw(5), None);
    }

    #[test]
    fn mcd43a2_full_inversion_policy_requires_full_quality_for_both_ndvi_bands() {
        use super::{mcd43a2_ndvi_quality_is_acceptable, Mcd43a2QualityPolicy};

        assert!(mcd43a2_ndvi_quality_is_acceptable(
            0,
            1,
            Mcd43a2QualityPolicy::FullInversionsOnly
        ));
        assert!(!mcd43a2_ndvi_quality_is_acceptable(
            2,
            0,
            Mcd43a2QualityPolicy::FullInversionsOnly
        ));
        assert!(!mcd43a2_ndvi_quality_is_acceptable(
            0,
            255,
            Mcd43a2QualityPolicy::FullInversionsOnly
        ));
    }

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
    MismatchedQualityWindowLengths,
    MismatchedQualityWindowDimensions,
    MismatchedQualityGrid,
    CounterOverflow,
    NoValidPixels,
}

/// Bounded-memory statistics for a complete MCD43A4 scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mcd43a4NdviStatistics {
    valid_pixels: usize,
    no_data_pixels: usize,
    zero_reflectance_pixels: usize,
    quality_rejected_pixels: usize,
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
    pub fn quality_rejected_pixels(self) -> usize {
        self.quality_rejected_pixels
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
    quality_rejected_pixels: usize,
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

    /// Adds aligned NBAR and MCD43A2 per-band quality windows. Pixels are
    /// retained only when both Red and NIR have accepted full inversions.
    /// Rejected quality pixels are counted separately from NBAR NoData.
    pub fn push_window_with_quality(
        &mut self,
        red_samples: &[i16],
        nir_samples: &[i16],
        red_quality: &[u8],
        nir_quality: &[u8],
        policy: Mcd43a2QualityPolicy,
    ) -> Result<(), Mcd43a4NdviAccumulationError> {
        if red_samples.len() != nir_samples.len()
            || red_samples.len() != red_quality.len()
            || red_samples.len() != nir_quality.len()
        {
            return Err(Mcd43a4NdviAccumulationError::MismatchedQualityWindowLengths);
        }

        for index in 0..red_samples.len() {
            if !mcd43a2_ndvi_quality_is_acceptable(red_quality[index], nir_quality[index], policy) {
                self.quality_rejected_pixels = self
                    .quality_rejected_pixels
                    .checked_add(1)
                    .ok_or(Mcd43a4NdviAccumulationError::CounterOverflow)?;
                continue;
            }
            self.push_window(&red_samples[index..=index], &nir_samples[index..=index])?;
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
            quality_rejected_pixels: self.quality_rejected_pixels,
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
    fn accumulator_applies_per_band_mcd43a2_quality_before_calculating_ndvi() {
        use super::Mcd43a2QualityPolicy;

        let mut accumulator = Mcd43a4NdviAccumulator::new();
        accumulator
            .push_window_with_quality(
                &[2000, 2000, 2000],
                &[6000, 6000, 6000],
                &[0, 2, 0],
                &[1, 0, 255],
                Mcd43a2QualityPolicy::FullInversionsOnly,
            )
            .unwrap();

        let statistics = accumulator.finish().unwrap();
        assert_eq!(statistics.valid_pixels(), 1);
        assert_eq!(statistics.quality_rejected_pixels(), 2);
        assert!((statistics.mean() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn accumulator_rejects_mismatched_mcd43a2_quality_window_lengths() {
        use super::Mcd43a2QualityPolicy;

        let mut accumulator = Mcd43a4NdviAccumulator::new();
        assert_eq!(
            accumulator.push_window_with_quality(
                &[2000, 2000],
                &[6000, 6000],
                &[0],
                &[1, 1],
                Mcd43a2QualityPolicy::FullInversionsOnly,
            ),
            Err(Error::MismatchedQualityWindowLengths)
        );
    }

    #[test]
    fn accumulator_requires_at_least_one_valid_pixel() {
        let mut accumulator = Mcd43a4NdviAccumulator::new();
        accumulator.push_window(&[32767, 0], &[6000, 0]).unwrap();
        assert_eq!(accumulator.finish(), Err(Error::NoValidPixels));
    }
}
#[cfg(test)]
mod asset_pipeline_tests {
    use super::{
        calculate_mcd43a4_ndvi_from_downloaded_asset, Mcd43a4RasterWindow,
        Mcd43a4RasterWindowDecodeLimits, Mcd43a4RasterWindowDecoder,
        Mcd43a4RasterWindowStreamError,
    };
    use crate::{Sentinel2RasterGrid, StacDownloadedAsset};
    use cultureops_green_tech::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteScene, SatelliteSceneEvidence,
    };

    struct FixtureDecoder {
        windows: Vec<Mcd43a4RasterWindow>,
        layout: super::Mcd43a4RasterSceneLayout,
    }

    impl Mcd43a4RasterWindowDecoder for FixtureDecoder {
        fn scene_layout(
            &self,
            _asset: &StacDownloadedAsset,
            _limits: Mcd43a4RasterWindowDecodeLimits,
        ) -> Result<super::Mcd43a4RasterSceneLayout, String> {
            Ok(self.layout.clone())
        }

        fn decode_aligned_windows<F>(
            &self,
            _asset: &StacDownloadedAsset,
            _limits: Mcd43a4RasterWindowDecodeLimits,
            mut consume_window: F,
        ) -> Result<(), Mcd43a4RasterWindowStreamError>
        where
            F: FnMut(Mcd43a4RasterWindow) -> Result<(), Mcd43a4RasterWindowStreamError>,
        {
            for window in self.windows.clone() {
                consume_window(window)?;
            }
            Ok(())
        }
    }

    fn layout(width: usize) -> super::Mcd43a4RasterSceneLayout {
        super::Mcd43a4RasterSceneLayout::new(
            width,
            1,
            Sentinel2RasterGrid::new("EPSG:4326", [0.0001, 0.0, -1.0, 0.0, -0.0001, 37.0]),
        )
        .unwrap()
    }

    fn evidence() -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            "modis-pipeline-scene",
            EnvironmentalProvider::NasaModis,
            "MCD43A4_061",
            1_800_000_000,
            Some(0.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/modis-pipeline-scene",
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

    fn downloaded() -> StacDownloadedAsset {
        StacDownloadedAsset {
            scene_id: "modis-pipeline-scene".to_owned(),
            key: "data".to_owned(),
            media_type: Some("application/x-hdf".to_owned()),
            content_type: Some("application/x-hdf".to_owned()),
            bytes: vec![1, 2, 3],
        }
    }

    fn window(red: Vec<i16>, nir: Vec<i16>, x: f64) -> Mcd43a4RasterWindow {
        Mcd43a4RasterWindow::new(
            red.len(),
            1,
            red,
            nir,
            Sentinel2RasterGrid::new("EPSG:4326", [0.0001, 0.0, x, 0.0, -0.0001, 37.0]),
        )
        .unwrap()
    }

    struct QualityReader {
        grid_shift: f64,
    }

    impl super::Mcd43a2QualityWindowReader for QualityReader {
        fn read_quality_window(
            &self,
            _: &StacDownloadedAsset,
            _: &Mcd43a4RasterWindow,
            _: Mcd43a4RasterWindowDecodeLimits,
        ) -> Result<super::Mcd43a2QualityRasterWindow, String> {
            super::Mcd43a2QualityRasterWindow::new(
                2,
                1,
                vec![0, 0],
                vec![1, 2],
                Sentinel2RasterGrid::new(
                    "EPSG:4326",
                    [0.0001, 0.0, -1.0 + self.grid_shift, 0.0, -0.0001, 37.0],
                ),
            )
            .map_err(|e| format!("{e:?}"))
        }
    }

    fn quality_evidence() -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            "modis-quality-scene",
            EnvironmentalProvider::NasaModis,
            "MCD43A2_061",
            1_800_000_000,
            Some(0.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/modis-quality-scene",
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
    fn paired_quality_filters_pixels_and_rejects_misalignment() {
        let decoder = FixtureDecoder {
            windows: vec![window(vec![2000, 1000], vec![6000, 3000], -1.0)],
            layout: layout(2),
        };
        let mut quality_asset = downloaded();
        quality_asset.scene_id = "modis-quality-scene".to_owned();
        let run = |shift| {
            super::calculate_mcd43a4_ndvi_with_quality(
                &evidence(),
                &downloaded(),
                &decoder,
                Mcd43a4RasterWindowDecodeLimits::default(),
                super::Mcd43a2QualityInput::new(
                    &quality_evidence(),
                    &quality_asset,
                    &QualityReader { grid_shift: shift },
                    super::Mcd43a2QualityPolicy::FullInversionsOnly,
                ),
            )
        };
        let result = run(0.0).unwrap();
        assert_eq!(result.product.valid_pixels(), 1);
        assert_eq!(result.product.no_data_pixels(), 1);
        assert_eq!(result.quality_rejected_pixels, 1);
        assert!((result.product.mean() - 0.5).abs() < 1e-12);
        assert!(matches!(
            run(0.001),
            Err(super::Mcd43a4AssetPipelineError::MismatchedQualityGrid)
        ));
    }

    #[test]
    fn paired_quality_rejects_wrong_scene_identity() {
        let decoder = FixtureDecoder {
            windows: vec![],
            layout: layout(1),
        };
        assert!(matches!(
            super::calculate_mcd43a4_ndvi_with_quality(
                &evidence(),
                &downloaded(),
                &decoder,
                Mcd43a4RasterWindowDecodeLimits::default(),
                super::Mcd43a2QualityInput::new(
                    &quality_evidence(),
                    &downloaded(),
                    &QualityReader { grid_shift: 0.0 },
                    super::Mcd43a2QualityPolicy::FullInversionsOnly,
                ),
            ),
            Err(super::Mcd43a4AssetPipelineError::AssetIdentityMismatch)
        ));
    }

    #[test]
    fn decoded_modis_windows_build_one_asset_two_internal_band_ndvi_product() {
        let decoder = FixtureDecoder {
            windows: vec![
                window(vec![2000, 1000], vec![6000, 3000], -1.0),
                window(vec![3000], vec![5000], -0.9998),
            ],
            layout: layout(3),
        };
        let product = calculate_mcd43a4_ndvi_from_downloaded_asset(
            &evidence(),
            &downloaded(),
            &decoder,
            Mcd43a4RasterWindowDecodeLimits::default(),
        )
        .unwrap();

        assert_eq!(product.red_asset_key(), "data");
        assert_eq!(product.nir_asset_key(), "data");
        assert_eq!(product.red_band_id(), "Nadir_Reflectance[1]");
        assert_eq!(product.nir_band_id(), "Nadir_Reflectance[2]");
        assert_eq!(product.valid_pixels(), 3);
        assert!((product.mean() - (0.5 + 0.5 + 0.25) / 3.0).abs() < 1e-12);
    }

    #[test]
    fn modis_pipeline_rejects_wrong_scene_or_non_data_asset() {
        let decoder = FixtureDecoder {
            windows: vec![],
            layout: layout(1),
        };
        let mut asset = downloaded();
        asset.key = "browse".to_owned();
        assert!(calculate_mcd43a4_ndvi_from_downloaded_asset(
            &evidence(),
            &asset,
            &decoder,
            Mcd43a4RasterWindowDecodeLimits::default(),
        )
        .is_err());

        let mut asset = downloaded();
        asset.scene_id = "different-scene".to_owned();
        assert!(calculate_mcd43a4_ndvi_from_downloaded_asset(
            &evidence(),
            &asset,
            &decoder,
            Mcd43a4RasterWindowDecodeLimits::default(),
        )
        .is_err());
    }

    #[test]
    fn modis_pipeline_rejects_a_scene_with_a_gap_between_decoded_windows() {
        let decoder = FixtureDecoder {
            windows: vec![
                window(vec![2000], vec![6000], -1.0),
                window(vec![2000], vec![6000], -0.9997),
            ],
            layout: layout(4),
        };
        assert!(matches!(
            calculate_mcd43a4_ndvi_from_downloaded_asset(
                &evidence(),
                &downloaded(),
                &decoder,
                Mcd43a4RasterWindowDecodeLimits::default(),
            ),
            Err(super::Mcd43a4AssetPipelineError::IncompleteWindowCoverage)
        ));
    }

    #[test]
    fn modis_pipeline_rejects_overlapping_windows() {
        let decoder = FixtureDecoder {
            windows: vec![
                window(vec![2000, 2000], vec![6000, 6000], -1.0),
                window(vec![2000], vec![6000], -0.9999),
            ],
            layout: layout(3),
        };
        assert!(matches!(
            calculate_mcd43a4_ndvi_from_downloaded_asset(
                &evidence(),
                &downloaded(),
                &decoder,
                Mcd43a4RasterWindowDecodeLimits::default(),
            ),
            Err(super::Mcd43a4AssetPipelineError::OverlappingWindows)
        ));
    }

    #[test]
    fn modis_pipeline_rejects_windows_outside_scene_layout() {
        let decoder = FixtureDecoder {
            windows: vec![window(vec![2000], vec![6000], -0.9997)],
            layout: layout(3),
        };
        assert!(calculate_mcd43a4_ndvi_from_downloaded_asset(
            &evidence(),
            &downloaded(),
            &decoder,
            Mcd43a4RasterWindowDecodeLimits::default(),
        )
        .is_err());
    }

    #[test]
    fn modis_pipeline_rejects_unaligned_windows() {
        let decoder = FixtureDecoder {
            windows: vec![Mcd43a4RasterWindow::new(
                2,
                1,
                vec![2000, 2000],
                vec![6000],
                Sentinel2RasterGrid::new("EPSG:4326", [0.0001, 0.0, -1.0, 0.0, -0.0001, 37.0]),
            )
            .unwrap()],
            layout: layout(2),
        };
        assert!(calculate_mcd43a4_ndvi_from_downloaded_asset(
            &evidence(),
            &downloaded(),
            &decoder,
            Mcd43a4RasterWindowDecodeLimits::default(),
        )
        .is_err());
    }
}

/// Bounds the temporary decoded memory and work for one MCD43A4 scene.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Mcd43a4RasterWindowDecodeLimits {
    max_window_pixels: usize,
    max_window_count: usize,
}

impl Mcd43a4RasterWindowDecodeLimits {
    pub const DEFAULT_MAX_WINDOW_PIXELS: usize = 512 * 512;
    pub const DEFAULT_MAX_WINDOW_COUNT: usize = 4096;

    pub fn new(max_window_pixels: usize) -> Option<Self> {
        (max_window_pixels > 0).then_some(Self {
            max_window_pixels,
            max_window_count: Self::DEFAULT_MAX_WINDOW_COUNT,
        })
    }

    pub fn with_max_window_count(mut self, max_window_count: usize) -> Option<Self> {
        if max_window_count == 0 {
            return None;
        }
        self.max_window_count = max_window_count;
        Some(self)
    }

    pub fn max_window_pixels(self) -> usize {
        self.max_window_pixels
    }

    pub fn max_window_count(self) -> usize {
        self.max_window_count
    }
}

impl Default for Mcd43a4RasterWindowDecodeLimits {
    fn default() -> Self {
        Self {
            max_window_pixels: Self::DEFAULT_MAX_WINDOW_PIXELS,
            max_window_count: Self::DEFAULT_MAX_WINDOW_COUNT,
        }
    }
}

/// One aligned Red/NIR window extracted from the HDF4 Nadir_Reflectance SDS.
/// Samples remain raw i16 values so the shared pipeline applies product scale.
#[derive(Clone, Debug, PartialEq)]
pub struct Mcd43a4RasterWindow {
    width: usize,
    height: usize,
    red_samples: Vec<i16>,
    nir_samples: Vec<i16>,
    grid: crate::Sentinel2RasterGrid,
}

impl Mcd43a4RasterWindow {
    pub fn new(
        width: usize,
        height: usize,
        red_samples: Vec<i16>,
        nir_samples: Vec<i16>,
        grid: crate::Sentinel2RasterGrid,
    ) -> Result<Self, Mcd43a4AssetPipelineError> {
        let pixel_count = width.checked_mul(height);
        if width == 0
            || height == 0
            || pixel_count.is_none()
            || i64::try_from(width).is_err()
            || i64::try_from(height).is_err()
            || red_samples.len() != pixel_count.unwrap_or(0)
            || nir_samples.len() != pixel_count.unwrap_or(0)
            || !is_valid_modis_grid(&grid)
        {
            return Err(Mcd43a4AssetPipelineError::InvalidWindow);
        }
        Ok(Self {
            width,
            height,
            red_samples,
            nir_samples,
            grid,
        })
    }
}

/// One MCD43A2 quality window paired with an MCD43A4 reflectance window.
#[derive(Clone, Debug, PartialEq)]
pub struct Mcd43a2QualityRasterWindow {
    width: usize,
    height: usize,
    red_quality: Vec<u8>,
    nir_quality: Vec<u8>,
    grid: crate::Sentinel2RasterGrid,
}

impl Mcd43a2QualityRasterWindow {
    pub fn new(
        width: usize,
        height: usize,
        red_quality: Vec<u8>,
        nir_quality: Vec<u8>,
        grid: crate::Sentinel2RasterGrid,
    ) -> Result<Self, Mcd43a4AssetPipelineError> {
        let pixel_count = width.checked_mul(height);
        if width == 0
            || height == 0
            || pixel_count.is_none()
            || i64::try_from(width).is_err()
            || i64::try_from(height).is_err()
            || red_quality.len() != pixel_count.unwrap_or(0)
            || nir_quality.len() != pixel_count.unwrap_or(0)
            || !is_valid_modis_grid(&grid)
        {
            return Err(Mcd43a4AssetPipelineError::InvalidWindow);
        }
        Ok(Self {
            width,
            height,
            red_quality,
            nir_quality,
            grid,
        })
    }

    /// Requires identical pixel dimensions, CRS, resolution, orientation and origin.
    pub fn validate_alignment(
        &self,
        reflectance: &Mcd43a4RasterWindow,
    ) -> Result<(), Mcd43a4AssetPipelineError> {
        if self.width != reflectance.width || self.height != reflectance.height {
            return Err(Mcd43a4AssetPipelineError::MismatchedQualityWindowDimensions);
        }
        if !same_modis_window_grid(&self.grid, &reflectance.grid) {
            return Err(Mcd43a4AssetPipelineError::MismatchedQualityGrid);
        }
        Ok(())
    }

    pub fn red_quality(&self) -> &[u8] {
        &self.red_quality
    }
    pub fn nir_quality(&self) -> &[u8] {
        &self.nir_quality
    }

    /// Applies this aligned MCD43A2 window before adding reflectance pixels to NDVI statistics.
    pub fn accumulate_aligned_window(
        &self,
        reflectance: &Mcd43a4RasterWindow,
        accumulator: &mut Mcd43a4NdviAccumulator,
        policy: Mcd43a2QualityPolicy,
    ) -> Result<(), Mcd43a4NdviAccumulationError> {
        self.validate_alignment(reflectance)
            .map_err(|error| match error {
                Mcd43a4AssetPipelineError::MismatchedQualityWindowDimensions => {
                    Mcd43a4NdviAccumulationError::MismatchedQualityWindowDimensions
                }
                Mcd43a4AssetPipelineError::MismatchedQualityGrid => {
                    Mcd43a4NdviAccumulationError::MismatchedQualityGrid
                }
                _ => Mcd43a4NdviAccumulationError::MismatchedQualityWindowLengths,
            })?;
        accumulator.push_window_with_quality(
            &reflectance.red_samples,
            &reflectance.nir_samples,
            &self.red_quality,
            &self.nir_quality,
            policy,
        )
    }
}

/// Expected dimensions and geospatial grid of the complete decoded MCD43A4 scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Mcd43a4RasterSceneLayout {
    width: usize,
    height: usize,
    grid: crate::Sentinel2RasterGrid,
}

impl Mcd43a4RasterSceneLayout {
    pub fn new(
        width: usize,
        height: usize,
        grid: crate::Sentinel2RasterGrid,
    ) -> Result<Self, Mcd43a4AssetPipelineError> {
        if width == 0
            || height == 0
            || width.checked_mul(height).is_none()
            || i64::try_from(width).is_err()
            || i64::try_from(height).is_err()
            || !is_valid_modis_grid(&grid)
        {
            return Err(Mcd43a4AssetPipelineError::InvalidWindow);
        }
        Ok(Self {
            width,
            height,
            grid,
        })
    }
}

/// Platform-specific HDF4 adapter. It must expose the complete scene layout,
/// extract SDS Nadir_Reflectance bands 1 and 2, stream every scene pixel exactly
/// once, and release each window after the consumer returns. Native HDF4
/// bindings stay outside this crate.
pub trait Mcd43a4RasterWindowDecoder {
    fn scene_layout(
        &self,
        asset: &StacDownloadedAsset,
        limits: Mcd43a4RasterWindowDecodeLimits,
    ) -> Result<Mcd43a4RasterSceneLayout, String>;

    fn decode_aligned_windows<F>(
        &self,
        asset: &StacDownloadedAsset,
        limits: Mcd43a4RasterWindowDecodeLimits,
        consume_window: F,
    ) -> Result<(), Mcd43a4RasterWindowStreamError>
    where
        F: FnMut(Mcd43a4RasterWindow) -> Result<(), Mcd43a4RasterWindowStreamError>;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mcd43a4AssetPipelineError {
    SceneMismatch,
    UnsupportedProvider,
    AssetIdentityMismatch,
    InvalidWindow,
    WindowPixelLimitExceeded,
    WindowCountLimitExceeded,
    MismatchedQualityWindowDimensions,
    MismatchedQualityGrid,
    MismatchedSpatialGrid,
    OverlappingWindows,
    IncompleteWindowCoverage,
    Decode(String),
    NoValidPixels,
    Product(cultureops_green_tech::SatelliteNdviError),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mcd43a4RasterWindowStreamError {
    Decode(String),
    Consumer(Mcd43a4AssetPipelineError),
}

struct WindowFootprint {
    x: i64,
    y: i64,
    right: i64,
    bottom: i64,
}

/// Builds a durable NDVI product from one downloaded MCD43A4 HDF asset.
/// The decoder is injected so Android/Web remain independent of native HDF4.
pub fn calculate_mcd43a4_ndvi_from_downloaded_asset<D: Mcd43a4RasterWindowDecoder>(
    evidence: &SatelliteSceneEvidence,
    asset: &StacDownloadedAsset,
    decoder: &D,
    limits: Mcd43a4RasterWindowDecodeLimits,
) -> Result<SatelliteNdviProduct, Mcd43a4AssetPipelineError> {
    calculate_mcd43a4_ndvi_internal(evidence, asset, decoder, limits, |window, accumulator| {
        accumulator
            .push_window(&window.red_samples, &window.nir_samples)
            .map_err(|_| Mcd43a4AssetPipelineError::InvalidWindow)
    })
}

/// A paired quality reader must return the MCD43A2 window corresponding to
/// the supplied MCD43A4 window, not merely a window of the same dimensions.
pub trait Mcd43a2QualityWindowReader {
    fn read_quality_window(
        &self,
        asset: &StacDownloadedAsset,
        reflectance: &Mcd43a4RasterWindow,
        limits: Mcd43a4RasterWindowDecodeLimits,
    ) -> Result<Mcd43a2QualityRasterWindow, String>;
}

/// Quality-filtered NDVI with a separately reported quality rejection count.
#[derive(Clone, Debug, PartialEq)]
pub struct Mcd43a4QualityFilteredProduct {
    pub product: SatelliteNdviProduct,
    pub quality_rejected_pixels: usize,
}

/// Inputs for the paired MCD43A2 quality product and its decoder.
pub struct Mcd43a2QualityInput<'a, Q: Mcd43a2QualityWindowReader> {
    evidence: &'a SatelliteSceneEvidence,
    asset: &'a StacDownloadedAsset,
    reader: &'a Q,
    policy: Mcd43a2QualityPolicy,
}

impl<'a, Q: Mcd43a2QualityWindowReader> Mcd43a2QualityInput<'a, Q> {
    pub fn new(
        evidence: &'a SatelliteSceneEvidence,
        asset: &'a StacDownloadedAsset,
        reader: &'a Q,
        policy: Mcd43a2QualityPolicy,
    ) -> Self {
        Self {
            evidence,
            asset,
            reader,
            policy,
        }
    }
}

/// Requires matching acquisition time and footprint for the two MODIS products.
/// The quality reader must decode the per-band MCD43A2 quality SDS for bands 1 and 2.
pub fn calculate_mcd43a4_ndvi_with_quality<
    D: Mcd43a4RasterWindowDecoder,
    Q: Mcd43a2QualityWindowReader,
>(
    evidence: &SatelliteSceneEvidence,
    asset: &StacDownloadedAsset,
    decoder: &D,
    limits: Mcd43a4RasterWindowDecodeLimits,
    quality: Mcd43a2QualityInput<'_, Q>,
) -> Result<Mcd43a4QualityFilteredProduct, Mcd43a4AssetPipelineError> {
    let quality_evidence = quality.evidence;
    let quality_asset = quality.asset;
    let quality_reader = quality.reader;
    let policy = quality.policy;
    let scene = evidence.scene();
    let quality_scene = quality_evidence.scene();
    if quality_scene.provider() != cultureops_green_tech::EnvironmentalProvider::NasaModis
        || !matches!(quality_scene.collection(), "MCD43A2.v061" | "MCD43A2_061")
    {
        return Err(Mcd43a4AssetPipelineError::UnsupportedProvider);
    }
    if quality_asset.scene_id != quality_scene.id().as_str()
        || quality_asset.key != "data"
        || !quality_evidence
            .assets()
            .iter()
            .any(|candidate| candidate.key() == "data")
    {
        return Err(Mcd43a4AssetPipelineError::AssetIdentityMismatch);
    }
    if scene.acquired_at() != quality_scene.acquired_at()
        || scene.bbox_wgs84() != quality_scene.bbox_wgs84()
    {
        return Err(Mcd43a4AssetPipelineError::SceneMismatch);
    }
    let mut rejected = 0usize;
    let product = calculate_mcd43a4_ndvi_internal(
        evidence,
        asset,
        decoder,
        limits,
        |window, accumulator| {
            let quality = quality_reader
                .read_quality_window(quality_asset, window, limits)
                .map_err(Mcd43a4AssetPipelineError::Decode)?;
            quality.validate_alignment(window)?;
            let before = accumulator.quality_rejected_pixels;
            quality
                .accumulate_aligned_window(window, accumulator, policy)
                .map_err(|_| Mcd43a4AssetPipelineError::InvalidWindow)?;
            rejected = rejected
                .checked_add(accumulator.quality_rejected_pixels - before)
                .ok_or(Mcd43a4AssetPipelineError::InvalidWindow)?;
            Ok(())
        },
    )?;
    Ok(Mcd43a4QualityFilteredProduct {
        product,
        quality_rejected_pixels: rejected,
    })
}

fn calculate_mcd43a4_ndvi_internal<D, F>(
    evidence: &SatelliteSceneEvidence,
    asset: &StacDownloadedAsset,
    decoder: &D,
    limits: Mcd43a4RasterWindowDecodeLimits,
    mut accumulate: F,
) -> Result<SatelliteNdviProduct, Mcd43a4AssetPipelineError>
where
    D: Mcd43a4RasterWindowDecoder,
    F: FnMut(
        &Mcd43a4RasterWindow,
        &mut Mcd43a4NdviAccumulator,
    ) -> Result<(), Mcd43a4AssetPipelineError>,
{
    if asset.scene_id != evidence.scene().id().as_str() {
        return Err(Mcd43a4AssetPipelineError::SceneMismatch);
    }
    if evidence.scene().provider() != cultureops_green_tech::EnvironmentalProvider::NasaModis
        || !matches!(
            evidence.scene().collection(),
            "MCD43A4.v061" | "MCD43A4_061"
        )
    {
        return Err(Mcd43a4AssetPipelineError::UnsupportedProvider);
    }
    if asset.key != "data"
        || !evidence
            .assets()
            .iter()
            .any(|candidate| candidate.key() == "data")
    {
        return Err(Mcd43a4AssetPipelineError::AssetIdentityMismatch);
    }

    let scene_layout = decoder
        .scene_layout(asset, limits)
        .map_err(Mcd43a4AssetPipelineError::Decode)?;
    let mut accumulator = Mcd43a4NdviAccumulator::new();
    let mut footprints: Vec<WindowFootprint> = Vec::new();
    let mut covered_pixels = 0u128;
    let mut decoded_windows = 0usize;

    decoder
        .decode_aligned_windows(asset, limits, |window| {
            if decoded_windows >= limits.max_window_count() {
                return Err(Mcd43a4RasterWindowStreamError::Consumer(
                    Mcd43a4AssetPipelineError::WindowCountLimitExceeded,
                ));
            }
            decoded_windows += 1;
            let pixel_count = window.width.checked_mul(window.height).ok_or(
                Mcd43a4RasterWindowStreamError::Consumer(Mcd43a4AssetPipelineError::InvalidWindow),
            )?;
            if pixel_count == 0
                || pixel_count > limits.max_window_pixels()
                || window.red_samples.len() != pixel_count
                || window.nir_samples.len() != pixel_count
            {
                return Err(Mcd43a4RasterWindowStreamError::Consumer(
                    if pixel_count > limits.max_window_pixels() {
                        Mcd43a4AssetPipelineError::WindowPixelLimitExceeded
                    } else {
                        Mcd43a4AssetPipelineError::InvalidWindow
                    },
                ));
            }

            let reference = &scene_layout.grid;
            let grid = &window.grid;
            if !same_modis_grid(reference, grid) {
                return Err(Mcd43a4RasterWindowStreamError::Consumer(
                    Mcd43a4AssetPipelineError::MismatchedSpatialGrid,
                ));
            }
            let transform = reference.transform();
            let candidate = grid.transform();
            let determinant = transform[0] * transform[4] - transform[1] * transform[3];
            if !determinant.is_finite() || determinant.abs() <= f64::EPSILON {
                return Err(Mcd43a4RasterWindowStreamError::Consumer(
                    Mcd43a4AssetPipelineError::MismatchedSpatialGrid,
                ));
            }
            let dx = candidate[2] - transform[2];
            let dy = candidate[5] - transform[5];
            let column = (dx * transform[4] - transform[1] * dy) / determinant;
            let row = (transform[0] * dy - dx * transform[3]) / determinant;
            let rounded_x = column.round();
            let rounded_y = row.round();
            if !column.is_finite()
                || !row.is_finite()
                || (column - rounded_x).abs() > 1e-6
                || (row - rounded_y).abs() > 1e-6
                || rounded_x < 0.0
                || rounded_y < 0.0
                || rounded_x > i64::MAX as f64
                || rounded_y > i64::MAX as f64
            {
                return Err(Mcd43a4RasterWindowStreamError::Consumer(
                    Mcd43a4AssetPipelineError::MismatchedSpatialGrid,
                ));
            }
            let x = rounded_x as i64;
            let y = rounded_y as i64;
            let width = i64::try_from(window.width).map_err(|_| {
                Mcd43a4RasterWindowStreamError::Consumer(Mcd43a4AssetPipelineError::InvalidWindow)
            })?;
            let height = i64::try_from(window.height).map_err(|_| {
                Mcd43a4RasterWindowStreamError::Consumer(Mcd43a4AssetPipelineError::InvalidWindow)
            })?;
            let right = x
                .checked_add(width)
                .ok_or(Mcd43a4RasterWindowStreamError::Consumer(
                    Mcd43a4AssetPipelineError::InvalidWindow,
                ))?;
            let bottom = y
                .checked_add(height)
                .ok_or(Mcd43a4RasterWindowStreamError::Consumer(
                    Mcd43a4AssetPipelineError::InvalidWindow,
                ))?;
            if right > scene_layout.width as i64 || bottom > scene_layout.height as i64 {
                return Err(Mcd43a4RasterWindowStreamError::Consumer(
                    Mcd43a4AssetPipelineError::MismatchedSpatialGrid,
                ));
            }
            if footprints.iter().any(|other| {
                x < other.right && right > other.x && y < other.bottom && bottom > other.y
            }) {
                return Err(Mcd43a4RasterWindowStreamError::Consumer(
                    Mcd43a4AssetPipelineError::OverlappingWindows,
                ));
            }
            covered_pixels = covered_pixels
                .checked_add((window.width as u128) * (window.height as u128))
                .ok_or(Mcd43a4RasterWindowStreamError::Consumer(
                    Mcd43a4AssetPipelineError::InvalidWindow,
                ))?;
            footprints.push(WindowFootprint {
                x,
                y,
                right,
                bottom,
            });

            accumulate(&window, &mut accumulator)
                .map_err(Mcd43a4RasterWindowStreamError::Consumer)?;
            Ok(())
        })
        .map_err(|error| match error {
            Mcd43a4RasterWindowStreamError::Decode(reason) => {
                Mcd43a4AssetPipelineError::Decode(reason)
            }
            Mcd43a4RasterWindowStreamError::Consumer(error) => error,
        })?;

    let expected_pixels = (scene_layout.width as u128) * (scene_layout.height as u128);
    if decoded_windows == 0 || covered_pixels != expected_pixels {
        return Err(Mcd43a4AssetPipelineError::IncompleteWindowCoverage);
    }

    let statistics = accumulator
        .finish()
        .map_err(|_| Mcd43a4AssetPipelineError::NoValidPixels)?;
    SatelliteNdviProduct::new_from_shared_asset(
        evidence,
        "data",
        "Nadir_Reflectance[1]",
        "Nadir_Reflectance[2]",
        statistics.valid_pixels(),
        statistics
            .no_data_pixels()
            .checked_add(statistics.quality_rejected_pixels())
            .ok_or(Mcd43a4AssetPipelineError::InvalidWindow)?,
        statistics.zero_reflectance_pixels(),
        statistics.minimum(),
        statistics.maximum(),
        statistics.mean(),
    )
    .map_err(Mcd43a4AssetPipelineError::Product)
}

/// Rejects grids whose affine transform cannot map pixels to a two-dimensional
/// coordinate space. A finite but singular transform otherwise survives window
/// construction and fails much later during pixel-offset calculations.
fn is_valid_modis_grid(grid: &crate::Sentinel2RasterGrid) -> bool {
    if grid.crs().trim().is_empty()
        || grid.transform().iter().any(|value| !value.is_finite())
    {
        return false;
    }
    let transform = grid.transform();
    let determinant = transform[0] * transform[4] - transform[1] * transform[3];
    determinant.is_finite() && determinant.abs() > f64::EPSILON
}

fn same_modis_window_grid(
    reference: &crate::Sentinel2RasterGrid,
    candidate: &crate::Sentinel2RasterGrid,
) -> bool {
    reference
        .crs()
        .trim()
        .eq_ignore_ascii_case(candidate.crs().trim())
        && (0..6).all(|index| {
            let left = reference.transform()[index];
            let right = candidate.transform()[index];
            (left - right).abs() <= 1e-9_f64.max(left.abs().max(right.abs()) * 1e-12)
        })
}

fn same_modis_grid(
    reference: &crate::Sentinel2RasterGrid,
    candidate: &crate::Sentinel2RasterGrid,
) -> bool {
    reference
        .crs()
        .trim()
        .eq_ignore_ascii_case(candidate.crs().trim())
        && [0, 1, 3, 4].iter().all(|index| {
            let left = reference.transform()[*index];
            let right = candidate.transform()[*index];
            (left - right).abs() <= 1e-9_f64.max(left.abs().max(right.abs()) * 1e-12)
        })
}

#[cfg(test)]
mod paired_quality_window_tests {
    use super::{Mcd43a2QualityRasterWindow, Mcd43a4AssetPipelineError, Mcd43a4RasterWindow};
    use crate::Sentinel2RasterGrid;

    fn reflectance_window() -> Mcd43a4RasterWindow {
        Mcd43a4RasterWindow::new(
            2,
            1,
            vec![2000, 2100],
            vec![6000, 6100],
            Sentinel2RasterGrid::new("SR-ORG:6974", [500.0, 0.0, 1000.0, 0.0, -500.0, 2000.0]),
        )
        .unwrap()
    }

    #[test]
    fn paired_mcd43a2_quality_window_accepts_exactly_aligned_reflectance_window() {
        let reflectance = reflectance_window();
        let quality = Mcd43a2QualityRasterWindow::new(
            2,
            1,
            vec![0, 1],
            vec![1, 0],
            Sentinel2RasterGrid::new("SR-ORG:6974", [500.0, 0.0, 1000.0, 0.0, -500.0, 2000.0]),
        )
        .unwrap();

        assert_eq!(quality.validate_alignment(&reflectance), Ok(()));
    }

    #[test]
    fn paired_mcd43a2_quality_window_rejects_shifted_grid() {
        let reflectance = reflectance_window();
        let quality = Mcd43a2QualityRasterWindow::new(
            2,
            1,
            vec![0, 1],
            vec![1, 0],
            Sentinel2RasterGrid::new("SR-ORG:6974", [500.0, 0.0, 1500.0, 0.0, -500.0, 2000.0]),
        )
        .unwrap();

        assert_eq!(
            quality.validate_alignment(&reflectance),
            Err(Mcd43a4AssetPipelineError::MismatchedQualityGrid)
        );
    }

    #[test]
    fn paired_quality_window_filters_reflectance_pixels_before_ndvi_accumulation() {
        let reflectance = reflectance_window();
        let quality = Mcd43a2QualityRasterWindow::new(
            2,
            1,
            vec![0, 2],
            vec![1, 0],
            Sentinel2RasterGrid::new("SR-ORG:6974", [500.0, 0.0, 1000.0, 0.0, -500.0, 2000.0]),
        )
        .unwrap();
        let mut accumulator = super::Mcd43a4NdviAccumulator::new();

        quality
            .accumulate_aligned_window(
                &reflectance,
                &mut accumulator,
                super::Mcd43a2QualityPolicy::FullInversionsOnly,
            )
            .unwrap();

        let statistics = accumulator.finish().unwrap();
        assert_eq!(statistics.valid_pixels(), 1);
        assert_eq!(statistics.quality_rejected_pixels(), 1);
        assert!((statistics.mean() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn paired_mcd43a2_quality_window_rejects_different_dimensions() {
        let reflectance = reflectance_window();
        let quality = Mcd43a2QualityRasterWindow::new(
            1,
            2,
            vec![0, 1],
            vec![1, 0],
            Sentinel2RasterGrid::new("SR-ORG:6974", [500.0, 0.0, 1000.0, 0.0, -500.0, 2000.0]),
        )
        .unwrap();

        assert_eq!(
            quality.validate_alignment(&reflectance),
            Err(Mcd43a4AssetPipelineError::MismatchedQualityWindowDimensions)
        );
    }
}

#[cfg(test)]
mod reflectance_window_constructor_tests {
    use super::{Mcd43a4AssetPipelineError, Mcd43a4RasterWindow};
    use crate::Sentinel2RasterGrid;

    fn grid() -> Sentinel2RasterGrid {
        Sentinel2RasterGrid::new("SR-ORG:6974", [500.0, 0.0, 1000.0, 0.0, -500.0, 2000.0])
    }

    #[test]
    fn reflectance_window_rejects_red_or_nir_sample_count_mismatch() {
        assert_eq!(
            Mcd43a4RasterWindow::new(2, 1, vec![2000], vec![6000, 6100], grid()),
            Err(Mcd43a4AssetPipelineError::InvalidWindow)
        );
        assert_eq!(
            Mcd43a4RasterWindow::new(2, 1, vec![2000, 2100], vec![6000], grid()),
            Err(Mcd43a4AssetPipelineError::InvalidWindow)
        );
    }

    #[test]
    fn reflectance_window_rejects_singular_affine_transform() {
        let singular =
            Sentinel2RasterGrid::new("SR-ORG:6974", [500.0, 0.0, 1000.0, 0.0, 0.0, 2000.0]);

        assert_eq!(
            Mcd43a4RasterWindow::new(2, 1, vec![2000, 2100], vec![6000, 6100], singular),
            Err(Mcd43a4AssetPipelineError::InvalidWindow)
        );
    }

    #[test]
    fn reflectance_window_accepts_exactly_one_sample_per_pixel_per_band() {
        assert!(
            Mcd43a4RasterWindow::new(2, 1, vec![2000, 2100], vec![6000, 6100], grid(),).is_ok()
        );
    }
}
