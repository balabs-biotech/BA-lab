//! Immutable catalogue metadata for Earth-observation scenes.
//!
//! This domain type stores catalogue evidence only. It does not download
//! imagery, interpret raster bands, calculate indices, or infer field health.

use crate::EnvironmentalProvider;
use std::fmt;

/// Stable provider-side identifier for one catalogue scene.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct SatelliteSceneId(String);

impl SatelliteSceneId {
    pub fn parse(value: impl Into<String>) -> Result<Self, SatelliteCatalogueError> {
        let value = value.into();
        if value.trim().is_empty() || value.chars().any(char::is_control) {
            return Err(SatelliteCatalogueError::InvalidSceneId);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SatelliteSceneId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Validation failures for external satellite catalogue metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SatelliteCatalogueError {
    InvalidSceneId,
    UnsupportedProvider,
    InvalidCollection,
    InvalidAcquisitionTime,
    InvalidCloudCover,
    InvalidBoundingBox,
    InvalidSourceUrl,
    DuplicateScene,
    InvalidQueryBoundingBox,
    InvalidQueryTimeRange,
    InvalidQueryCloudCover,
}

/// Validated scene metadata in WGS84 longitude/latitude order.
///
/// The bounding box is [west, south, east, north]. Cloud cover is optional
/// because providers do not all publish a comparable percentage.
#[derive(Clone, Debug, PartialEq)]
pub struct SatelliteScene {
    id: SatelliteSceneId,
    provider: EnvironmentalProvider,
    collection: String,
    acquired_at: i64,
    cloud_cover_pct: Option<f64>,
    bbox_wgs84: [f64; 4],
    source_url: String,
}

impl SatelliteScene {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        provider: EnvironmentalProvider,
        collection: impl Into<String>,
        acquired_at: i64,
        cloud_cover_pct: Option<f64>,
        bbox_wgs84: [f64; 4],
        source_url: impl Into<String>,
    ) -> Result<Self, SatelliteCatalogueError> {
        let id = SatelliteSceneId::parse(id)?;
        let collection = collection.into();
        let source_url = source_url.into();

        if !matches!(
            provider,
            EnvironmentalProvider::CopernicusSentinel2 | EnvironmentalProvider::EarthSearchAws
        ) {
            return Err(SatelliteCatalogueError::UnsupportedProvider);
        }
        if collection.trim().is_empty() || collection.chars().any(char::is_control) {
            return Err(SatelliteCatalogueError::InvalidCollection);
        }
        if acquired_at < 0 {
            return Err(SatelliteCatalogueError::InvalidAcquisitionTime);
        }
        if cloud_cover_pct
            .is_some_and(|value| !value.is_finite() || !(0.0..=100.0).contains(&value))
        {
            return Err(SatelliteCatalogueError::InvalidCloudCover);
        }

        let [west, south, east, north] = bbox_wgs84;
        if !bbox_wgs84.iter().all(|value| value.is_finite())
            || !(-180.0..=180.0).contains(&west)
            || !(-180.0..=180.0).contains(&east)
            || !(-90.0..=90.0).contains(&south)
            || !(-90.0..=90.0).contains(&north)
            || west >= east
            || south >= north
        {
            return Err(SatelliteCatalogueError::InvalidBoundingBox);
        }
        if !source_url.starts_with("https://") || source_url.chars().any(char::is_control) {
            return Err(SatelliteCatalogueError::InvalidSourceUrl);
        }

        Ok(Self {
            id,
            provider,
            collection,
            acquired_at,
            cloud_cover_pct,
            bbox_wgs84,
            source_url,
        })
    }

    pub fn id(&self) -> &SatelliteSceneId {
        &self.id
    }
    pub fn provider(&self) -> EnvironmentalProvider {
        self.provider
    }
    pub fn collection(&self) -> &str {
        &self.collection
    }
    pub fn acquired_at(&self) -> i64 {
        self.acquired_at
    }
    pub fn cloud_cover_pct(&self) -> Option<f64> {
        self.cloud_cover_pct
    }
    pub fn bbox_wgs84(&self) -> [f64; 4] {
        self.bbox_wgs84
    }
    pub fn source_url(&self) -> &str {
        &self.source_url
    }
}

/// Optional, validated filters for querying satellite scene metadata.
#[derive(Clone, Debug, PartialEq)]
pub struct SatelliteSceneQuery {
    bbox_wgs84: Option<[f64; 4]>,
    acquired_from: Option<i64>,
    acquired_until: Option<i64>,
    max_cloud_cover_pct: Option<f64>,
}

impl SatelliteSceneQuery {
    pub fn new(
        bbox_wgs84: Option<[f64; 4]>,
        acquired_from: Option<i64>,
        acquired_until: Option<i64>,
        max_cloud_cover_pct: Option<f64>,
    ) -> Result<Self, SatelliteCatalogueError> {
        if bbox_wgs84.is_some_and(|bbox| !valid_bbox(bbox)) {
            return Err(SatelliteCatalogueError::InvalidQueryBoundingBox);
        }
        if acquired_from.is_some_and(|value| value < 0)
            || acquired_until.is_some_and(|value| value < 0)
            || matches!((acquired_from, acquired_until), (Some(from), Some(until)) if from > until)
        {
            return Err(SatelliteCatalogueError::InvalidQueryTimeRange);
        }
        if max_cloud_cover_pct
            .is_some_and(|value| !value.is_finite() || !(0.0..=100.0).contains(&value))
        {
            return Err(SatelliteCatalogueError::InvalidQueryCloudCover);
        }

        Ok(Self {
            bbox_wgs84,
            acquired_from,
            acquired_until,
            max_cloud_cover_pct,
        })
    }

    pub fn bbox_wgs84(&self) -> Option<[f64; 4]> {
        self.bbox_wgs84
    }

    pub fn acquired_from(&self) -> Option<i64> {
        self.acquired_from
    }

    pub fn acquired_until(&self) -> Option<i64> {
        self.acquired_until
    }

    pub fn max_cloud_cover_pct(&self) -> Option<f64> {
        self.max_cloud_cover_pct
    }
}

fn valid_bbox([west, south, east, north]: [f64; 4]) -> bool {
    [west, south, east, north]
        .iter()
        .all(|value| value.is_finite())
        && (-180.0..=180.0).contains(&west)
        && (-180.0..=180.0).contains(&east)
        && (-90.0..=90.0).contains(&south)
        && (-90.0..=90.0).contains(&north)
        && west < east
        && south < north
}

/// Validated scene catalogue with immutable, append-only batch semantics.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SatelliteSceneCatalogue {
    scenes: Vec<SatelliteScene>,
}

impl SatelliteSceneCatalogue {
    pub fn new(scenes: Vec<SatelliteScene>) -> Result<Self, SatelliteCatalogueError> {
        for (index, scene) in scenes.iter().enumerate() {
            if scenes[..index]
                .iter()
                .any(|existing| existing.id() == scene.id())
            {
                return Err(SatelliteCatalogueError::DuplicateScene);
            }
        }
        Ok(Self { scenes })
    }

    pub fn scenes(&self) -> &[SatelliteScene] {
        &self.scenes
    }

    /// Appends a complete batch; duplicate provider IDs reject the whole batch.
    pub fn append_batch(
        &self,
        incoming: Vec<SatelliteScene>,
    ) -> Result<Self, SatelliteCatalogueError> {
        let mut combined = self.scenes.clone();
        combined.extend(incoming);
        Self::new(combined)
    }

    pub fn scene(&self, id: &SatelliteSceneId) -> Option<&SatelliteScene> {
        self.scenes.iter().find(|scene| scene.id() == id)
    }

    pub fn query(&self, query: &SatelliteSceneQuery) -> Vec<&SatelliteScene> {
        self.scenes
            .iter()
            .filter(|scene| {
                if let Some([west, south, east, north]) = query.bbox_wgs84 {
                    let [scene_west, scene_south, scene_east, scene_north] = scene.bbox_wgs84();
                    if scene_east < west
                        || scene_west > east
                        || scene_north < south
                        || scene_south > north
                    {
                        return false;
                    }
                }
                if query
                    .acquired_from
                    .is_some_and(|from| scene.acquired_at() < from)
                    || query
                        .acquired_until
                        .is_some_and(|until| scene.acquired_at() > until)
                {
                    return false;
                }
                if query.max_cloud_cover_pct.is_some_and(|maximum| {
                    scene
                        .cloud_cover_pct()
                        .map_or(true, |cloud_cover| cloud_cover > maximum)
                }) {
                    return false;
                }
                true
            })
            .collect()
    }
}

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

    #[test]
    fn scene_catalogue_rejects_weather_provider_and_non_https_source() {
        let unsupported = SatelliteScene::new(
            "weather-as-scene",
            EnvironmentalProvider::NasaPower,
            "POWER",
            1_800_000_000,
            None,
            [-1.0, 35.0, 2.0, 37.0],
            "https://example.org/scene",
        );
        assert_eq!(
            unsupported.unwrap_err(),
            SatelliteCatalogueError::UnsupportedProvider
        );

        let insecure = SatelliteScene::new(
            "insecure-scene",
            EnvironmentalProvider::EarthSearchAws,
            "sentinel-2-l2a",
            1_800_000_000,
            None,
            [-1.0, 35.0, 2.0, 37.0],
            "http://example.org/scene",
        );
        assert_eq!(
            insecure.unwrap_err(),
            SatelliteCatalogueError::InvalidSourceUrl
        );
    }
}

#[cfg(test)]
mod satellite_scene_query_tests {
    use super::*;

    fn scene(
        id: &str,
        acquired_at: i64,
        cloud_cover_pct: Option<f64>,
        bbox: [f64; 4],
    ) -> SatelliteScene {
        SatelliteScene::new(
            id,
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            acquired_at,
            cloud_cover_pct,
            bbox,
            format!("https://example.org/scenes/{id}"),
        )
        .unwrap()
    }

    #[test]
    fn query_filters_by_intersecting_wgs84_bounds_and_includes_touching_edges() {
        let catalogue = SatelliteSceneCatalogue::new(vec![
            scene("inside", 100, Some(10.0), [1.0, 1.0, 3.0, 3.0]),
            scene("touching", 100, Some(10.0), [3.0, 1.0, 4.0, 2.0]),
            scene("outside", 100, Some(10.0), [4.1, 1.0, 5.0, 2.0]),
        ])
        .unwrap();
        let query = SatelliteSceneQuery::new(Some([2.0, 1.5, 3.0, 2.5]), None, None, None).unwrap();

        let matches = catalogue.query(&query);

        assert_eq!(
            matches
                .iter()
                .map(|scene| scene.id().as_str())
                .collect::<Vec<_>>(),
            vec!["inside", "touching"]
        );
    }

    #[test]
    fn query_filters_acquisition_window_inclusively() {
        let catalogue = SatelliteSceneCatalogue::new(vec![
            scene("before", 99, Some(10.0), [0.0, 0.0, 1.0, 1.0]),
            scene("from", 100, Some(10.0), [0.0, 0.0, 1.0, 1.0]),
            scene("until", 200, Some(10.0), [0.0, 0.0, 1.0, 1.0]),
            scene("after", 201, Some(10.0), [0.0, 0.0, 1.0, 1.0]),
        ])
        .unwrap();
        let query = SatelliteSceneQuery::new(None, Some(100), Some(200), None).unwrap();

        let matches = catalogue.query(&query);

        assert_eq!(
            matches
                .iter()
                .map(|scene| scene.id().as_str())
                .collect::<Vec<_>>(),
            vec!["from", "until"]
        );
    }

    #[test]
    fn cloud_threshold_excludes_unknown_cloud_cover_instead_of_assuming_clear() {
        let catalogue = SatelliteSceneCatalogue::new(vec![
            scene("clear", 100, Some(5.0), [0.0, 0.0, 1.0, 1.0]),
            scene("cloudy", 100, Some(35.0), [0.0, 0.0, 1.0, 1.0]),
            scene("unknown", 100, None, [0.0, 0.0, 1.0, 1.0]),
        ])
        .unwrap();
        let query = SatelliteSceneQuery::new(None, None, None, Some(20.0)).unwrap();

        let matches = catalogue.query(&query);

        assert_eq!(
            matches
                .iter()
                .map(|scene| scene.id().as_str())
                .collect::<Vec<_>>(),
            vec!["clear"]
        );
    }

    #[test]
    fn query_rejects_reversed_time_window_and_invalid_cloud_threshold() {
        assert_eq!(
            SatelliteSceneQuery::new(None, Some(200), Some(100), None).unwrap_err(),
            SatelliteCatalogueError::InvalidQueryTimeRange
        );
        assert_eq!(
            SatelliteSceneQuery::new(None, None, None, Some(101.0)).unwrap_err(),
            SatelliteCatalogueError::InvalidQueryCloudCover
        );
    }
}
