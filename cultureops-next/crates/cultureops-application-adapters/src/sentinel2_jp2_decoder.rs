//! Bounded-size native-bit-depth JPEG 2000 decoder for Sentinel-2 single-band assets.
//!
//! The decoder deliberately implements the full-raster adapter, not the
//! window-streaming adapter: the selected image is fully decoded by the
//! codec, so the pixel budget is checked from the JP2 header before allocation.
//! Full 10 m Sentinel-2 scenes normally exceed the default budget and must use
//! a future region/window-capable decode path rather than bypassing this limit.

use crate::{
    Sentinel2RasterBand, Sentinel2RasterDecodeLimits, Sentinel2RasterDecoder, Sentinel2RasterGrid,
    StacAssetMetadata, StacDownloadedAsset,
};
use dicom_toolkit_jpeg2000::{DecodeSettings, Image};

/// Pure-Rust JPEG 2000 decoder preserving unsigned 16-bit reflectance samples.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sentinel2Jp2RasterDecoder;

impl Sentinel2RasterDecoder for Sentinel2Jp2RasterDecoder {
    fn decode_reflectance_band(
        &self,
        _asset: &StacDownloadedAsset,
        _limits: Sentinel2RasterDecodeLimits,
    ) -> Result<Sentinel2RasterBand, String> {
        Err("Sentinel-2 JP2 decoding requires STAC projection metadata".into())
    }

    fn decode_reflectance_band_with_metadata(
        &self,
        asset: &StacDownloadedAsset,
        metadata: Option<&StacAssetMetadata>,
        limits: Sentinel2RasterDecodeLimits,
    ) -> Result<Sentinel2RasterBand, String> {
        if !matches!(asset.key.as_str(), "B04" | "B08") {
            return Err("Sentinel-2 JP2 asset must be B04 or B08".into());
        }
        if asset.bytes.is_empty() {
            return Err("Sentinel-2 JP2 asset body is empty".into());
        }
        for declared_type in [asset.media_type.as_deref(), asset.content_type.as_deref()]
            .into_iter()
            .flatten()
        {
            let media_type = declared_type.split(';').next().unwrap_or("").trim();
            if !media_type.is_empty()
                && !matches!(
                    media_type.to_ascii_lowercase().as_str(),
                    "image/jp2" | "image/jpx" | "application/octet-stream"
                )
            {
                return Err(format!(
                    "unsupported Sentinel-2 JP2 media type: {media_type}"
                ));
            }
        }

        let image = Image::new(
            &asset.bytes,
            &DecodeSettings {
                resolve_palette_indices: false,
                strict: true,
                target_resolution: None,
            },
        )
        .map_err(|error| format!("cannot parse {} JPEG 2000 asset: {error}", asset.key))?;
        let width = usize::try_from(image.width())
            .map_err(|_| "JPEG 2000 width is not representable".to_owned())?;
        let height = usize::try_from(image.height())
            .map_err(|_| "JPEG 2000 height is not representable".to_owned())?;
        let pixel_count = width
            .checked_mul(height)
            .ok_or_else(|| "JPEG 2000 pixel count overflow".to_owned())?;
        if width == 0 || height == 0 || pixel_count > limits.max_pixels() {
            return Err(format!(
                "{} JPEG 2000 image has {pixel_count} pixels; limit is {}",
                asset.key,
                limits.max_pixels()
            ));
        }

        let metadata = metadata.ok_or_else(|| {
            "Sentinel-2 JP2 decoding requires STAC projection metadata".to_owned()
        })?;
        if metadata.key != asset.key {
            return Err("STAC metadata asset identity does not match downloaded JP2".into());
        }
        let projection = metadata
            .projection
            .as_ref()
            .ok_or_else(|| "STAC projection metadata is missing".to_owned())?;
        if projection
            .shape
            .is_some_and(|shape| shape != [image.height(), image.width()])
        {
            return Err("JPEG 2000 dimensions disagree with STAC projection shape".into());
        }
        let grid = projection.to_sentinel2_raster_grid().ok_or_else(|| {
            "STAC projection must contain CRS and six-term affine transform".to_owned()
        })?;
        validate_grid(&grid)?;

        let calibration = match metadata.raster_bands.as_deref() {
            Some([band]) => {
                if band.data_type.as_deref().is_some_and(|kind| {
                    !matches!(kind.to_ascii_lowercase().as_str(), "uint16" | "uint16_t")
                }) {
                    return Err("STAC raster band is not declared as uint16".into());
                }
                band
            }
            Some(_) => return Err("STAC raster metadata must describe exactly one band".into()),
            None => {
                return Err("STAC raster band calibration metadata is missing".into());
            }
        };

        let decoded = image
            .decode_native()
            .map_err(|error| format!("{} JPEG 2000 decode failed: {error}", asset.key))?;
        if decoded.width != image.width()
            || decoded.height != image.height()
            || decoded.num_components != 1
            || decoded.bit_depth != 16
            || decoded.bytes_per_sample != 2
        {
            return Err(format!(
                "{} must decode as a single-component unsigned 16-bit image",
                asset.key
            ));
        }
        let expected_bytes = pixel_count
            .checked_mul(2)
            .ok_or_else(|| "JPEG 2000 sample byte count overflow".to_owned())?;
        if decoded.data.len() != expected_bytes {
            return Err("JPEG 2000 decoder returned an inconsistent sample buffer".into());
        }

        let samples = decoded
            .data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|bytes| {
                let raw = f64::from(u16::from_le_bytes([bytes[0], bytes[1]]));
                calibration.calibrate_sample(raw)
            })
            .collect();

        Ok(Sentinel2RasterBand::new_georeferenced(
            asset.key.clone(),
            width,
            height,
            samples,
            grid,
        ))
    }
}

fn validate_grid(grid: &Sentinel2RasterGrid) -> Result<(), String> {
    if grid.crs().trim().is_empty() || grid.transform().iter().any(|value| !value.is_finite()) {
        return Err("STAC raster grid contains invalid CRS or transform".into());
    }
    let transform = grid.transform();
    let determinant = transform[0] * transform[4] - transform[1] * transform[3];
    if !determinant.is_finite() || determinant.abs() <= f64::EPSILON {
        return Err("STAC raster grid transform is singular".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{StacAssetProjectionMetadata, StacRasterBandMetadata};
    use dicom_toolkit_jpeg2000::{encode, EncodeOptions};

    fn jp2_asset(key: &str, values: &[u16]) -> StacDownloadedAsset {
        let pixels: Vec<u8> = values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        let codestream = encode(
            &pixels,
            8,
            8,
            1,
            16,
            false,
            &EncodeOptions {
                num_decomposition_levels: 0,
                ..EncodeOptions::default()
            },
        )
        .unwrap();

        let mut bytes = Vec::new();
        bytes.extend_from_slice(&box_bytes(*b"jP  ", b"\r\n\x87\n"));
        let mut file_type = Vec::new();
        file_type.extend_from_slice(b"jp2 ");
        file_type.extend_from_slice(&0u32.to_be_bytes());
        file_type.extend_from_slice(b"jp2 ");
        bytes.extend_from_slice(&box_bytes(*b"ftyp", &file_type));

        let mut header = Vec::new();
        let mut image_header = Vec::new();
        image_header.extend_from_slice(&8u32.to_be_bytes());
        image_header.extend_from_slice(&8u32.to_be_bytes());
        image_header.extend_from_slice(&1u16.to_be_bytes());
        image_header.extend_from_slice(&[15, 7, 0, 0]);
        header.extend_from_slice(&box_bytes(*b"ihdr", &image_header));
        header.extend_from_slice(&box_bytes(*b"colr", &[1, 0, 0, 0, 0, 0, 17]));
        bytes.extend_from_slice(&box_bytes(*b"jp2h", &header));
        bytes.extend_from_slice(&box_bytes(*b"jp2c", &codestream));

        StacDownloadedAsset {
            scene_id: "scene-1".into(),
            key: key.into(),
            media_type: Some("image/jp2".into()),
            content_type: Some("image/jp2".into()),
            bytes,
        }
    }

    fn box_bytes(kind: [u8; 4], payload: &[u8]) -> Vec<u8> {
        let length = u32::try_from(payload.len() + 8).unwrap();
        let mut bytes = Vec::with_capacity(length as usize);
        bytes.extend_from_slice(&length.to_be_bytes());
        bytes.extend_from_slice(&kind);
        bytes.extend_from_slice(payload);
        bytes
    }

    fn metadata(key: &str) -> StacAssetMetadata {
        StacAssetMetadata {
            key: key.into(),
            href: "https://example.invalid/band.jp2".into(),
            media_type: Some("image/jp2".into()),
            roles: vec!["data".into()],
            raster_bands: Some(vec![StacRasterBandMetadata {
                data_type: Some("uint16".into()),
                nodata: Some(0.0),
                scale: Some(0.0001),
                offset: Some(0.0),
                unit: Some("1".into()),
            }]),
            projection: Some(StacAssetProjectionMetadata {
                shape: Some([8, 8]),
                transform: Some(vec![10.0, 0.0, 500_000.0, 0.0, -10.0, 4_500_000.0]),
                epsg: Some(32631),
                code: None,
                wkt2: None,
            }),
        }
    }

    #[test]
    fn decodes_jp2_without_losing_unsigned_sixteen_bit_reflectance_or_stac_calibration() {
        let values: Vec<u16> = (0..64)
            .map(|index| if index == 0 { 0 } else { 1_000 + index })
            .collect();
        let asset = jp2_asset("B04", &values);
        let decoded = Sentinel2Jp2RasterDecoder
            .decode_reflectance_band_with_metadata(
                &asset,
                Some(&metadata("B04")),
                Sentinel2RasterDecodeLimits::new(64).unwrap(),
            )
            .unwrap();

        assert_eq!((decoded.width(), decoded.height()), (8, 8));
        assert_eq!(decoded.samples()[0], None);
        assert!((decoded.samples()[1].unwrap() - 0.1001).abs() < 1e-12);
        assert_eq!(decoded.grid().unwrap().crs(), "EPSG:32631");
        assert_eq!(decoded.grid().unwrap().transform()[2], 500_000.0);
    }

    #[test]
    fn rejects_jp2_over_pixel_budget_before_decoding() {
        let asset = jp2_asset("B08", &[1_000; 64]);
        let error = Sentinel2Jp2RasterDecoder
            .decode_reflectance_band_with_metadata(
                &asset,
                Some(&metadata("B08")),
                Sentinel2RasterDecodeLimits::new(32).unwrap(),
            )
            .unwrap_err();

        assert!(error.contains("pixel"));
        assert!(error.contains("limit"));
    }

    #[test]
    fn rejects_jp2_without_raster_band_calibration_metadata() {
        let asset = jp2_asset("B04", &[1_000; 64]);
        let mut stac = metadata("B04");
        stac.raster_bands = None;

        assert!(Sentinel2Jp2RasterDecoder
            .decode_reflectance_band_with_metadata(
                &asset,
                Some(&stac),
                Sentinel2RasterDecodeLimits::new(64).unwrap(),
            )
            .unwrap_err()
            .contains("calibration metadata"));
    }

    #[test]
    fn rejects_jp2_without_stac_georeferencing() {
        let asset = jp2_asset("B04", &[1_000; 64]);
        let mut stac = metadata("B04");
        stac.projection = None;

        assert!(Sentinel2Jp2RasterDecoder
            .decode_reflectance_band_with_metadata(
                &asset,
                Some(&stac),
                Sentinel2RasterDecodeLimits::new(64).unwrap(),
            )
            .unwrap_err()
            .contains("projection"));
    }
}
