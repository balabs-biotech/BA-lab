//! Bounded decoder for the four geographic GeoTIFF layers returned by AppEEARS.
use geotiff_reader::GeoTiffFile;

use crate::{
    Mcd43a2QualityRasterWindow, Mcd43a4RasterWindow, Mcd43a4RasterWindowDecodeLimits,
    Sentinel2RasterGrid, StacDownloadedAsset,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct AppeearsModisGeoTiffWindowDecoder;

struct OpenLayer {
    file: GeoTiffFile,
    width: usize,
    height: usize,
    crs: String,
    transform: [f64; 6],
    bits: Vec<u16>,
    sample_format: Vec<u16>,
}

impl OpenLayer {
    fn open(asset: &StacDownloadedAsset, expected_key: &str) -> Result<Self, String> {
        if asset.key != expected_key || asset.bytes.is_empty() {
            return Err(format!(
                "{expected_key} asset is empty or has the wrong identity"
            ));
        }
        let file = GeoTiffFile::from_bytes(asset.bytes.clone())
            .map_err(|error| format!("cannot open {expected_key} GeoTIFF: {error}"))?;
        if file.band_count() != 1 || file.width() == 0 || file.height() == 0 {
            return Err(format!(
                "{expected_key} must be a non-empty single-band raster"
            ));
        }
        let ifd = file
            .tiff()
            .ifd(file.base_ifd_index())
            .map_err(|error| format!("cannot inspect {expected_key} IFD: {error}"))?;
        let epsg = file
            .epsg()
            .ok_or_else(|| format!("{expected_key} has no EPSG code"))?;
        let geo = file
            .transform()
            .ok_or_else(|| format!("{expected_key} has no affine transform"))?;
        let transform = [
            geo.pixel_width,
            geo.skew_x,
            geo.origin_x,
            geo.skew_y,
            geo.pixel_height,
            geo.origin_y,
        ];
        if transform.iter().any(|value| !value.is_finite())
            || transform[0] == 0.0
            || transform[4] == 0.0
        {
            return Err(format!("{expected_key} has an invalid affine transform"));
        }
        Ok(Self {
            width: file.width() as usize,
            height: file.height() as usize,
            crs: format!("EPSG:{epsg}"),
            transform,
            bits: ifd.bits_per_sample().to_vec(),
            sample_format: ifd.sample_format().to_vec(),
            file,
        })
    }

    fn validate_grid(&self, other: &Self, key: &str) -> Result<(), String> {
        if self.width != other.width
            || self.height != other.height
            || self.crs != other.crs
            || !same_transform(self.transform, other.transform)
        {
            return Err(format!(
                "{key} GeoTIFF grid does not align with the other AppEEARS layers"
            ));
        }
        Ok(())
    }

    fn window_grid(&self, row: usize, column: usize) -> Sentinel2RasterGrid {
        let mut transform = self.transform;
        transform[2] += column as f64 * self.transform[0] + row as f64 * self.transform[1];
        transform[5] += column as f64 * self.transform[3] + row as f64 * self.transform[4];
        Sentinel2RasterGrid::new(self.crs.clone(), transform)
    }
}

impl AppeearsModisGeoTiffWindowDecoder {
    /// Decodes aligned MCD43A4 reflectance and MCD43A2 QA windows. Each input
    /// must be a single-band GeoTIFF in signed-i16 (reflectance) or unsigned-u8
    /// (quality) encoding. Only one bounded window per layer is resident at once.
    pub fn decode_aligned_windows<F>(
        &self,
        red: &StacDownloadedAsset,
        nir: &StacDownloadedAsset,
        red_quality: &StacDownloadedAsset,
        nir_quality: &StacDownloadedAsset,
        limits: Mcd43a4RasterWindowDecodeLimits,
        mut consume: F,
    ) -> Result<(), String>
    where
        F: FnMut(Mcd43a4RasterWindow, Mcd43a2QualityRasterWindow) -> Result<(), String>,
    {
        if red.scene_id != nir.scene_id
            || red.scene_id != red_quality.scene_id
            || red.scene_id != nir_quality.scene_id
        {
            return Err("AppEEARS layer assets do not belong to the same scene".into());
        }
        let red = OpenLayer::open(red, "red")?;
        let nir = OpenLayer::open(nir, "nir")?;
        let red_quality = OpenLayer::open(red_quality, "red_quality")?;
        let nir_quality = OpenLayer::open(nir_quality, "nir_quality")?;

        if red.bits != [16]
            || red.sample_format != [2]
            || nir.bits != [16]
            || nir.sample_format != [2]
        {
            return Err("MCD43A4 reflectance layers must use signed 16-bit samples".into());
        }
        for (layer, key) in [(&red_quality, "red_quality"), (&nir_quality, "nir_quality")] {
            if layer.bits != [8] || layer.sample_format != [1] {
                return Err(format!("MCD43A2 {key} must use unsigned 8-bit samples"));
            }
        }
        nir.validate_grid(&red, "NIR")?;
        red_quality.validate_grid(&red, "red quality")?;
        nir_quality.validate_grid(&red, "NIR quality")?;

        let max_pixels = limits.max_window_pixels();
        let window_width = (max_pixels as f64).sqrt().floor() as usize;
        if window_width == 0 {
            return Err("window pixel budget is zero".into());
        }
        let window_width = window_width.min(red.width);
        let window_height = (max_pixels / window_width).max(1).min(red.height);
        let count = red
            .width
            .div_ceil(window_width)
            .checked_mul(red.height.div_ceil(window_height))
            .ok_or_else(|| "window count overflow".to_owned())?;
        if count > limits.max_window_count() {
            return Err(format!(
                "scene requires {count} windows, limit is {}",
                limits.max_window_count()
            ));
        }

        for row in (0..red.height).step_by(window_height) {
            let rows = window_height.min(red.height - row);
            for column in (0..red.width).step_by(window_width) {
                let columns = window_width.min(red.width - column);
                let red_samples = red
                    .file
                    .read_band_window::<i16>(0, row, column, rows, columns)
                    .map_err(|error| format!("red reflectance decode failed: {error}"))?;
                let nir_samples = nir
                    .file
                    .read_band_window::<i16>(0, row, column, rows, columns)
                    .map_err(|error| format!("NIR reflectance decode failed: {error}"))?;
                let red_qa = red_quality
                    .file
                    .read_band_window::<u8>(0, row, column, rows, columns)
                    .map_err(|error| format!("red quality decode failed: {error}"))?;
                let nir_qa = nir_quality
                    .file
                    .read_band_window::<u8>(0, row, column, rows, columns)
                    .map_err(|error| format!("NIR quality decode failed: {error}"))?;
                let grid = red.window_grid(row, column);
                let reflectance = Mcd43a4RasterWindow::new(
                    columns,
                    rows,
                    into_window_samples(red_samples),
                    into_window_samples(nir_samples),
                    grid.clone(),
                )
                .map_err(|error| format!("invalid reflectance window: {error:?}"))?;
                let quality = Mcd43a2QualityRasterWindow::new(
                    columns,
                    rows,
                    into_window_samples(red_qa),
                    into_window_samples(nir_qa),
                    grid,
                )
                .map_err(|error| format!("invalid quality window: {error:?}"))?;
                quality
                    .validate_alignment(&reflectance)
                    .map_err(|error| format!("reflectance/quality window mismatch: {error:?}"))?;
                consume(reflectance, quality)?;
            }
        }
        Ok(())
    }
}

fn into_window_samples<T>(samples: impl IntoIterator<Item = T>) -> Vec<T> {
    samples.into_iter().collect()
}

fn same_transform(left: [f64; 6], right: [f64; 6]) -> bool {
    left.iter().zip(right.iter()).all(|(left, right)| {
        (left - right).abs() <= 1e-9_f64.max(left.abs().max(right.abs()) * 1e-12)
    })
}

#[cfg(test)]
mod tests {
    use super::same_transform;

    #[test]
    fn affine_grid_comparison_accepts_rounding_noise_but_rejects_shifted_pixels() {
        assert!(same_transform(
            [0.0001, 0.0, -1.0, 0.0, -0.0001, 37.0],
            [0.0001, 0.0, -1.0 + 1e-12, 0.0, -0.0001, 37.0]
        ));
        assert!(!same_transform(
            [0.0001, 0.0, -1.0, 0.0, -0.0001, 37.0],
            [0.0001, 0.0, -0.999, 0.0, -0.0001, 37.0]
        ));
    }
}

/// Runs the decoded AppEEARS four-layer scene through the existing MCD43A4
/// accumulator and returns the durable quality-filtered NDVI product.
pub fn calculate_mcd43a4_ndvi_from_appeears_assets(
    evidence: &cultureops_green_tech::SatelliteSceneEvidence,
    red: &StacDownloadedAsset,
    nir: &StacDownloadedAsset,
    red_quality: &StacDownloadedAsset,
    nir_quality: &StacDownloadedAsset,
    limits: Mcd43a4RasterWindowDecodeLimits,
    policy: crate::Mcd43a2QualityPolicy,
) -> Result<crate::Mcd43a4QualityFilteredProduct, crate::Mcd43a4AssetPipelineError> {
    use crate::{Mcd43a4AssetPipelineError, Mcd43a4NdviAccumulator};
    use cultureops_green_tech::{EnvironmentalProvider, SatelliteNdviProduct};

    let scene = evidence.scene();
    if scene.provider() != EnvironmentalProvider::NasaModis
        || !matches!(scene.collection(), "MCD43A4.v061" | "MCD43A4_061")
    {
        return Err(Mcd43a4AssetPipelineError::UnsupportedProvider);
    }
    if [red, nir, red_quality, nir_quality]
        .iter()
        .any(|asset| asset.scene_id != scene.id().as_str())
    {
        return Err(Mcd43a4AssetPipelineError::SceneMismatch);
    }
    if [red, nir, red_quality, nir_quality]
        .iter()
        .zip(["red", "nir", "red_quality", "nir_quality"])
        .any(|(asset, key)| asset.key != key)
    {
        return Err(Mcd43a4AssetPipelineError::AssetIdentityMismatch);
    }

    let mut accumulator = Mcd43a4NdviAccumulator::new();
    AppeearsModisGeoTiffWindowDecoder
        .decode_aligned_windows(
            red,
            nir,
            red_quality,
            nir_quality,
            limits,
            |reflectance, quality| {
                quality
                    .accumulate_aligned_window(&reflectance, &mut accumulator, policy)
                    .map_err(|error| format!("MCD43A2 quality accumulation failed: {error:?}"))?;
                Ok(())
            },
        )
        .map_err(Mcd43a4AssetPipelineError::Decode)?;

    // The accumulator tracks quality rejections independently. Finish once to
    // obtain the complete statistics without retaining decoded pixel windows.
    let statistics = accumulator
        .finish()
        .map_err(|_| Mcd43A4AssetPipelineError::NoValidPixels)?;
    let quality_rejected_pixels = statistics.quality_rejected_pixels();
    let product = SatelliteNdviProduct::new_from_shared_asset(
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
    .map_err(Mcd43a4AssetPipelineError::Product)?;
    Ok(crate::Mcd43a4QualityFilteredProduct {
        product,
        quality_rejected_pixels,
    })
}

#[cfg(test)]
mod window_sample_conversion_tests {
    use super::into_window_samples;
    use ndarray::{ArrayD, IxDyn};

    #[test]
    fn converts_decoded_dynamic_windows_to_row_major_sample_vectors() {
        let decoded = ArrayD::from_shape_vec(IxDyn(&[2, 3]), vec![4_i16, 5, 6, 7, 8, 9]).unwrap();
        assert_eq!(into_window_samples(decoded), vec![4, 5, 6, 7, 8, 9]);
    }
}
