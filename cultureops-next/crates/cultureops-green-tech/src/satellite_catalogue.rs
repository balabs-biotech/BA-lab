//! Tests specifying validated satellite catalogue metadata.

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(id: &str, cloud_cover_pct: Option<f64>) -> SatelliteScene {
        SatelliteScene::new(
            id,
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_000_000,
            cloud_cover_pct,
            [-1.0, 35.0, 2.0, 37.0],
            "https://stac.dataspace.copernicus.eu/v1/collections/sentinel-2-l2a/items/scene-1",
        )
        .unwrap()
    }

    #[test]
    fn scene_metadata_preserves_catalogue_provenance_and_spatial_extent() {
        let scene = scene("scene-1", Some(12.5));

        assert_eq!(scene.id().as_str(), "scene-1");
        assert_eq!(scene.provider(), EnvironmentalProvider::CopernicusSentinel2);
        assert_eq!(scene.collection(), "sentinel-2-l2a");
        assert_eq!(scene.acquired_at(), 1_800_000_000);
        assert_eq!(scene.cloud_cover_pct(), Some(12.5));
        assert_eq!(scene.bbox_wgs84(), [-1.0, 35.0, 2.0, 37.0]);
        assert!(scene.source_url().starts_with("https://"));
    }

    #[test]
    fn scene_catalogue_rejects_duplicate_ids_without_replacing_existing_metadata() {
        let original = scene("scene-1", Some(12.5));
        let catalogue = SatelliteSceneCatalogue::new(vec![original.clone()]).unwrap();

        let result = catalogue.append_batch(vec![scene("scene-1", Some(40.0))]);

        assert_eq!(result, Err(SatelliteCatalogueError::DuplicateScene));
        assert_eq!(catalogue.scenes().len(), 1);
        assert_eq!(catalogue.scenes()[0].cloud_cover_pct(), Some(12.5));
    }

    #[test]
    fn scene_validation_rejects_invalid_cloud_cover_and_bbox() {
        assert_eq!(
            SatelliteScene::new(
                "scene-cloud",
                EnvironmentalProvider::CopernicusSentinel2,
                "sentinel-2-l2a",
                1_800_000_000,
                Some(100.1),
                [-1.0, 35.0, 2.0, 37.0],
                "https://example.org/scene",
            )
            .unwrap_err(),
            SatelliteCatalogueError::InvalidCloudCover
        );

        assert_eq!(
            SatelliteScene::new(
                "scene-bbox",
                EnvironmentalProvider::CopernicusSentinel2,
                "sentinel-2-l2a",
                1_800_000_000,
                None,
                [2.0, 35.0, -1.0, 37.0],
                "https://example.org/scene",
            )
            .unwrap_err(),
            SatelliteCatalogueError::InvalidBoundingBox
        );
    }

    #[test]
    fn scene_catalogue_keeps_missing_cloud_cover_explicit() {
        let scene = scene("scene-no-cloud-metadata", None);
        assert_eq!(scene.cloud_cover_pct(), None);
    }
}
