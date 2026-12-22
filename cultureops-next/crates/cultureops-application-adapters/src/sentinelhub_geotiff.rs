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

/// Errors that distinguish malformed data from unsupported raster layouts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SentinelHubGeoTiffError {
    InvalidTiff(String),
    EmptyRaster,
    UnsupportedRasterLayout,
    MissingCrs,
    MissingTransform,
    InvalidTransform,
}

/// Validates the TIFF directory, IEEE FLOAT32 band type, CRS and affine grid.
/// This intentionally does not decode sample pixels or persist the raster.
pub fn inspect_sentinelhub_ndvi_geotiff(
    bytes: &[u8],
) -> Result<SentinelHubNdviGeoTiffMetadata, SentinelHubGeoTiffError> {
    let file = GeoTiffFile::from_bytes(bytes.to_vec())
        .map_err(|error| SentinelHubGeoTiffError::InvalidTiff(error.to_string()))?;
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
    fn rejects_non_geotiff_payloads() {
        assert!(matches!(
            inspect_sentinelhub_ndvi_geotiff(br#"{"error":"not a TIFF"}"#),
            Err(SentinelHubGeoTiffError::InvalidTiff(_))
        ));
    }
}
