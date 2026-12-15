//! Tests for durable Sentinel-2 vegetation-index products.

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
                SatelliteAssetDescriptor::new("B04", Some("image/tiff".to_owned()), vec!["data".to_owned()]).unwrap(),
                SatelliteAssetDescriptor::new("B08", Some("image/tiff".to_owned()), vec!["data".to_owned()]).unwrap(),
            ],
        )
        .unwrap()
    }

    #[test]
    fn product_keeps_scene_and_red_nir_asset_provenance_with_valid_statistics() {
        let product = SatelliteNdviProduct::new(
            &evidence(), "B04", "B08", 80, 10, 2, -0.2, 0.8, 0.35,
        ).unwrap();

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
