//! Orchestrates downloaded Sentinel-2 assets through an injected raster decoder.
//!
//! The decoder is platform-specific (GeoTIFF/JP2 implementation). This module
//! owns the cross-platform invariants: scene identity, B04/B08 identity,
//! decoded-grid validation, NDVI calculation and provenance binding.

use cultureops_green_tech::{SatelliteNdviProduct, SatelliteSceneEvidence};

use crate::{
    build_sentinel2_ndvi_product_from_statistics, calculate_sentinel2_ndvi_from_bands,
    Sentinel2NdviError, Sentinel2NdviProductError, Sentinel2RasterBand, Sentinel2RasterGrid,
    StacAssetMetadata, StacAssetProjectionMetadata, StacDownloadedAsset,
    StacDownloadedAssetWithMetadata,
};

/// Pixel budget for each paired raster window. Unlike the legacy full-band
/// decoder limit, this does not cap the total dimensions of a scene.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Sentinel2RasterWindowDecodeLimits {
    max_window_pixels: usize,
    max_window_count: usize,
}

impl Sentinel2RasterWindowDecodeLimits {
    pub const DEFAULT_MAX_WINDOW_PIXELS: usize = 512 * 512;
    pub const DEFAULT_MAX_WINDOW_COUNT: usize = 4096;

    pub fn new(max_window_pixels: usize) -> Option<Self> {
        (max_window_pixels > 0).then_some(Self {
            max_window_pixels,
            max_window_count: Self::DEFAULT_MAX_WINDOW_COUNT,
        })
    }

    /// Returns a copy of these limits with a caller-selected scene window cap.
    /// Zero is rejected because it would make every non-empty scene impossible.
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

impl Default for Sentinel2RasterWindowDecodeLimits {
    fn default() -> Self {
        Self {
            max_window_pixels: Self::DEFAULT_MAX_WINDOW_PIXELS,
            max_window_count: Self::DEFAULT_MAX_WINDOW_COUNT,
        }
    }
}

/// Failure while a decoder streams aligned windows into the NDVI pipeline.
#[derive(Debug, Clone, PartialEq)]
pub enum Sentinel2RasterWindowStreamError {
    Decode(String),
    Consumer(Sentinel2AssetPipelineError),
}

/// A platform decoder that delivers one aligned B04/B08 window at a time.
/// The callback must complete before the decoder allocates or decodes the next
/// window. Implementations must cover the complete scene exactly once, without
/// gaps or overlaps, and release each window after the callback returns.
pub trait Sentinel2RasterWindowDecoder {
    fn decode_aligned_windows<F>(
        &self,
        red_asset: &StacDownloadedAsset,
        red_metadata: Option<&StacAssetMetadata>,
        nir_asset: &StacDownloadedAsset,
        nir_metadata: Option<&StacAssetMetadata>,
        limits: Sentinel2RasterWindowDecodeLimits,
        consume_window: F,
    ) -> Result<(), Sentinel2RasterWindowStreamError>
    where
        F: FnMut(
            Sentinel2RasterBand,
            Sentinel2RasterBand,
        ) -> Result<(), Sentinel2AssetPipelineError>;
}

/// Calculates scene NDVI from a streaming decoder. Memory is bounded by the
/// decoder's current paired window rather than the full raster dimensions.
pub fn calculate_sentinel2_ndvi_from_windowed_assets<D: Sentinel2RasterWindowDecoder>(
    evidence: &SatelliteSceneEvidence,
    red_asset: &StacDownloadedAsset,
    red_metadata: Option<&StacAssetMetadata>,
    nir_asset: &StacDownloadedAsset,
    nir_metadata: Option<&StacAssetMetadata>,
    decoder: &D,
    limits: Sentinel2RasterWindowDecodeLimits,
) -> Result<SatelliteNdviProduct, Sentinel2AssetPipelineError> {
    let scene_id = evidence.scene().id().as_str();
    if red_asset.scene_id != scene_id || nir_asset.scene_id != scene_id {
        return Err(Sentinel2AssetPipelineError::SceneMismatch);
    }
    if red_asset.key != "B04" || nir_asset.key != "B08" {
        return Err(Sentinel2AssetPipelineError::BandIdentityMismatch);
    }
    validate_matching_scene_shapes(red_metadata, nir_metadata)?;

    let mut accumulator = crate::Sentinel2NdviAccumulator::new();
    // Either band may carry the only complete scene-grid description. Validate
    // both independently so partial B08 metadata cannot bypass coverage checks.
    let red_coverage = WindowCoverage::from_metadata(red_metadata)?;
    let nir_coverage = WindowCoverage::from_metadata(nir_metadata)?;
    let mut coverage = red_coverage.or(nir_coverage);
    // Enforce a scene-wide bound even when STAC omits the scene grid and
    // rectangle coverage tracking is therefore unavailable.
    let mut decoded_windows = 0usize;
    decoder
        .decode_aligned_windows(
            red_asset,
            red_metadata,
            nir_asset,
            nir_metadata,
            limits,
            |red, nir| {
                if decoded_windows >= limits.max_window_count() {
                    return Err(Sentinel2AssetPipelineError::WindowCountLimitExceeded);
                }
                decoded_windows += 1;
                validate_window_pixel_budget(&red, "B04", limits)?;
                validate_window_pixel_budget(&nir, "B08", limits)?;
                if red.grid().is_none() {
                    return Err(Sentinel2AssetPipelineError::MissingSpatialGrid {
                        asset_key: "B04",
                    });
                }
                if nir.grid().is_none() {
                    return Err(Sentinel2AssetPipelineError::MissingSpatialGrid {
                        asset_key: "B08",
                    });
                }
                validate_window_stac_crs(red_metadata, &red, "B04")?;
                validate_window_stac_crs(nir_metadata, &nir, "B08")?;
                if let Some(coverage) = coverage.as_mut() {
                    coverage.record_with_limit(&red, limits.max_window_count())?;
                }
                accumulator
                    .push_window(&red, &nir)
                    .map_err(Sentinel2AssetPipelineError::Calculation)?;
                Ok(())
            },
        )
        .map_err(|error| match error {
            Sentinel2RasterWindowStreamError::Decode(reason) => {
                Sentinel2AssetPipelineError::Decode {
                    asset_key: "B04/B08 windows",
                    reason,
                }
            }
            Sentinel2RasterWindowStreamError::Consumer(error) => error,
        })?;

    if let Some(coverage) = coverage {
        coverage.finish()?;
    }

    let statistics = accumulator
        .finish()
        .map_err(Sentinel2AssetPipelineError::Calculation)?;
    build_sentinel2_ndvi_product_from_statistics(evidence, "B04", "B08", &statistics)
        .map_err(Sentinel2AssetPipelineError::Product)
}

fn validate_matching_scene_shapes(
    red_metadata: Option<&StacAssetMetadata>,
    nir_metadata: Option<&StacAssetMetadata>,
) -> Result<(), Sentinel2AssetPipelineError> {
    let shape = |metadata: Option<&StacAssetMetadata>| {
        metadata
            .and_then(|asset| asset.projection.as_ref())
            .and_then(|p| p.shape)
    };
    if let (Some(red), Some(nir)) = (shape(red_metadata), shape(nir_metadata)) {
        if red != nir || red[0] == 0 || red[1] == 0 {
            return Err(Sentinel2AssetPipelineError::StacRasterMetadataMismatch {
                asset_key: "B04/B08",
            });
        }
    }

    let scene_grid = |metadata: Option<&StacAssetMetadata>| {
        metadata
            .and_then(|asset| asset.projection.as_ref())
            .and_then(StacAssetProjectionMetadata::to_sentinel2_raster_grid)
    };
    if let (Some(red), Some(nir)) = (scene_grid(red_metadata), scene_grid(nir_metadata)) {
        let same_crs = same_crs_identifier(red.crs(), nir.crs());
        let same_transform = red
            .transform()
            .iter()
            .zip(nir.transform())
            .all(|(left, right)| {
                let tolerance = 1e-9_f64.max(left.abs().max(right.abs()) * 1e-12);
                (left - right).abs() <= tolerance
            });
        if !same_crs || !same_transform {
            return Err(Sentinel2AssetPipelineError::StacRasterMetadataMismatch {
                asset_key: "B04/B08",
            });
        }
    }
    Ok(())
}

/// Tracks rectangular decoded windows against the scene's STAC pixel grid.
/// Storage grows with the number of windows, not with the number of raster pixels.
const MAX_SENTINEL2_RASTER_WINDOWS: usize =
    Sentinel2RasterWindowDecodeLimits::DEFAULT_MAX_WINDOW_COUNT;

struct WindowCoverage {
    scene_grid: Sentinel2RasterGrid,
    scene_width: usize,
    scene_height: usize,
    rectangles: Vec<(usize, usize, usize, usize)>,
    covered_pixels: usize,
}

impl WindowCoverage {
    fn from_metadata(
        metadata: Option<&StacAssetMetadata>,
    ) -> Result<Option<Self>, Sentinel2AssetPipelineError> {
        let Some(projection) = metadata.and_then(|asset| asset.projection.as_ref()) else {
            return Ok(None);
        };
        let shape = projection.shape;
        let scene_grid = projection.to_sentinel2_raster_grid();
        let (rows, columns, scene_grid) = match (shape, scene_grid) {
            (None, None) => return Ok(None),
            (Some([rows, columns]), Some(grid)) => (rows, columns, grid),
            // Partial grid metadata is not enough to prove full-scene coverage.
            // Fail closed rather than silently disabling the coverage check.
            _ => return Err(Sentinel2AssetPipelineError::InvalidWindowCoverage),
        };
        let (Some(scene_height), Some(scene_width)) =
            (usize::try_from(rows).ok(), usize::try_from(columns).ok())
        else {
            return Err(Sentinel2AssetPipelineError::InvalidWindowCoverage);
        };
        if scene_width == 0 || scene_height == 0 {
            return Err(Sentinel2AssetPipelineError::InvalidWindowCoverage);
        }
        Ok(Some(Self {
            scene_grid,
            scene_width,
            scene_height,
            rectangles: Vec::new(),
            covered_pixels: 0,
        }))
    }

    fn record(&mut self, band: &Sentinel2RasterBand) -> Result<(), Sentinel2AssetPipelineError> {
        self.record_with_limit(band, MAX_SENTINEL2_RASTER_WINDOWS)
    }

    fn record_with_limit(
        &mut self,
        band: &Sentinel2RasterBand,
        max_window_count: usize,
    ) -> Result<(), Sentinel2AssetPipelineError> {
        // Rectangle overlap detection is linear in the number of prior windows.
        // Bound both retained coverage state and worst-case validation work.
        if self.rectangles.len() >= max_window_count {
            return Err(Sentinel2AssetPipelineError::WindowCountLimitExceeded);
        }
        let Some(grid) = band.grid() else {
            return Err(Sentinel2AssetPipelineError::InvalidWindowCoverage);
        };
        let expected = self.scene_grid.transform();
        let actual = grid.transform();
        // Affine coefficients are map-unit values and need a scale-aware
        // comparison. Pixel coordinates, however, must use an absolute
        // tolerance: a relative tolerance grows with scene position and can
        // accept a fractional-pixel shift near the far edge of a huge raster.
        let close_transform = |left: f64, right: f64| {
            let tolerance = 1e-9_f64.max(left.abs().max(right.abs()) * 1e-12);
            (left - right).abs() <= tolerance
        };
        if !close_transform(expected[0], actual[0])
            || !close_transform(expected[1], actual[1])
            || !close_transform(expected[3], actual[3])
            || !close_transform(expected[4], actual[4])
            || !same_crs_identifier(self.scene_grid.crs(), grid.crs())
        {
            return Err(Sentinel2AssetPipelineError::InvalidWindowCoverage);
        }

        // Sentinel2RasterGrid uses GDAL's six-term affine ordering:
        // [pixel_width, rotation_x, origin_x, rotation_y, pixel_height, origin_y].
        let dx = actual[2] - expected[2];
        let dy = actual[5] - expected[5];
        let determinant = expected[0] * expected[4] - expected[1] * expected[3];
        if !determinant.is_finite() || determinant.abs() < f64::EPSILON {
            return Err(Sentinel2AssetPipelineError::InvalidWindowCoverage);
        }
        let column = (dx * expected[4] - expected[1] * dy) / determinant;
        let row = (expected[0] * dy - dx * expected[3]) / determinant;
        let rounded_column = column.round();
        let rounded_row = row.round();
        if (column - rounded_column).abs() > 1e-6
            || (row - rounded_row).abs() > 1e-6
            || rounded_column < 0.0
            || rounded_row < 0.0
        {
            return Err(Sentinel2AssetPipelineError::InvalidWindowCoverage);
        }
        let x = rounded_column as usize;
        let y = rounded_row as usize;
        let width = band.width();
        let height = band.height();
        let Some(right) = x.checked_add(width) else {
            return Err(Sentinel2AssetPipelineError::InvalidWindowCoverage);
        };
        let Some(bottom) = y.checked_add(height) else {
            return Err(Sentinel2AssetPipelineError::InvalidWindowCoverage);
        };
        if width == 0 || height == 0 || right > self.scene_width || bottom > self.scene_height {
            return Err(Sentinel2AssetPipelineError::InvalidWindowCoverage);
        }

        for &(other_x, other_y, other_right, other_bottom) in &self.rectangles {
            if x < other_right && right > other_x && y < other_bottom && bottom > other_y {
                return Err(Sentinel2AssetPipelineError::InvalidWindowCoverage);
            }
        }
        let area = width
            .checked_mul(height)
            .ok_or(Sentinel2AssetPipelineError::InvalidWindowCoverage)?;
        self.covered_pixels = self
            .covered_pixels
            .checked_add(area)
            .ok_or(Sentinel2AssetPipelineError::InvalidWindowCoverage)?;
        self.rectangles.push((x, y, right, bottom));
        Ok(())
    }

    fn finish(self) -> Result<(), Sentinel2AssetPipelineError> {
        let expected_pixels = self
            .scene_width
            .checked_mul(self.scene_height)
            .ok_or(Sentinel2AssetPipelineError::InvalidWindowCoverage)?;
        if self.covered_pixels != expected_pixels {
            return Err(Sentinel2AssetPipelineError::IncompleteWindowCoverage);
        }
        Ok(())
    }
}

fn validate_window_pixel_budget(
    band: &Sentinel2RasterBand,
    asset_key: &'static str,
    limits: Sentinel2RasterWindowDecodeLimits,
) -> Result<(), Sentinel2AssetPipelineError> {
    if band
        .width()
        .checked_mul(band.height())
        .map_or(true, |pixels| pixels > limits.max_window_pixels())
    {
        return Err(Sentinel2AssetPipelineError::RasterTooLarge { asset_key });
    }
    Ok(())
}

fn window_stac_projection_crs_conflicts(
    projection: &StacAssetProjectionMetadata,
    decoded_crs: &str,
) -> bool {
    let decoded = decoded_crs.trim();
    if let Some(epsg) = projection.epsg {
        return parse_epsg_code(decoded)
            .map(|actual_epsg| actual_epsg != epsg)
            .unwrap_or(true);
    }
    if let Some(code) = projection
        .code
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        return !same_crs_identifier(code, decoded);
    }
    // WKT may be semantically equivalent despite formatting differences.
    // Do not reject a decoded grid on textual WKT inequality alone.
    false
}

fn validate_window_stac_crs(
    metadata: Option<&StacAssetMetadata>,
    band: &Sentinel2RasterBand,
    asset_key: &'static str,
) -> Result<(), Sentinel2AssetPipelineError> {
    let Some(projection) = metadata.and_then(|asset| asset.projection.as_ref()) else {
        return Ok(());
    };
    if let Some(grid) = band.grid() {
        if window_stac_projection_crs_conflicts(projection, grid.crs()) {
            return Err(Sentinel2AssetPipelineError::StacRasterMetadataMismatch { asset_key });
        }
    }
    Ok(())
}

/// Hard limits passed to raster decoders before they allocate decoded sample buffers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Sentinel2RasterDecodeLimits {
    max_pixels: usize,
}

impl Sentinel2RasterDecodeLimits {
    pub const DEFAULT_MAX_PIXELS: usize = 4_000_000;

    pub fn new(max_pixels: usize) -> Option<Self> {
        (max_pixels > 0).then_some(Self { max_pixels })
    }

    pub fn max_pixels(self) -> usize {
        self.max_pixels
    }
}

impl Default for Sentinel2RasterDecodeLimits {
    fn default() -> Self {
        Self {
            max_pixels: Self::DEFAULT_MAX_PIXELS,
        }
    }
}

/// Platform raster decoders must enforce the supplied pixel limit before
/// allocating decoded sample buffers, then apply scale/offset and NoData.
pub trait Sentinel2RasterDecoder {
    fn decode_reflectance_band(
        &self,
        asset: &StacDownloadedAsset,
        limits: Sentinel2RasterDecodeLimits,
    ) -> Result<Sentinel2RasterBand, String>;

    fn decode_reflectance_band_with_metadata(
        &self,
        asset: &StacDownloadedAsset,
        _metadata: Option<&StacAssetMetadata>,
        limits: Sentinel2RasterDecodeLimits,
    ) -> Result<Sentinel2RasterBand, String> {
        self.decode_reflectance_band(asset, limits)
    }
}

/// Failures while turning two downloaded source assets into a durable NDVI product.
#[derive(Debug, Clone, PartialEq)]
pub enum Sentinel2AssetPipelineError {
    SceneMismatch,
    BandIdentityMismatch,
    MissingSpatialGrid {
        asset_key: &'static str,
    },
    StacRasterMetadataMismatch {
        asset_key: &'static str,
    },
    IncompleteWindowCoverage,
    InvalidWindowCoverage,
    WindowCountLimitExceeded,
    RasterTooLarge {
        asset_key: &'static str,
    },
    Decode {
        asset_key: &'static str,
        reason: String,
    },
    Calculation(Sentinel2NdviError),
    Product(Sentinel2NdviProductError),
}

/// Decodes B04 and B08, validates their pixel grids and binds the resulting
/// statistics to the exact scene evidence and source asset keys.
pub fn calculate_sentinel2_ndvi_from_assets<D: Sentinel2RasterDecoder>(
    evidence: &SatelliteSceneEvidence,
    red_asset: &StacDownloadedAsset,
    nir_asset: &StacDownloadedAsset,
    decoder: &D,
) -> Result<SatelliteNdviProduct, Sentinel2AssetPipelineError> {
    calculate_sentinel2_ndvi_from_assets_with_stac_metadata(
        evidence, red_asset, None, nir_asset, None, decoder,
    )
}

/// Like `calculate_sentinel2_ndvi_from_assets`, but also cross-checks any
/// dimensions and six-coefficient georeferencing advertised by the STAC assets.
/// Missing optional STAC fields are tolerated; decoded raster georeferencing
/// remains authoritative for the actual pixels.
pub fn calculate_sentinel2_ndvi_from_assets_with_stac_metadata<D: Sentinel2RasterDecoder>(
    evidence: &SatelliteSceneEvidence,
    red_asset: &StacDownloadedAsset,
    red_metadata: Option<&StacAssetMetadata>,
    nir_asset: &StacDownloadedAsset,
    nir_metadata: Option<&StacAssetMetadata>,
    decoder: &D,
) -> Result<SatelliteNdviProduct, Sentinel2AssetPipelineError> {
    calculate_sentinel2_ndvi_from_assets_with_limits(
        evidence,
        red_asset,
        red_metadata,
        nir_asset,
        nir_metadata,
        decoder,
        Sentinel2RasterDecodeLimits::default(),
    )
}

pub fn calculate_sentinel2_ndvi_from_assets_with_limits<D: Sentinel2RasterDecoder>(
    evidence: &SatelliteSceneEvidence,
    red_asset: &StacDownloadedAsset,
    red_metadata: Option<&StacAssetMetadata>,
    nir_asset: &StacDownloadedAsset,
    nir_metadata: Option<&StacAssetMetadata>,
    decoder: &D,
    limits: Sentinel2RasterDecodeLimits,
) -> Result<SatelliteNdviProduct, Sentinel2AssetPipelineError> {
    let scene_id = evidence.scene().id().as_str();
    if red_asset.scene_id != scene_id || nir_asset.scene_id != scene_id {
        return Err(Sentinel2AssetPipelineError::SceneMismatch);
    }
    if red_asset.key != "B04" || nir_asset.key != "B08" {
        return Err(Sentinel2AssetPipelineError::BandIdentityMismatch);
    }

    validate_raster_decode_budget(red_metadata, "B04", limits)?;
    validate_raster_decode_budget(nir_metadata, "B08", limits)?;

    let red = decoder
        .decode_reflectance_band_with_metadata(red_asset, red_metadata, limits)
        .map_err(|reason| Sentinel2AssetPipelineError::Decode {
            asset_key: "B04",
            reason,
        })?;
    let nir = decoder
        .decode_reflectance_band_with_metadata(nir_asset, nir_metadata, limits)
        .map_err(|reason| Sentinel2AssetPipelineError::Decode {
            asset_key: "B08",
            reason,
        })?;

    validate_decoded_pixel_budget(&red, "B04", limits)?;
    validate_decoded_pixel_budget(&nir, "B08", limits)?;

    if red.grid().is_none() {
        return Err(Sentinel2AssetPipelineError::MissingSpatialGrid { asset_key: "B04" });
    }
    if nir.grid().is_none() {
        return Err(Sentinel2AssetPipelineError::MissingSpatialGrid { asset_key: "B08" });
    }

    validate_stac_raster_metadata(red_metadata, &red, "B04")?;
    validate_stac_raster_metadata(nir_metadata, &nir, "B08")?;

    let statistics = calculate_sentinel2_ndvi_from_bands(&red, &nir)
        .map_err(Sentinel2AssetPipelineError::Calculation)?;

    // Reuse the domain product constructor without allocating a second
    // paired-sample buffer or recalculating the same raster window.
    let product = build_sentinel2_ndvi_product_from_statistics(evidence, "B04", "B08", &statistics)
        .map_err(Sentinel2AssetPipelineError::Product)?;

    debug_assert_eq!(product.valid_pixels(), statistics.valid_pixels());
    Ok(product)
}

/// End-to-end entry point for assets downloaded through
/// `download_scene_asset_with_metadata`: metadata follows the bytes into the
/// NDVI validation stage without callers having to detach or reconstruct it.
pub fn calculate_sentinel2_ndvi_from_downloaded_assets<D: Sentinel2RasterDecoder>(
    evidence: &SatelliteSceneEvidence,
    red_asset: &StacDownloadedAssetWithMetadata,
    nir_asset: &StacDownloadedAssetWithMetadata,
    decoder: &D,
) -> Result<SatelliteNdviProduct, Sentinel2AssetPipelineError> {
    calculate_sentinel2_ndvi_from_assets_with_stac_metadata(
        evidence,
        &red_asset.downloaded,
        Some(&red_asset.metadata),
        &nir_asset.downloaded,
        Some(&nir_asset.metadata),
        decoder,
    )
}

fn validate_raster_decode_budget(
    metadata: Option<&StacAssetMetadata>,
    asset_key: &'static str,
    limits: Sentinel2RasterDecodeLimits,
) -> Result<(), Sentinel2AssetPipelineError> {
    let shape = metadata
        .and_then(|asset| asset.projection.as_ref())
        .and_then(|p| p.shape);
    if let Some([rows, columns]) = shape {
        // A raster with an empty axis is not a valid decodable image. Reject it
        // here rather than allowing a decoder to allocate or emit an empty grid.
        if rows == 0 || columns == 0 {
            return Err(Sentinel2AssetPipelineError::RasterTooLarge { asset_key });
        }
        let pixels = usize::try_from(rows)
            .ok()
            .and_then(|r| usize::try_from(columns).ok().and_then(|c| r.checked_mul(c)));
        if pixels.map_or(true, |pixels| pixels > limits.max_pixels()) {
            return Err(Sentinel2AssetPipelineError::RasterTooLarge { asset_key });
        }
    }
    Ok(())
}

fn validate_decoded_pixel_budget(
    band: &Sentinel2RasterBand,
    asset_key: &'static str,
    limits: Sentinel2RasterDecodeLimits,
) -> Result<(), Sentinel2AssetPipelineError> {
    if band
        .width()
        .checked_mul(band.height())
        .map_or(true, |pixels| pixels > limits.max_pixels())
    {
        return Err(Sentinel2AssetPipelineError::RasterTooLarge { asset_key });
    }
    Ok(())
}

/// Parses the common textual forms used for an EPSG CRS identifier.
fn parse_epsg_code(value: &str) -> Option<u32> {
    let value = value.trim();
    let lower = value.to_ascii_lowercase();
    if lower.starts_with("epsg:") {
        return value.get(5..)?.parse::<u32>().ok();
    }
    if lower.starts_with("urn:ogc:def:crs:epsg:") {
        return value.rsplit(':').next()?.parse::<u32>().ok();
    }

    for prefix in [
        "http://www.opengis.net/def/crs/epsg/0/",
        "https://www.opengis.net/def/crs/epsg/0/",
    ] {
        if lower.starts_with(prefix) {
            return value[prefix.len()..].parse::<u32>().ok();
        }
    }

    None
}

/// Compares CRS identifiers semantically when both expose an EPSG code.
fn same_crs_identifier(left: &str, right: &str) -> bool {
    match (parse_epsg_code(left), parse_epsg_code(right)) {
        (Some(left), Some(right)) => left == right,
        _ => left.trim().eq_ignore_ascii_case(right.trim()),
    }
}

/// Detects CRS disagreements when both STAC and the decoder expose
/// directly comparable identifiers. Arbitrary WKT equivalence is deliberately
/// not inferred without a CRS library.
fn stac_projection_crs_conflicts(
    projection: &crate::StacAssetProjectionMetadata,
    decoded_crs: &str,
) -> bool {
    if let Some(expected_epsg) = projection.epsg {
        return parse_epsg_code(decoded_crs)
            .map(|actual_epsg| actual_epsg != expected_epsg)
            .unwrap_or(true);
    }

    let expected_text = projection.code.as_deref().or(projection.wkt2.as_deref());
    let Some(expected_text) = expected_text else {
        return false;
    };
    if parse_epsg_code(decoded_crs).is_some() {
        return false;
    }
    !decoded_crs
        .trim()
        .eq_ignore_ascii_case(expected_text.trim())
}

/// Checks STAC's optional asset shape and affine/CRS metadata against the
/// georeferencing decoded from the downloaded raster. It never substitutes
/// catalogue metadata for missing georeferencing in the raster itself.
fn validate_stac_raster_metadata(
    metadata: Option<&StacAssetMetadata>,
    band: &Sentinel2RasterBand,
    asset_key: &'static str,
) -> Result<(), Sentinel2AssetPipelineError> {
    let Some(projection) = metadata.and_then(|asset| asset.projection.as_ref()) else {
        return Ok(());
    };

    if let Some([rows, columns]) = projection.shape {
        if usize::try_from(columns).ok() != Some(band.width())
            || usize::try_from(rows).ok() != Some(band.height())
        {
            return Err(Sentinel2AssetPipelineError::StacRasterMetadataMismatch { asset_key });
        }
    }

    if let Some(decoded_grid) = band.grid() {
        if stac_projection_crs_conflicts(projection, decoded_grid.crs()) {
            return Err(Sentinel2AssetPipelineError::StacRasterMetadataMismatch { asset_key });
        }
    }

    if let Some(stac_grid) = projection.to_sentinel2_raster_grid() {
        let Some(decoded_grid) = band.grid() else {
            return Err(Sentinel2AssetPipelineError::StacRasterMetadataMismatch { asset_key });
        };
        let same_crs = same_crs_identifier(stac_grid.crs(), decoded_grid.crs());
        let same_transform = stac_grid
            .transform()
            .iter()
            .zip(decoded_grid.transform())
            .all(|(expected, actual)| {
                let tolerance = 1e-9_f64.max(expected.abs().max(actual.abs()) * 1e-12);
                (expected - actual).abs() <= tolerance
            });
        if !same_crs || !same_transform {
            return Err(Sentinel2AssetPipelineError::StacRasterMetadataMismatch { asset_key });
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_green_tech::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteScene, SatelliteSceneEvidence,
    };

    struct FixtureDecoder;

    impl Sentinel2RasterDecoder for FixtureDecoder {
        fn decode_reflectance_band(
            &self,
            asset: &StacDownloadedAsset,
            _limits: Sentinel2RasterDecodeLimits,
        ) -> Result<Sentinel2RasterBand, String> {
            let (key, values) = match asset.key.as_str() {
                "B04" => ("B04", vec![Some(0.2), Some(0.1)]),
                "B08" => ("B08", vec![Some(0.6), Some(0.3)]),
                _ => return Err("unsupported fixture band".to_owned()),
            };
            Ok(Sentinel2RasterBand::new_georeferenced(
                key,
                2,
                1,
                values,
                Sentinel2RasterGrid::new(
                    "EPSG:32631",
                    [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0],
                ),
            ))
        }
    }

    fn evidence() -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            "asset-pipeline-scene",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_000_000,
            None,
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/asset-pipeline-scene",
        )
        .unwrap();
        SatelliteSceneEvidence::new(
            scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B04",
                    Some("image/tiff".into()),
                    vec!["data".into()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B08",
                    Some("image/tiff".into()),
                    vec!["data".into()],
                )
                .unwrap(),
            ],
        )
        .unwrap()
    }

    fn asset(scene_id: &str, key: &str) -> StacDownloadedAsset {
        StacDownloadedAsset {
            scene_id: scene_id.to_owned(),
            key: key.to_owned(),
            media_type: Some("image/tiff".into()),
            content_type: Some("image/tiff".into()),
            bytes: vec![1, 2, 3],
        }
    }

    struct UnreferencedFixtureDecoder;

    impl Sentinel2RasterDecoder for UnreferencedFixtureDecoder {
        fn decode_reflectance_band(
            &self,
            asset: &StacDownloadedAsset,
            _limits: Sentinel2RasterDecodeLimits,
        ) -> Result<Sentinel2RasterBand, String> {
            let values = match asset.key.as_str() {
                "B04" => vec![Some(0.2), Some(0.1)],
                "B08" => vec![Some(0.6), Some(0.3)],
                _ => return Err("unsupported fixture band".to_owned()),
            };
            Ok(Sentinel2RasterBand::new(&asset.key, 2, 1, values))
        }
    }

    #[test]
    fn window_stac_crs_validation_accepts_equivalent_epsg_uri_forms() {
        let projection = crate::StacAssetProjectionMetadata {
            shape: None,
            transform: None,
            epsg: Some(32631),
            code: None,
            wkt2: None,
        };
        assert!(!window_stac_projection_crs_conflicts(
            &projection,
            "https://www.opengis.net/def/crs/EPSG/0/32631"
        ));
        assert!(!window_stac_projection_crs_conflicts(
            &projection,
            "urn:ogc:def:crs:EPSG::32631"
        ));
        assert!(window_stac_projection_crs_conflicts(
            &projection,
            "EPSG:32632"
        ));
    }

    #[test]
    fn parses_supported_epsg_identifier_forms() {
        assert_eq!(parse_epsg_code("EPSG:32631"), Some(32631));
        assert_eq!(parse_epsg_code("epsg:32632"), Some(32632));
        assert_eq!(parse_epsg_code("EpSg:32636"), Some(32636));
        assert_eq!(parse_epsg_code("urn:ogc:def:crs:EPSG::32633"), Some(32633));
        assert_eq!(
            parse_epsg_code("https://www.opengis.net/def/crs/EPSG/0/32634"),
            Some(32634)
        );
        assert_eq!(
            parse_epsg_code("http://www.opengis.net/def/crs/EPSG/0/32635"),
            Some(32635)
        );
        assert_eq!(parse_epsg_code("not-a-crs-32631"), None);
    }

    #[test]
    fn rejects_stac_epsg_mismatch_for_ogc_urn_and_definition_uri() {
        let projection = crate::StacAssetProjectionMetadata {
            shape: None,
            transform: None,
            epsg: Some(32631),
            code: None,
            wkt2: None,
        };
        assert!(stac_projection_crs_conflicts(
            &projection,
            "urn:ogc:def:crs:EPSG::32632"
        ));
        assert!(stac_projection_crs_conflicts(
            &projection,
            "https://www.opengis.net/def/crs/EPSG/0/32632"
        ));
        assert!(!stac_projection_crs_conflicts(
            &projection,
            "https://www.opengis.net/def/crs/EPSG/0/32631"
        ));
        // An explicit STAC EPSG cannot be verified against an opaque decoded CRS.
        // Reject it rather than silently accepting an unverifiable projection.
        assert!(stac_projection_crs_conflicts(&projection, "not-a-crs"));
        assert!(window_stac_projection_crs_conflicts(
            &projection,
            "not-a-crs"
        ));
    }

    #[test]
    fn rejects_decoded_raster_dimensions_that_conflict_with_stac_projection_shape() {
        let metadata = StacAssetMetadata {
            key: "B04".to_owned(),
            href: "https://catalogue.example/B04.tif".to_owned(),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([2, 3]),
                transform: None,
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let result = calculate_sentinel2_ndvi_from_assets_with_stac_metadata(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            Some(&metadata),
            &asset("asset-pipeline-scene", "B08"),
            None,
            &FixtureDecoder,
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::StacRasterMetadataMismatch { asset_key: "B04" })
        );
    }

    #[test]
    fn rejects_decoded_grid_that_conflicts_with_stac_epsg_even_without_transform() {
        let metadata = StacAssetMetadata {
            key: "B04".to_owned(),
            href: "https://catalogue.example/B04.tif".to_owned(),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([1, 2]),
                transform: None,
                epsg: Some(32632),
                code: None,
                wkt2: None,
            }),
        };
        let result = calculate_sentinel2_ndvi_from_assets_with_stac_metadata(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            Some(&metadata),
            &asset("asset-pipeline-scene", "B08"),
            None,
            &FixtureDecoder,
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::StacRasterMetadataMismatch { asset_key: "B04" })
        );
    }

    struct EquivalentCrsFixtureDecoder;

    impl Sentinel2RasterDecoder for EquivalentCrsFixtureDecoder {
        fn decode_reflectance_band(
            &self,
            asset: &StacDownloadedAsset,
            _limits: Sentinel2RasterDecodeLimits,
        ) -> Result<Sentinel2RasterBand, String> {
            let band = FixtureDecoder
                .decode_reflectance_band(asset, Sentinel2RasterDecodeLimits::default())?;
            let values = band.samples().to_vec();
            Ok(Sentinel2RasterBand::new_georeferenced(
                asset.key.clone(),
                band.width(),
                band.height(),
                values,
                Sentinel2RasterGrid::new(
                    "https://www.opengis.net/def/crs/EPSG/0/32631",
                    [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0],
                ),
            ))
        }
    }

    #[test]
    fn accepts_equivalent_epsg_forms_between_stac_projection_and_decoded_grid() {
        let metadata = StacAssetMetadata {
            key: "B04".to_owned(),
            href: "https://catalogue.example/B04.tif".to_owned(),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([1, 2]),
                transform: Some(vec![10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]),
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let result = calculate_sentinel2_ndvi_from_assets_with_stac_metadata(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            Some(&metadata),
            &asset("asset-pipeline-scene", "B08"),
            None,
            &EquivalentCrsFixtureDecoder,
        );
        assert!(result.is_ok());
    }

    #[test]
    fn rejects_decoded_grid_that_conflicts_with_stac_affine_metadata() {
        let metadata = StacAssetMetadata {
            key: "B08".to_owned(),
            href: "https://catalogue.example/B08.tif".to_owned(),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([1, 2]),
                transform: Some(vec![10.0, 0.0, 500010.0, 0.0, -10.0, 4100000.0]),
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let result = calculate_sentinel2_ndvi_from_assets_with_stac_metadata(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            None,
            &asset("asset-pipeline-scene", "B08"),
            Some(&metadata),
            &FixtureDecoder,
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::StacRasterMetadataMismatch { asset_key: "B08" })
        );
    }

    #[test]
    fn rejects_decoded_bands_without_spatial_reference_metadata() {
        let result = calculate_sentinel2_ndvi_from_assets(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            &asset("asset-pipeline-scene", "B08"),
            &UnreferencedFixtureDecoder,
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::MissingSpatialGrid { asset_key: "B04" })
        );
    }

    struct MetadataAwareFixtureDecoder;

    impl Sentinel2RasterDecoder for MetadataAwareFixtureDecoder {
        fn decode_reflectance_band(
            &self,
            asset: &StacDownloadedAsset,
            _limits: Sentinel2RasterDecodeLimits,
        ) -> Result<Sentinel2RasterBand, String> {
            FixtureDecoder.decode_reflectance_band(asset, Sentinel2RasterDecodeLimits::default())
        }

        fn decode_reflectance_band_with_metadata(
            &self,
            asset: &StacDownloadedAsset,
            metadata: Option<&StacAssetMetadata>,
            _limits: Sentinel2RasterDecodeLimits,
        ) -> Result<Sentinel2RasterBand, String> {
            let calibration = metadata
                .and_then(|asset| asset.raster_bands.as_ref())
                .and_then(|bands| bands.first())
                .ok_or_else(|| "missing STAC raster-band calibration".to_owned())?;
            let (key, raw_values) = match asset.key.as_str() {
                "B04" => ("B04", [0.2, 0.1]),
                "B08" => ("B08", [0.6, 0.3]),
                _ => return Err("unsupported fixture band".to_owned()),
            };
            let values = calibration.calibrate_samples(&raw_values);
            Ok(Sentinel2RasterBand::new_georeferenced(
                key,
                2,
                1,
                values,
                Sentinel2RasterGrid::new(
                    "EPSG:32631",
                    [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0],
                ),
            ))
        }
    }

    #[test]
    fn downloaded_stac_calibration_is_available_to_raster_decoder() {
        let metadata = |key: &str, scale: f64, offset: f64| StacAssetMetadata {
            key: key.to_owned(),
            href: format!("https://catalogue.example/{key}.tif"),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: Some(vec![crate::StacRasterBandMetadata {
                data_type: Some("uint16".to_owned()),
                nodata: Some(0.0),
                scale: Some(scale),
                offset: Some(offset),
                unit: Some("reflectance".to_owned()),
            }]),
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([1, 2]),
                transform: Some(vec![10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]),
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let red = StacDownloadedAssetWithMetadata {
            downloaded: asset("asset-pipeline-scene", "B04"),
            metadata: metadata("B04", 1.0, 0.0),
        };
        let nir = StacDownloadedAssetWithMetadata {
            downloaded: asset("asset-pipeline-scene", "B08"),
            metadata: metadata("B08", 0.5, 0.0),
        };

        let product = calculate_sentinel2_ndvi_from_downloaded_assets(
            &evidence(),
            &red,
            &nir,
            &MetadataAwareFixtureDecoder,
        )
        .unwrap();

        // STAC scale is applied to B08 before NDVI: (0.3 - 0.2) / (0.3 + 0.2).
        assert!((product.mean() - 0.2).abs() < 1e-12);
    }

    #[test]
    fn metadata_bearing_downloads_flow_into_ndvi_validation() {
        let metadata = |key: &str| StacAssetMetadata {
            key: key.to_owned(),
            href: format!("https://catalogue.example/{key}.tif"),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([1, 2]),
                transform: Some(vec![10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]),
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let red = StacDownloadedAssetWithMetadata {
            downloaded: asset("asset-pipeline-scene", "B04"),
            metadata: metadata("B04"),
        };
        let nir = StacDownloadedAssetWithMetadata {
            downloaded: asset("asset-pipeline-scene", "B08"),
            metadata: metadata("B08"),
        };

        let product = calculate_sentinel2_ndvi_from_downloaded_assets(
            &evidence(),
            &red,
            &nir,
            &FixtureDecoder,
        )
        .unwrap();

        assert_eq!(product.scene_id(), "asset-pipeline-scene");
        assert_eq!(product.valid_pixels(), 2);
        assert!((product.mean() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn decoded_assets_produce_scene_and_band_bound_ndvi_product() {
        let product = calculate_sentinel2_ndvi_from_assets(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            &asset("asset-pipeline-scene", "B08"),
            &FixtureDecoder,
        )
        .unwrap();

        assert_eq!(product.scene_id(), "asset-pipeline-scene");
        assert_eq!(product.red_asset_key(), "B04");
        assert_eq!(product.nir_asset_key(), "B08");
        assert_eq!(product.valid_pixels(), 2);
        assert!((product.mean() - 0.5).abs() < 1e-12);
    }

    struct NeverDecodeFixture;

    impl Sentinel2RasterDecoder for NeverDecodeFixture {
        fn decode_reflectance_band(
            &self,
            _asset: &StacDownloadedAsset,
            _limits: Sentinel2RasterDecodeLimits,
        ) -> Result<Sentinel2RasterBand, String> {
            panic!("oversized STAC shape must be rejected before decoder allocation");
        }
    }

    #[test]
    fn rejects_oversized_stac_raster_shape_before_calling_decoder() {
        let metadata = StacAssetMetadata {
            key: "B04".to_owned(),
            href: "https://catalogue.example/B04.tif".to_owned(),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([20_000, 20_000]),
                transform: None,
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let limits = Sentinel2RasterDecodeLimits::new(10_000).unwrap();
        let result = calculate_sentinel2_ndvi_from_assets_with_limits(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            Some(&metadata),
            &asset("asset-pipeline-scene", "B08"),
            None,
            &NeverDecodeFixture,
            limits,
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::RasterTooLarge { asset_key: "B04" })
        );
    }

    #[test]
    fn rejects_zero_sized_stac_raster_shape_before_calling_decoder() {
        let metadata = StacAssetMetadata {
            key: "B04".to_owned(),
            href: "https://catalogue.example/B04.tif".to_owned(),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([0, 2]),
                transform: None,
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let result = calculate_sentinel2_ndvi_from_assets_with_limits(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            Some(&metadata),
            &asset("asset-pipeline-scene", "B08"),
            None,
            &NeverDecodeFixture,
            Sentinel2RasterDecodeLimits::default(),
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::RasterTooLarge { asset_key: "B04" })
        );
    }

    struct OversizedDecodedFixture;

    impl Sentinel2RasterDecoder for OversizedDecodedFixture {
        fn decode_reflectance_band(
            &self,
            asset: &StacDownloadedAsset,
            _limits: Sentinel2RasterDecodeLimits,
        ) -> Result<Sentinel2RasterBand, String> {
            Ok(Sentinel2RasterBand::new_georeferenced(
                asset.key.clone(),
                2,
                2,
                vec![Some(0.2); 4],
                Sentinel2RasterGrid::new(
                    "EPSG:32631",
                    [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0],
                ),
            ))
        }
    }

    #[test]
    fn rejects_decoded_raster_that_exceeds_the_decoder_pixel_budget() {
        let limits = Sentinel2RasterDecodeLimits::new(3).unwrap();
        let result = calculate_sentinel2_ndvi_from_assets_with_limits(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            None,
            &asset("asset-pipeline-scene", "B08"),
            None,
            &OversizedDecodedFixture,
            limits,
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::RasterTooLarge { asset_key: "B04" })
        );
    }

    #[test]
    fn decode_limits_reject_zero_and_default_to_four_megapixels_per_band() {
        assert!(Sentinel2RasterDecodeLimits::new(0).is_none());
        assert_eq!(
            Sentinel2RasterDecodeLimits::default().max_pixels(),
            4_000_000
        );
    }
    #[test]
    fn rejects_assets_from_another_scene_before_decoding() {
        let result = calculate_sentinel2_ndvi_from_assets(
            &evidence(),
            &asset("other-scene", "B04"),
            &asset("asset-pipeline-scene", "B08"),
            &FixtureDecoder,
        );
        assert_eq!(result, Err(Sentinel2AssetPipelineError::SceneMismatch));
    }

    struct StreamingWindowFixtureDecoder;

    impl Sentinel2RasterWindowDecoder for StreamingWindowFixtureDecoder {
        fn decode_aligned_windows<F>(
            &self,
            _red_asset: &StacDownloadedAsset,
            _red_metadata: Option<&StacAssetMetadata>,
            _nir_asset: &StacDownloadedAsset,
            _nir_metadata: Option<&StacAssetMetadata>,
            limits: Sentinel2RasterWindowDecodeLimits,
            mut consume_window: F,
        ) -> Result<(), Sentinel2RasterWindowStreamError>
        where
            F: FnMut(
                Sentinel2RasterBand,
                Sentinel2RasterBand,
            ) -> Result<(), Sentinel2AssetPipelineError>,
        {
            assert_eq!(limits.max_window_pixels(), 1);
            let window = |key: &str, value: f64, x: f64| {
                Sentinel2RasterBand::new_georeferenced(
                    key,
                    1,
                    1,
                    vec![Some(value)],
                    Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, x, 0.0, -10.0, 4100000.0]),
                )
            };
            consume_window(window("B04", 0.2, 500000.0), window("B08", 0.6, 500000.0))
                .map_err(Sentinel2RasterWindowStreamError::Consumer)?;
            consume_window(window("B04", 0.1, 500010.0), window("B08", 0.3, 500010.0))
                .map_err(Sentinel2RasterWindowStreamError::Consumer)?;
            Ok(())
        }
    }

    #[test]
    fn windowed_pipeline_processes_scene_larger_than_single_window_budget() {
        let product = calculate_sentinel2_ndvi_from_windowed_assets(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            None,
            &asset("asset-pipeline-scene", "B08"),
            None,
            &StreamingWindowFixtureDecoder,
            Sentinel2RasterWindowDecodeLimits::new(1).unwrap(),
        )
        .unwrap();
        assert_eq!(product.valid_pixels(), 2);
        assert!((product.mean() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn windowed_pipeline_rejects_a_window_over_the_memory_budget() {
        struct OversizedWindowDecoder;
        impl Sentinel2RasterWindowDecoder for OversizedWindowDecoder {
            fn decode_aligned_windows<F>(
                &self,
                _red_asset: &StacDownloadedAsset,
                _red_metadata: Option<&StacAssetMetadata>,
                _nir_asset: &StacDownloadedAsset,
                _nir_metadata: Option<&StacAssetMetadata>,
                _limits: Sentinel2RasterWindowDecodeLimits,
                mut consume_window: F,
            ) -> Result<(), Sentinel2RasterWindowStreamError>
            where
                F: FnMut(
                    Sentinel2RasterBand,
                    Sentinel2RasterBand,
                ) -> Result<(), Sentinel2AssetPipelineError>,
            {
                let grid = Sentinel2RasterGrid::new(
                    "EPSG:32631",
                    [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0],
                );
                consume_window(
                    Sentinel2RasterBand::new_georeferenced(
                        "B04",
                        2,
                        1,
                        vec![Some(0.2); 2],
                        grid.clone(),
                    ),
                    Sentinel2RasterBand::new_georeferenced("B08", 2, 1, vec![Some(0.6); 2], grid),
                )
                .map_err(Sentinel2RasterWindowStreamError::Consumer)
            }
        }
        let result = calculate_sentinel2_ndvi_from_windowed_assets(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            None,
            &asset("asset-pipeline-scene", "B08"),
            None,
            &OversizedWindowDecoder,
            Sentinel2RasterWindowDecodeLimits::new(1).unwrap(),
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::RasterTooLarge { asset_key: "B04" })
        );
    }

    #[test]
    fn window_stream_stops_decoding_when_consumer_rejects_a_window() {
        struct StopsAfterRejectedWindow;
        impl Sentinel2RasterWindowDecoder for StopsAfterRejectedWindow {
            fn decode_aligned_windows<F>(
                &self,
                _red_asset: &StacDownloadedAsset,
                _red_metadata: Option<&StacAssetMetadata>,
                _nir_asset: &StacDownloadedAsset,
                _nir_metadata: Option<&StacAssetMetadata>,
                _limits: Sentinel2RasterWindowDecodeLimits,
                mut consume_window: F,
            ) -> Result<(), Sentinel2RasterWindowStreamError>
            where
                F: FnMut(
                    Sentinel2RasterBand,
                    Sentinel2RasterBand,
                ) -> Result<(), Sentinel2AssetPipelineError>,
            {
                let grid = Sentinel2RasterGrid::new(
                    "EPSG:32631",
                    [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0],
                );
                consume_window(
                    Sentinel2RasterBand::new_georeferenced(
                        "B04",
                        2,
                        1,
                        vec![Some(0.2); 2],
                        grid.clone(),
                    ),
                    Sentinel2RasterBand::new_georeferenced("B08", 2, 1, vec![Some(0.6); 2], grid),
                )
                .map_err(Sentinel2RasterWindowStreamError::Consumer)?;
                panic!("decoder must not continue after consumer rejects a window");
            }
        }
        let result = calculate_sentinel2_ndvi_from_windowed_assets(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            None,
            &asset("asset-pipeline-scene", "B08"),
            None,
            &StopsAfterRejectedWindow,
            Sentinel2RasterWindowDecodeLimits::new(1).unwrap(),
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::RasterTooLarge { asset_key: "B04" })
        );
    }

    #[test]
    fn windowed_pipeline_rejects_conflicting_b04_b08_scene_grids_before_decoding() {
        struct NeverDecode;
        impl Sentinel2RasterWindowDecoder for NeverDecode {
            fn decode_aligned_windows<F>(
                &self,
                _red_asset: &StacDownloadedAsset,
                _red_metadata: Option<&StacAssetMetadata>,
                _nir_asset: &StacDownloadedAsset,
                _nir_metadata: Option<&StacAssetMetadata>,
                _limits: Sentinel2RasterWindowDecodeLimits,
                _consume_window: F,
            ) -> Result<(), Sentinel2RasterWindowStreamError>
            where
                F: FnMut(
                    Sentinel2RasterBand,
                    Sentinel2RasterBand,
                ) -> Result<(), Sentinel2AssetPipelineError>,
            {
                panic!("conflicting B04/B08 scene grids must be rejected before decoding");
            }
        }
        let metadata = |key: &str, origin_x: f64| StacAssetMetadata {
            key: key.to_owned(),
            href: format!("https://catalogue.example/{key}.tif"),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([1, 2]),
                transform: Some(vec![10.0, 0.0, origin_x, 0.0, -10.0, 4100000.0]),
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let result = calculate_sentinel2_ndvi_from_windowed_assets(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            Some(&metadata("B04", 500000.0)),
            &asset("asset-pipeline-scene", "B08"),
            Some(&metadata("B08", 500010.0)),
            &NeverDecode,
            Sentinel2RasterWindowDecodeLimits::default(),
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::StacRasterMetadataMismatch {
                asset_key: "B04/B08"
            })
        );
    }

    #[test]
    fn windowed_pipeline_rejects_partial_b08_scene_grid_metadata_before_decoding() {
        struct NeverDecode;
        impl Sentinel2RasterWindowDecoder for NeverDecode {
            fn decode_aligned_windows<F>(
                &self,
                _red_asset: &StacDownloadedAsset,
                _red_metadata: Option<&StacAssetMetadata>,
                _nir_asset: &StacDownloadedAsset,
                _nir_metadata: Option<&StacAssetMetadata>,
                _limits: Sentinel2RasterWindowDecodeLimits,
                _consume_window: F,
            ) -> Result<(), Sentinel2RasterWindowStreamError>
            where
                F: FnMut(
                    Sentinel2RasterBand,
                    Sentinel2RasterBand,
                ) -> Result<(), Sentinel2AssetPipelineError>,
            {
                panic!("partial B08 scene-grid metadata must be rejected before decoding");
            }
        }
        let metadata = StacAssetMetadata {
            key: "B08".to_owned(),
            href: "https://catalogue.example/B08.tif".to_owned(),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([100, 100]),
                transform: None,
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let result = calculate_sentinel2_ndvi_from_windowed_assets(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            None,
            &asset("asset-pipeline-scene", "B08"),
            Some(&metadata),
            &NeverDecode,
            Sentinel2RasterWindowDecodeLimits::default(),
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::InvalidWindowCoverage)
        );
    }

    #[test]
    fn windowed_pipeline_rejects_partial_scene_grid_metadata_instead_of_skipping_coverage() {
        struct NeverDecode;
        impl Sentinel2RasterWindowDecoder for NeverDecode {
            fn decode_aligned_windows<F>(
                &self,
                _red_asset: &StacDownloadedAsset,
                _red_metadata: Option<&StacAssetMetadata>,
                _nir_asset: &StacDownloadedAsset,
                _nir_metadata: Option<&StacAssetMetadata>,
                _limits: Sentinel2RasterWindowDecodeLimits,
                _consume_window: F,
            ) -> Result<(), Sentinel2RasterWindowStreamError>
            where
                F: FnMut(
                    Sentinel2RasterBand,
                    Sentinel2RasterBand,
                ) -> Result<(), Sentinel2AssetPipelineError>,
            {
                panic!("partial scene-grid metadata must be rejected before decoding");
            }
        }
        let metadata = StacAssetMetadata {
            key: "B04".to_owned(),
            href: "https://catalogue.example/B04.tif".to_owned(),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([100, 100]),
                transform: None,
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let result = calculate_sentinel2_ndvi_from_windowed_assets(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            Some(&metadata),
            &asset("asset-pipeline-scene", "B08"),
            None,
            &NeverDecode,
            Sentinel2RasterWindowDecodeLimits::default(),
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::InvalidWindowCoverage)
        );
    }

    #[test]
    fn window_decode_limits_allow_a_configurable_nonzero_window_count() {
        let defaults = Sentinel2RasterWindowDecodeLimits::default();
        assert_eq!(defaults.max_window_count(), 4096);
        assert_eq!(defaults.with_max_window_count(0), None);
        let expanded = defaults.with_max_window_count(8192).unwrap();
        assert_eq!(expanded.max_window_count(), 8192);
        assert_eq!(expanded.max_window_pixels(), defaults.max_window_pixels());
    }

    #[test]
    fn windowed_pipeline_honors_caller_selected_window_count() {
        struct ThreeWindows;
        impl Sentinel2RasterWindowDecoder for ThreeWindows {
            fn decode_aligned_windows<F>(
                &self,
                _red_asset: &StacDownloadedAsset,
                _red_metadata: Option<&StacAssetMetadata>,
                _nir_asset: &StacDownloadedAsset,
                _nir_metadata: Option<&StacAssetMetadata>,
                limits: Sentinel2RasterWindowDecodeLimits,
                mut consume_window: F,
            ) -> Result<(), Sentinel2RasterWindowStreamError>
            where
                F: FnMut(
                    Sentinel2RasterBand,
                    Sentinel2RasterBand,
                ) -> Result<(), Sentinel2AssetPipelineError>,
            {
                let grid = Sentinel2RasterGrid::new(
                    "EPSG:32631",
                    [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0],
                );
                for _ in 0..=limits.max_window_count() {
                    consume_window(
                        Sentinel2RasterBand::new_georeferenced(
                            "B04",
                            1,
                            1,
                            vec![Some(0.2)],
                            grid.clone(),
                        ),
                        Sentinel2RasterBand::new_georeferenced(
                            "B08",
                            1,
                            1,
                            vec![Some(0.6)],
                            grid.clone(),
                        ),
                    )
                    .map_err(Sentinel2RasterWindowStreamError::Consumer)?;
                }
                Ok(())
            }
        }
        let limits = Sentinel2RasterWindowDecodeLimits::default()
            .with_max_window_count(2)
            .unwrap();
        let result = calculate_sentinel2_ndvi_from_windowed_assets(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            None,
            &asset("asset-pipeline-scene", "B08"),
            None,
            &ThreeWindows,
            limits,
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::WindowCountLimitExceeded)
        );
    }

    #[test]
    fn windowed_pipeline_limits_window_count_without_stac_coverage_metadata() {
        struct ManyWindows;
        impl Sentinel2RasterWindowDecoder for ManyWindows {
            fn decode_aligned_windows<F>(
                &self,
                _red_asset: &StacDownloadedAsset,
                _red_metadata: Option<&StacAssetMetadata>,
                _nir_asset: &StacDownloadedAsset,
                _nir_metadata: Option<&StacAssetMetadata>,
                _limits: Sentinel2RasterWindowDecodeLimits,
                mut consume_window: F,
            ) -> Result<(), Sentinel2RasterWindowStreamError>
            where
                F: FnMut(
                    Sentinel2RasterBand,
                    Sentinel2RasterBand,
                ) -> Result<(), Sentinel2AssetPipelineError>,
            {
                let grid = Sentinel2RasterGrid::new(
                    "EPSG:32631",
                    [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0],
                );
                for _ in 0..=MAX_SENTINEL2_RASTER_WINDOWS {
                    consume_window(
                        Sentinel2RasterBand::new_georeferenced(
                            "B04",
                            1,
                            1,
                            vec![Some(0.2)],
                            grid.clone(),
                        ),
                        Sentinel2RasterBand::new_georeferenced(
                            "B08",
                            1,
                            1,
                            vec![Some(0.6)],
                            grid.clone(),
                        ),
                    )
                    .map_err(Sentinel2RasterWindowStreamError::Consumer)?;
                }
                Ok(())
            }
        }
        let result = calculate_sentinel2_ndvi_from_windowed_assets(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            None,
            &asset("asset-pipeline-scene", "B08"),
            None,
            &ManyWindows,
            Sentinel2RasterWindowDecodeLimits::default(),
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::WindowCountLimitExceeded)
        );
    }

    #[test]
    fn window_coverage_rejects_fractional_offsets_at_large_pixel_coordinates() {
        let metadata = StacAssetMetadata {
            key: "B04".to_owned(),
            href: "https://catalogue.example/B04.tif".to_owned(),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([1, 4_000_000_000]),
                transform: Some(vec![1.0, 0.0, 0.0, 0.0, -1.0, 0.0]),
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let mut coverage = WindowCoverage::from_metadata(Some(&metadata))
            .unwrap()
            .unwrap();
        let shifted = Sentinel2RasterBand::new_georeferenced(
            "B04",
            1,
            1,
            vec![Some(0.2)],
            Sentinel2RasterGrid::new(
                "EPSG:32631",
                [1.0, 0.0, 2_000_000_000_000.25, 0.0, -1.0, 0.0],
            ),
        );
        assert_eq!(
            coverage.record(&shifted),
            Err(Sentinel2AssetPipelineError::InvalidWindowCoverage)
        );
    }

    #[test]
    fn window_coverage_rejects_fractional_pixel_origin_offsets() {
        let metadata = StacAssetMetadata {
            key: "B04".to_owned(),
            href: "https://catalogue.example/B04.tif".to_owned(),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([1, 1]),
                transform: Some(vec![10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]),
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let mut coverage = WindowCoverage::from_metadata(Some(&metadata))
            .unwrap()
            .unwrap();
        let shifted = Sentinel2RasterBand::new_georeferenced(
            "B04",
            1,
            1,
            vec![Some(0.2)],
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500002.5, 0.0, -10.0, 4100000.0]),
        );
        assert_eq!(
            coverage.record(&shifted),
            Err(Sentinel2AssetPipelineError::InvalidWindowCoverage)
        );
    }

    #[test]
    fn window_coverage_stops_after_maximum_window_count() {
        let metadata = StacAssetMetadata {
            key: "B04".to_owned(),
            href: "https://catalogue.example/B04.tif".to_owned(),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([1, 4097]),
                transform: Some(vec![10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]),
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let mut coverage = WindowCoverage::from_metadata(Some(&metadata))
            .unwrap()
            .unwrap();
        for column in 0..4097 {
            let band = Sentinel2RasterBand::new_georeferenced(
                "B04",
                1,
                1,
                vec![Some(0.2)],
                Sentinel2RasterGrid::new(
                    "EPSG:32631",
                    [
                        10.0,
                        0.0,
                        500000.0 + column as f64 * 10.0,
                        0.0,
                        -10.0,
                        4100000.0,
                    ],
                ),
            );
            let result = coverage.record(&band);
            if column == 4096 {
                assert_eq!(
                    result,
                    Err(Sentinel2AssetPipelineError::WindowCountLimitExceeded)
                );
            } else {
                assert_eq!(result, Ok(()));
            }
        }
    }

    #[test]
    fn window_coverage_maps_rotated_and_sheared_affine_windows_to_scene_pixels() {
        let metadata = StacAssetMetadata {
            key: "B04".to_owned(),
            href: "https://catalogue.example/B04.tif".to_owned(),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([2, 2]),
                transform: Some(vec![10.0, 2.0, 500000.0, 1.0, -10.0, 4100000.0]),
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let mut coverage = WindowCoverage::from_metadata(Some(&metadata))
            .unwrap()
            .unwrap();
        let scene = [10.0, 2.0, 500000.0, 1.0, -10.0, 4100000.0];
        // Pixel (column=0,row=0), then (column=1,row=0). The affine
        // rotation/shear terms must be inverted, not treated as north-up.
        coverage
            .record(&Sentinel2RasterBand::new_georeferenced(
                "B04",
                1,
                2,
                vec![Some(0.2); 2],
                Sentinel2RasterGrid::new("EPSG:32631", scene),
            ))
            .unwrap();
        let shifted = [
            scene[0],
            scene[1],
            scene[2] + scene[0],
            scene[3],
            scene[4],
            scene[5] + scene[3],
        ];
        coverage
            .record(&Sentinel2RasterBand::new_georeferenced(
                "B04",
                1,
                2,
                vec![Some(0.2); 2],
                Sentinel2RasterGrid::new("EPSG:32631", shifted),
            ))
            .unwrap();
        assert_eq!(coverage.finish(), Ok(()));
    }

    #[test]
    fn windowed_pipeline_rejects_incomplete_scene_coverage() {
        struct OneWindowOnly;
        impl Sentinel2RasterWindowDecoder for OneWindowOnly {
            fn decode_aligned_windows<F>(
                &self,
                _red_asset: &StacDownloadedAsset,
                _red_metadata: Option<&StacAssetMetadata>,
                _nir_asset: &StacDownloadedAsset,
                _nir_metadata: Option<&StacAssetMetadata>,
                _limits: Sentinel2RasterWindowDecodeLimits,
                mut consume_window: F,
            ) -> Result<(), Sentinel2RasterWindowStreamError>
            where
                F: FnMut(
                    Sentinel2RasterBand,
                    Sentinel2RasterBand,
                ) -> Result<(), Sentinel2AssetPipelineError>,
            {
                let grid = Sentinel2RasterGrid::new(
                    "EPSG:32631",
                    [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0],
                );
                consume_window(
                    Sentinel2RasterBand::new_georeferenced(
                        "B04",
                        1,
                        1,
                        vec![Some(0.2)],
                        grid.clone(),
                    ),
                    Sentinel2RasterBand::new_georeferenced("B08", 1, 1, vec![Some(0.6)], grid),
                )
                .map_err(Sentinel2RasterWindowStreamError::Consumer)
            }
        }
        let metadata = |key: &str| StacAssetMetadata {
            key: key.to_owned(),
            href: format!("https://catalogue.example/{key}.tif"),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([1, 2]),
                transform: Some(vec![10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]),
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let result = calculate_sentinel2_ndvi_from_windowed_assets(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            Some(&metadata("B04")),
            &asset("asset-pipeline-scene", "B08"),
            Some(&metadata("B08")),
            &OneWindowOnly,
            Sentinel2RasterWindowDecodeLimits::default(),
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::IncompleteWindowCoverage)
        );
    }

    #[test]
    fn windowed_pipeline_rejects_overlapping_windows() {
        struct DuplicateWindow;
        impl Sentinel2RasterWindowDecoder for DuplicateWindow {
            fn decode_aligned_windows<F>(
                &self,
                _red_asset: &StacDownloadedAsset,
                _red_metadata: Option<&StacAssetMetadata>,
                _nir_asset: &StacDownloadedAsset,
                _nir_metadata: Option<&StacAssetMetadata>,
                _limits: Sentinel2RasterWindowDecodeLimits,
                mut consume_window: F,
            ) -> Result<(), Sentinel2RasterWindowStreamError>
            where
                F: FnMut(
                    Sentinel2RasterBand,
                    Sentinel2RasterBand,
                ) -> Result<(), Sentinel2AssetPipelineError>,
            {
                let grid = Sentinel2RasterGrid::new(
                    "EPSG:32631",
                    [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0],
                );
                for _ in 0..2 {
                    consume_window(
                        Sentinel2RasterBand::new_georeferenced(
                            "B04",
                            1,
                            1,
                            vec![Some(0.2)],
                            grid.clone(),
                        ),
                        Sentinel2RasterBand::new_georeferenced(
                            "B08",
                            1,
                            1,
                            vec![Some(0.6)],
                            grid.clone(),
                        ),
                    )
                    .map_err(Sentinel2RasterWindowStreamError::Consumer)?;
                }
                Ok(())
            }
        }
        let metadata = |key: &str| StacAssetMetadata {
            key: key.to_owned(),
            href: format!("https://catalogue.example/{key}.tif"),
            media_type: Some("image/tiff".to_owned()),
            roles: vec!["data".to_owned()],
            raster_bands: None,
            projection: Some(crate::StacAssetProjectionMetadata {
                shape: Some([1, 2]),
                transform: Some(vec![10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]),
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        };
        let result = calculate_sentinel2_ndvi_from_windowed_assets(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            Some(&metadata("B04")),
            &asset("asset-pipeline-scene", "B08"),
            Some(&metadata("B08")),
            &DuplicateWindow,
            Sentinel2RasterWindowDecodeLimits::default(),
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::InvalidWindowCoverage)
        );
    }

    #[test]
    fn window_stream_preserves_decoder_failures_as_decode_errors() {
        struct FailingWindowDecoder;
        impl Sentinel2RasterWindowDecoder for FailingWindowDecoder {
            fn decode_aligned_windows<F>(
                &self,
                _red_asset: &StacDownloadedAsset,
                _red_metadata: Option<&StacAssetMetadata>,
                _nir_asset: &StacDownloadedAsset,
                _nir_metadata: Option<&StacAssetMetadata>,
                _limits: Sentinel2RasterWindowDecodeLimits,
                _consume_window: F,
            ) -> Result<(), Sentinel2RasterWindowStreamError>
            where
                F: FnMut(
                    Sentinel2RasterBand,
                    Sentinel2RasterBand,
                ) -> Result<(), Sentinel2AssetPipelineError>,
            {
                Err(Sentinel2RasterWindowStreamError::Decode(
                    "corrupt raster block".to_owned(),
                ))
            }
        }
        let result = calculate_sentinel2_ndvi_from_windowed_assets(
            &evidence(),
            &asset("asset-pipeline-scene", "B04"),
            None,
            &asset("asset-pipeline-scene", "B08"),
            None,
            &FailingWindowDecoder,
            Sentinel2RasterWindowDecodeLimits::default(),
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::Decode {
                asset_key: "B04/B08 windows",
                reason: "corrupt raster block".to_owned(),
            })
        );
    }

    #[test]
    fn rejects_reversed_or_unexpected_band_assets() {
        let result = calculate_sentinel2_ndvi_from_assets(
            &evidence(),
            &asset("asset-pipeline-scene", "B08"),
            &asset("asset-pipeline-scene", "B04"),
            &FixtureDecoder,
        );
        assert_eq!(
            result,
            Err(Sentinel2AssetPipelineError::BandIdentityMismatch)
        );
    }
}
