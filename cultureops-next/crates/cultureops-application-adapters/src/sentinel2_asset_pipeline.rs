//! Orchestrates downloaded Sentinel-2 assets through an injected raster decoder.
//!
//! The decoder is platform-specific (GeoTIFF/JP2 implementation). This module
//! owns the cross-platform invariants: scene identity, B04/B08 identity,
//! decoded-grid validation, NDVI calculation and provenance binding.

use cultureops_green_tech::{SatelliteNdviProduct, SatelliteSceneEvidence};

use crate::{
    calculate_sentinel2_ndvi_from_bands, calculate_sentinel2_ndvi_product, Sentinel2NdviError,
    Sentinel2NdviProductError, Sentinel2RasterBand, Sentinel2RasterGrid, StacDownloadedAsset,
};

/// Platform raster decoders must apply scale/offset and nodata before returning
/// reflectance samples in row-major order, with CRS and affine grid metadata.
pub trait Sentinel2RasterDecoder {
    fn decode_reflectance_band(
        &self,
        asset: &StacDownloadedAsset,
    ) -> Result<Sentinel2RasterBand, String>;
}

/// Failures while turning two downloaded source assets into a durable NDVI product.
#[derive(Debug, Clone, PartialEq)]
pub enum Sentinel2AssetPipelineError {
    SceneMismatch,
    BandIdentityMismatch,
    MissingSpatialGrid { asset_key: &'static str },
    Decode { asset_key: &'static str, reason: String },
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
    let scene_id = evidence.scene().id().as_str();
    if red_asset.scene_id != scene_id || nir_asset.scene_id != scene_id {
        return Err(Sentinel2AssetPipelineError::SceneMismatch);
    }
    if red_asset.key != "B04" || nir_asset.key != "B08" {
        return Err(Sentinel2AssetPipelineError::BandIdentityMismatch);
    }

    let red = decoder
        .decode_reflectance_band(red_asset)
        .map_err(|reason| Sentinel2AssetPipelineError::Decode {
            asset_key: "B04",
            reason,
        })?;
    let nir = decoder
        .decode_reflectance_band(nir_asset)
        .map_err(|reason| Sentinel2AssetPipelineError::Decode {
            asset_key: "B08",
            reason,
        })?;

    if red.grid().is_none() {
        return Err(Sentinel2AssetPipelineError::MissingSpatialGrid { asset_key: "B04" });
    }
    if nir.grid().is_none() {
        return Err(Sentinel2AssetPipelineError::MissingSpatialGrid { asset_key: "B08" });
    }

    let statistics = calculate_sentinel2_ndvi_from_bands(&red, &nir)
        .map_err(Sentinel2AssetPipelineError::Calculation)?;

    let samples = red
        .samples()
        .iter()
        .copied()
        .zip(nir.samples().iter().copied())
        .collect::<Vec<_>>();
    // Reuse the domain product constructor to ensure scene/asset provenance
    // is validated in one place. The already-validated samples are cheap to
    // calculate again and keep the public constructor boundary unchanged.
    let product = calculate_sentinel2_ndvi_product(evidence, "B04", "B08", &samples)
        .map_err(Sentinel2AssetPipelineError::Product)?;

    debug_assert_eq!(product.valid_pixels(), statistics.valid_pixels());
    Ok(product)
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
        ) -> Result<Sentinel2RasterBand, String> {
            let (key, values) = match asset.key.as_str() {
                "B04" => ("B04", vec![Some(0.2), Some(0.1)]),
                "B08" => ("B08", vec![Some(0.6), Some(0.3)]),
                _ => return Err("unsupported fixture band".to_owned()),
            };
            Ok(Sentinel2RasterBand::new_georeferenced(
                key, 2, 1, values,
                Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]),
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
