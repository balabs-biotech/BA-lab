//! Validation of provider-produced single-band FLOAT32 NDVI GeoTIFFs.

use geotiff_reader::GeoTiffFile;

/// Spatial and storage metadata validated from one downloaded NDVI GeoTIFF.
#[derive(Clone, Debug, PartialEq)]
pub struct SentinelHubNdviGeoTiffMetadata {
    pub width: usize,
    pub height: usize,
    pub crs: String,
    pub transform: [f64; 6],
    pub nodata: Option<f64>,
}

/// Streaming summary of NDVI values; no raster-sized sample buffer is retained.
#[derive(Clone, Debug, PartialEq)]
pub struct SentinelHubNdviStatistics {
    pub metadata: SentinelHubNdviGeoTiffMetadata,
    pub valid_pixels: usize,
    pub no_data_pixels: usize,
    pub minimum: Option<f32>,
    pub maximum: Option<f32>,
    pub mean: Option<f64>,
}

/// Errors that distinguish malformed data from unsupported raster layouts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SentinelHubGeoTiffError {
    InvalidTiff(String),
    EmptyRaster,
    UnsupportedRasterLayout,
    MissingCrs,
    MissingTransform,
    InvalidTransform,
    InvalidWindow,
    InvalidPixelValue,
    StatisticsOverflow,
}

/// Reads a bounded NDVI window. NaN/NoData become None; invalid values are rejected.
pub fn read_sentinelhub_ndvi_window(
    bytes: &[u8],
    row: usize,
    column: usize,
    rows: usize,
    columns: usize,
) -> Result<Vec<Option<f32>>, SentinelHubGeoTiffError> {
    let file = GeoTiffFile::from_bytes(bytes.to_vec())
        .map_err(|e| SentinelHubGeoTiffError::InvalidTiff(e.to_string()))?;
    let metadata = inspect_open_sentinelhub_ndvi_geotiff(&file)?;
    read_open_sentinelhub_ndvi_window(&file, &metadata, row, column, rows, columns)
}

fn read_open_sentinelhub_ndvi_window(
    file: &GeoTiffFile,
    metadata: &SentinelHubNdviGeoTiffMetadata,
    row: usize,
    column: usize,
    rows: usize,
    columns: usize,
) -> Result<Vec<Option<f32>>, SentinelHubGeoTiffError> {
    let row_end = row
        .checked_add(rows)
        .ok_or(SentinelHubGeoTiffError::InvalidWindow)?;
    let column_end = column
        .checked_add(columns)
        .ok_or(SentinelHubGeoTiffError::InvalidWindow)?;
    if rows == 0 || columns == 0 || row_end > metadata.height || column_end > metadata.width {
        return Err(SentinelHubGeoTiffError::InvalidWindow);
    }
    let samples = file
        .read_band_window::<f32>(0, row, column, rows, columns)
        .map_err(|e| SentinelHubGeoTiffError::InvalidTiff(e.to_string()))?;
    if samples.len() != rows.saturating_mul(columns) {
        return Err(SentinelHubGeoTiffError::InvalidWindow);
    }
    samples
        .into_iter()
        .map(|sample| {
            let value = f64::from(sample);
            if sample.is_nan() || metadata.nodata.is_some_and(|nodata| value == nodata) {
                Ok(None)
            } else if !sample.is_finite() || !(-1.0..=1.0).contains(&value) {
                Err(SentinelHubGeoTiffError::InvalidPixelValue)
            } else {
                Ok(Some(sample))
            }
        })
        .collect()
}

/// Aggregates NDVI in bounded windows. A zero budget is rejected; the
/// configured budget is the maximum number of decoded samples per window.
pub fn summarize_sentinelhub_ndvi_geotiff(
    bytes: &[u8],
    max_window_pixels: usize,
) -> Result<SentinelHubNdviStatistics, SentinelHubGeoTiffError> {
    if max_window_pixels == 0 {
        return Err(SentinelHubGeoTiffError::InvalidWindow);
    }
    let file = GeoTiffFile::from_bytes(bytes.to_vec())
        .map_err(|error| SentinelHubGeoTiffError::InvalidTiff(error.to_string()))?;
    let metadata = inspect_open_sentinelhub_ndvi_geotiff(&file)?;
    let window_width = (max_window_pixels as f64).sqrt().floor() as usize;
    let window_width = window_width.max(1).min(metadata.width);
    let window_height = (max_window_pixels / window_width)
        .max(1)
        .min(metadata.height);
    let mut valid_pixels = 0usize;
    let mut no_data_pixels = 0usize;
    let mut sum = 0.0_f64;
    let mut minimum: Option<f32> = None;
    let mut maximum: Option<f32> = None;

    for row in (0..metadata.height).step_by(window_height) {
        let rows = window_height.min(metadata.height - row);
        for column in (0..metadata.width).step_by(window_width) {
            let columns = window_width.min(metadata.width - column);
            for sample in
                read_open_sentinelhub_ndvi_window(&file, &metadata, row, column, rows, columns)?
            {
                match sample {
                    Some(value) => {
                        valid_pixels = valid_pixels
                            .checked_add(1)
                            .ok_or(SentinelHubGeoTiffError::StatisticsOverflow)?;
                        sum += f64::from(value);
                        minimum = Some(minimum.map_or(value, |current| current.min(value)));
                        maximum = Some(maximum.map_or(value, |current| current.max(value)));
                    }
                    None => {
                        no_data_pixels = no_data_pixels
                            .checked_add(1)
                            .ok_or(SentinelHubGeoTiffError::StatisticsOverflow)?;
                    }
                }
            }
        }
    }
    let mean = if valid_pixels > 0 {
        Some(sum / valid_pixels as f64)
    } else {
        None
    };
    Ok(SentinelHubNdviStatistics {
        metadata,
        valid_pixels,
        no_data_pixels,
        minimum,
        maximum,
        mean,
    })
}

/// Validates the TIFF directory, IEEE FLOAT32 band type, CRS and affine grid.
/// This intentionally does not decode sample pixels or persist the raster.
pub fn inspect_sentinelhub_ndvi_geotiff(
    bytes: &[u8],
) -> Result<SentinelHubNdviGeoTiffMetadata, SentinelHubGeoTiffError> {
    let file = GeoTiffFile::from_bytes(bytes.to_vec())
        .map_err(|error| SentinelHubGeoTiffError::InvalidTiff(error.to_string()))?;
    inspect_open_sentinelhub_ndvi_geotiff(&file)
}

fn inspect_open_sentinelhub_ndvi_geotiff(
    file: &GeoTiffFile,
) -> Result<SentinelHubNdviGeoTiffMetadata, SentinelHubGeoTiffError> {
    let width = file.width() as usize;
    let height = file.height() as usize;
    if width == 0 || height == 0 {
        return Err(SentinelHubGeoTiffError::EmptyRaster);
    }
    if file.band_count() != 1 {
        return Err(SentinelHubGeoTiffError::UnsupportedRasterLayout);
    }
    let ifd = file
        .tiff()
        .ifd(file.base_ifd_index())
        .map_err(|error| SentinelHubGeoTiffError::InvalidTiff(error.to_string()))?;
    if ifd.bits_per_sample() != [32] || ifd.sample_format() != [3] {
        return Err(SentinelHubGeoTiffError::UnsupportedRasterLayout);
    }
    let epsg = file.epsg().ok_or(SentinelHubGeoTiffError::MissingCrs)?;
    let geo = file
        .transform()
        .ok_or(SentinelHubGeoTiffError::MissingTransform)?;
    let transform = [
        geo.pixel_width,
        geo.skew_x,
        geo.origin_x,
        geo.skew_y,
        geo.pixel_height,
        geo.origin_y,
    ];
    if transform.iter().any(|value| !value.is_finite()) {
        return Err(SentinelHubGeoTiffError::InvalidTransform);
    }
    let determinant = transform[0] * transform[4] - transform[1] * transform[3];
    if !determinant.is_finite() || determinant.abs() <= f64::EPSILON {
        return Err(SentinelHubGeoTiffError::InvalidTransform);
    }
    let nodata = file
        .nodata()
        .map(str::parse::<f64>)
        .transpose()
        .map_err(|_| SentinelHubGeoTiffError::InvalidTiff("NoData tag is not numeric".into()))?;
    Ok(SentinelHubNdviGeoTiffMetadata {
        width,
        height,
        crs: format!("EPSG:{epsg}"),
        transform,
        nodata,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use geotiff_writer::GeoTiffBuilder;
    use ndarray::Array2;

    #[test]
    fn validates_float32_ndvi_geotiff_spatial_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ndvi.tif");
        let data = Array2::from_shape_vec((4, 4), vec![0.25_f32; 16]).unwrap();
        GeoTiffBuilder::new(4, 4)
            .epsg(32631)
            .pixel_scale(10.0, 10.0)
            .origin(500_000.0, 4_500_000.0)
            .write_2d(&path, data.view())
            .unwrap();
        let bytes = std::fs::read(path).unwrap();

        let metadata = inspect_sentinelhub_ndvi_geotiff(&bytes).unwrap();
        assert_eq!((metadata.width, metadata.height), (4, 4));
        assert_eq!(metadata.crs, "EPSG:32631");
        assert_eq!(
            metadata.transform,
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_500_000.0]
        );
    }

    #[test]
    fn reads_bounded_ndvi_window_and_maps_nan_to_nodata() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ndvi-window.tif");
        let data = Array2::from_shape_vec(
            (4, 4),
            vec![
                f32::NAN,
                -0.5,
                0.0,
                0.25,
                0.5,
                0.75,
                1.0,
                -1.0,
                0.1,
                0.2,
                0.3,
                0.4,
                0.6,
                0.7,
                0.8,
                0.9,
            ],
        )
        .unwrap();
        GeoTiffBuilder::new(4, 4)
            .epsg(32631)
            .pixel_scale(10.0, 10.0)
            .origin(500_000.0, 4_500_000.0)
            .write_2d(&path, data.view())
            .unwrap();
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(
            read_sentinelhub_ndvi_window(&bytes, 0, 1, 2, 2).unwrap(),
            vec![Some(-0.5), Some(0.0), Some(0.75), Some(1.0)]
        );
        assert!(matches!(
            read_sentinelhub_ndvi_window(&bytes, 3, 3, 2, 2),
            Err(SentinelHubGeoTiffError::InvalidWindow)
        ));
    }

    #[test]
    fn rejects_finite_ndvi_samples_outside_physical_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("invalid-ndvi.tif");
        let data = Array2::from_elem((2, 2), 1.25_f32);
        GeoTiffBuilder::new(2, 2)
            .epsg(32631)
            .pixel_scale(10.0, 10.0)
            .origin(500_000.0, 4_500_000.0)
            .write_2d(&path, data.view())
            .unwrap();
        let bytes = std::fs::read(path).unwrap();
        assert!(matches!(
            read_sentinelhub_ndvi_window(&bytes, 0, 0, 2, 2),
            Err(SentinelHubGeoTiffError::InvalidPixelValue)
        ));
    }

    #[test]
    fn rejects_non_geotiff_payloads() {
        assert!(matches!(
            inspect_sentinelhub_ndvi_geotiff(br#"{"error":"not a TIFF"}"#),
            Err(SentinelHubGeoTiffError::InvalidTiff(_))
        ));
    }
    #[test]
    fn summarizes_all_nodata_raster_without_dividing_by_zero() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("all-nodata.ndvi.tif");
        let data = Array2::from_elem((2, 2), f32::NAN);
        GeoTiffBuilder::new(2, 2)
            .epsg(32631)
            .pixel_scale(10.0, 10.0)
            .origin(500_000.0, 4_500_000.0)
            .write_2d(&path, data.view())
            .unwrap();
        let bytes = std::fs::read(path).unwrap();

        let statistics = summarize_sentinelhub_ndvi_geotiff(&bytes, 2).unwrap();

        assert_eq!(statistics.valid_pixels, 0);
        assert_eq!(statistics.no_data_pixels, 4);
        assert_eq!(statistics.minimum, None);
        assert_eq!(statistics.maximum, None);
        assert_eq!(statistics.mean, None);
    }

}
