//! Read-only STAC ItemSearch adapter for satellite scene metadata.

#[cfg(test)]
mod tests {
    use super::{decode_stac_item_collection, StacDecodeError};
    use cultureops_green_tech::EnvironmentalProvider;

    const FEATURE_COLLECTION: &str = r#"{
        "type": "FeatureCollection",
        "features": [
            {
                "type": "Feature",
                "id": "S2A_20260101T103421",
                "collection": "sentinel-2-l2a",
                "bbox": [1.0, 35.0, 2.0, 36.0],
                "properties": {
                    "datetime": "2026-01-01T10:34:21Z",
                    "eo:cloud_cover": 12.5
                },
                "links": [
                    {"rel": "self", "href": "https://catalogue.example/items/S2A_20260101T103421"}
                ]
            }
        ]
    }"#;

    #[test]
    fn decodes_stac_item_metadata_without_interpreting_raster_assets() {
        let scenes = decode_stac_item_collection(
            EnvironmentalProvider::CopernicusSentinel2,
            FEATURE_COLLECTION,
        )
        .unwrap();

        assert_eq!(scenes.len(), 1);
        assert_eq!(scenes[0].id().as_str(), "S2A_20260101T103421");
        assert_eq!(scenes[0].collection(), "sentinel-2-l2a");
        assert_eq!(scenes[0].acquired_at(), 1_767_276_861);
        assert_eq!(scenes[0].cloud_cover_pct(), Some(12.5));
        assert_eq!(scenes[0].bbox_wgs84(), [1.0, 35.0, 2.0, 36.0]);
        assert_eq!(
            scenes[0].source_url(),
            "https://catalogue.example/items/S2A_20260101T103421"
        );
    }

    #[test]
    fn keeps_missing_cloud_cover_as_unknown() {
        let response = FEATURE_COLLECTION.replace(
            ", \"eo:cloud_cover\": 12.5",
            "",
        );
        let scenes = decode_stac_item_collection(
            EnvironmentalProvider::EarthSearchAws,
            &response,
        )
        .unwrap();

        assert_eq!(scenes[0].cloud_cover_pct(), None);
        assert_eq!(scenes[0].provider(), EnvironmentalProvider::EarthSearchAws);
    }

    #[test]
    fn rejects_malformed_collection_and_invalid_item_metadata() {
        assert_eq!(
            decode_stac_item_collection(
                EnvironmentalProvider::CopernicusSentinel2,
                r#"{\"type\":\"FeatureCollection\",\"features\":[{\"type\":\"Feature\"}]}"#,
            )
            .unwrap_err(),
            StacDecodeError::InvalidItem
        );
        assert_eq!(
            decode_stac_item_collection(
                EnvironmentalProvider::CopernicusSentinel2,
                "{",
            )
            .unwrap_err(),
            StacDecodeError::InvalidJson
        );
    }

    #[test]
    fn rejects_duplicate_scene_ids_in_one_response() {
        let response = FEATURE_COLLECTION.replace(
            r#"\"features\": ["#,
            r#"\"features\": ["#,
        );
        let duplicate = response.replace(
            "        ]\n    }",
            "            ,\n            {\n                \"type\": \"Feature\",\n                \"id\": \"S2A_20260101T103421\",\n                \"collection\": \"sentinel-2-l2a\",\n                \"bbox\": [1.0, 35.0, 2.0, 36.0],\n                \"properties\": {\"datetime\": \"2026-01-01T10:34:21Z\"},\n                \"links\": [{\"rel\": \"self\", \"href\": \"https://catalogue.example/items/duplicate\"}]\n            }\n        ]\n    }",
        );
        assert_eq!(
            decode_stac_item_collection(
                EnvironmentalProvider::CopernicusSentinel2,
                &duplicate,
            )
            .unwrap_err(),
            StacDecodeError::InvalidCatalogue
        );
    }
}
