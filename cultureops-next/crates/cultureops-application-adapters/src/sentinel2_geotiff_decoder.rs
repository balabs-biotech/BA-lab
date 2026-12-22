//! Bounded-window GeoTIFF decoder for Sentinel-2 single-band assets.
use geotiff_reader::GeoTiffFile;

use crate::{
    Sentinel2AssetPipelineError, Sentinel2RasterBand, Sentinel2RasterGrid,
    Sentinel2RasterWindowDecodeLimits, Sentinel2RasterWindowDecoder,
    Sentinel2RasterWindowStreamError, StacAssetMetadata, StacDownloadedAsset,
};

/// Decodes paired unsigned-16-bit B04/B08 GeoTIFF assets in bounded windows.
///
/// Encoded assets are currently supplied as complete byte buffers by the STAC
/// transport. Decoded sample memory is window-bounded; encoded buffers remain
/// resident until processing completes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sentinel2GeoTiffWindowDecoder;

struct OpenBand<'a> {
    file: GeoTiffFile,
    key: &'static str,
    width: usize,
    height: usize,
    crs: String,
    transform: [f64; 6],
    nodata: Option<f64>,
    calibration: Option<&'a crate::StacRasterBandMetadata>,
}

impl<'a> OpenBand<'a> {
    fn open(
        asset: &'a StacDownloadedAsset,
        metadata: Option<&'a StacAssetMetadata>,
        key: &'static str,
    ) -> Result<Self, String> {
        if asset.key != key || asset.bytes.is_empty() {
            return Err(format!(
                "{key} asset identity is invalid or its body is empty"
            ));
        }
        let file = GeoTiffFile::from_bytes(asset.bytes.clone())
            .map_err(|error| format!("cannot open {key} GeoTIFF: {error}"))?;
        let width = file.width() as usize;
        let height = file.height() as usize;
        if width == 0 || height == 0 || file.band_count() != 1 {
            return Err(format!("{key} must be a non-empty single-band raster"));
        }
        let ifd = file
            .tiff()
            .ifd(file.base_ifd_index())
            .map_err(|error| format!("cannot inspect {key} IFD: {error}"))?;
        if ifd.bits_per_sample() != [16] || ifd.sample_format() != [1] {
            return Err(format!("{key} must use unsigned 16-bit samples"));
        }

        let epsg = file
            .epsg()
            .ok_or_else(|| format!("{key} has no GeoTIFF EPSG code"))?;
        let geo = file
            .transform()
            .ok_or_else(|| format!("{key} has no affine transform"))?;
        let transform = [
            geo.pixel_width,
            geo.skew_x,
            geo.origin_x,
            geo.skew_y,
            geo.pixel_height,
            geo.origin_y,
        ];
        if transform.iter().any(|value| !value.is_finite()) {
            return Err(format!("{key} transform contains non-finite values"));
        }
        let nodata = file
            .nodata()
            .map(str::parse::<f64>)
            .transpose()
            .map_err(|_| format!("{key} NoData tag is not numeric"))?;
        let calibration = match metadata.and_then(|asset| asset.raster_bands.as_deref()) {
            Some([band]) => Some(band),
            Some(_) => return Err(format!("{key} STAC raster metadata must contain one band")),
            None => None,
        };

        if let Some(projection) = metadata.and_then(|asset| asset.projection.as_ref()) {
            if projection
                .shape
                .is_some_and(|shape| shape != [file.height(), file.width()])
            {
                return Err(format!("{key} dimensions disagree with STAC"));
            }
            if projection.epsg.is_some_and(|code| code != epsg) {
                return Err(format!("{key} EPSG disagrees with STAC"));
            }
            if let Some(stac_grid) = projection.to_sentinel2_raster_grid() {
                let raster_grid = Sentinel2RasterGrid::new(format!("EPSG:{epsg}"), transform);
                if !same_grid(&stac_grid, &raster_grid) {
                    return Err(format!("{key} affine transform disagrees with STAC"));
                }
            }
        }

        Ok(Self {
            file,
            key,
            width,
            height,
            crs: format!("EPSG:{epsg}"),
            transform,
            nodata,
            calibration,
        })
    }

    fn read_window(
        &self,
        row: usize,
        column: usize,
        rows: usize,
        columns: usize,
    ) -> Result<Sentinel2RasterBand, String> {
        let decoded = self
            .file
            .read_band_window::<u16>(0, row, column, rows, columns)
            .map_err(|error| format!("{} window decode failed: {error}", self.key))?;
        if decoded.len() != rows.saturating_mul(columns) {
            return Err(format!("{} returned an incomplete raster window", self.key));
        }
        let samples = decoded
            .iter()
            .map(|sample| {
                let raw = f64::from(*sample);
                if self.nodata.is_some_and(|nodata| raw == nodata) {
                    None
                } else if let Some(calibration) = self.calibration {
                    calibration.calibrate_sample(raw)
                } else {
                    Some(raw)
                }
            })
            .collect();

        let mut transform = self.transform;
        transform[2] += column as f64 * self.transform[0] + row as f64 * self.transform[1];
        transform[5] += column as f64 * self.transform[3] + row as f64 * self.transform[4];
        Ok(Sentinel2RasterBand::new_georeferenced(
            self.key,
            columns,
            rows,
            samples,
            Sentinel2RasterGrid::new(self.crs.clone(), transform),
        ))
    }
}

impl Sentinel2RasterWindowDecoder for Sentinel2GeoTiffWindowDecoder {
    fn decode_aligned_windows<F>(
        &self,
        red_asset: &StacDownloadedAsset,
        red_metadata: Option<&StacAssetMetadata>,
        nir_asset: &StacDownloadedAsset,
        nir_metadata: Option<&StacAssetMetadata>,
        limits: Sentinel2RasterWindowDecodeLimits,
        mut consume_window: F,
    ) -> Result<(), Sentinel2RasterWindowStreamError>
    where
        F: FnMut(
            Sentinel2RasterBand,
            Sentinel2RasterBand,
        ) -> Result<(), Sentinel2AssetPipelineError>,
    {
        if red_asset.scene_id != nir_asset.scene_id {
            return Err(decode_error("B04 and B08 belong to different scenes"));
        }
        let red = OpenBand::open(red_asset, red_metadata, "B04").map_err(decode_error)?;
        let nir = OpenBand::open(nir_asset, nir_metadata, "B08").map_err(decode_error)?;
        if red.width != nir.width
            || red.height != nir.height
            || red.crs != nir.crs
            || !same_transform(red.transform, nir.transform)
        {
            return Err(decode_error("B04 and B08 GeoTIFF grids do not match"));
        }

        let max_pixels = limits.max_window_pixels();
        let window_width = (max_pixels as f64).sqrt().floor() as usize;
        if window_width == 0 {
            return Err(decode_error("window pixel budget is zero"));
        }
        let window_width = window_width.min(red.width);
        let window_height = (max_pixels / window_width).max(1).min(red.height);
        let across = red.width.div_ceil(window_width);
        let down = red.height.div_ceil(window_height);
        let count = across
            .checked_mul(down)
            .ok_or_else(|| decode_error("window count overflow"))?;
        if count > limits.max_window_count() {
            return Err(decode_error(format!(
                "scene requires {count} windows, limit is {}",
                limits.max_window_count()
            )));
        }

        for row in (0..red.height).step_by(window_height) {
            let rows = window_height.min(red.height - row);
            for column in (0..red.width).step_by(window_width) {
                let columns = window_width.min(red.width - column);
                let red_window = red
                    .read_window(row, column, rows, columns)
                    .map_err(decode_error)?;
                let nir_window = nir
                    .read_window(row, column, rows, columns)
                    .map_err(decode_error)?;
                consume_window(red_window, nir_window)
                    .map_err(Sentinel2RasterWindowStreamError::Consumer)?;
            }
        }
        Ok(())
    }
}

fn decode_error(message: impl Into<String>) -> Sentinel2RasterWindowStreamError {
    Sentinel2RasterWindowStreamError::Decode(message.into())
}

fn same_grid(left: &Sentinel2RasterGrid, right: &Sentinel2RasterGrid) -> bool {
    left.crs() == right.crs() && same_transform(*left.transform(), *right.transform())
}

fn same_transform(left: [f64; 6], right: [f64; 6]) -> bool {
    left.iter().zip(right.iter()).all(|(left, right)| {
        (left - right).abs() <= 1e-9_f64.max(left.abs().max(right.abs()) * 1e-12)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use geotiff_writer::GeoTiffBuilder;
    use ndarray::Array2;
    use std::{fs, path::Path};

    fn bytes(path: &Path, values: Vec<u16>, epsg: u16) -> Vec<u8> {
        let data = Array2::from_shape_vec((8, 8), values).unwrap();
        GeoTiffBuilder::new(8, 8)
            .epsg(epsg)
            .pixel_scale(10.0, 10.0)
            .origin(500_000.0, 4_500_000.0)
            .tile_size(4, 4)
            .write_2d(path, data.view())
            .unwrap();
        fs::read(path).unwrap()
    }

    fn asset(key: &str, data: Vec<u8>) -> StacDownloadedAsset {
        StacDownloadedAsset {
            scene_id: "scene-1".into(),
            key: key.into(),
            media_type: Some("image/tiff".into()),
            content_type: Some("image/tiff".into()),
            bytes: data,
        }
    }

    #[test]
    fn decodes_aligned_windows_and_preserves_spatial_offsets() {
        let dir = tempfile::tempdir().unwrap();
        let red = asset(
            "B04",
            bytes(
                &dir.path().join("red.tif"),
                (0..64).map(|v| 2_000 + v).collect(),
                32631,
            ),
        );
        let nir = asset(
            "B08",
            bytes(
                &dir.path().join("nir.tif"),
                (0..64).map(|v| 6_000 + v).collect(),
                32631,
            ),
        );
        let limits = Sentinel2RasterWindowDecodeLimits::new(16)
            .unwrap()
            .with_max_window_count(4)
            .unwrap();
        let mut windows = Vec::new();
        Sentinel2GeoTiffWindowDecoder
            .decode_aligned_windows(&red, None, &nir, None, limits, |r, n| {
                windows.push((r, n));
                Ok(())
            })
            .unwrap();

        assert_eq!(windows.len(), 4);
        assert_eq!((windows[0].0.width(), windows[0].0.height()), (4, 4));
        assert_eq!(windows[0].0.grid().unwrap().crs(), "EPSG:32631");
        assert_eq!(windows[1].0.grid().unwrap().transform()[2], 500_040.0);
        assert_eq!(windows[2].0.grid().unwrap().transform()[5], 4_499_960.0);
        assert_eq!(windows[0].0.samples()[0], Some(2_000.0));
        assert_eq!(windows[0].1.samples()[0], Some(6_000.0));
    }

    #[test]
    fn rejects_mismatched_crs_before_emitting_any_window() {
        let dir = tempfile::tempdir().unwrap();
        let red = asset(
            "B04",
            bytes(&dir.path().join("red.tif"), vec![2_000; 64], 32631),
        );
        let nir = asset(
            "B08",
            bytes(&dir.path().join("nir.tif"), vec![6_000; 64], 32632),
        );
        let mut emitted = false;
        let result = Sentinel2GeoTiffWindowDecoder.decode_aligned_windows(
            &red,
            None,
            &nir,
            None,
            Sentinel2RasterWindowDecodeLimits::default(),
            |_, _| {
                emitted = true;
                Ok(())
            },
        );
        assert!(matches!(
            result,
            Err(Sentinel2RasterWindowStreamError::Decode(_))
        ));
        assert!(!emitted);
    }
}
