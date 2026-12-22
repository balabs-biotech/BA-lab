//! NASA AppEEARS request construction for bounded MODIS area extraction.

#[cfg(test)]
mod tests {
    use super::{build_mcd43a4_area_task, AppeearsTaskRequestError};
    use serde_json::Value;

    #[test]
    fn mcd43a4_area_task_requests_red_nir_and_matching_band_quality_as_geotiff() {
        let request = build_mcd43a4_area_task(
            "cultureops-setif-plot-1",
            "2024-01-01",
            "2024-12-31",
            [-1.9, 35.0, -1.7, 35.2],
        )
        .unwrap();
        let json: Value = serde_json::from_str(&request).unwrap();

        assert_eq!(json["task_type"], "area");
        assert_eq!(json["task_name"], "cultureops-setif-plot-1");
        assert_eq!(json["params"]["dates"][0]["startDate"], "01-01-2024");
        assert_eq!(json["params"]["dates"][0]["endDate"], "12-31-2024");
        assert_eq!(json["params"]["output"]["format"]["type"], "geotiff");
        assert_eq!(json["params"]["output"]["projection"], "native");
        let layers = json["params"]["layers"].as_array().unwrap();
        assert_eq!(layers.len(), 4);
        assert!(layers.iter().any(|layer| {
            layer["product"] == "MCD43A4.061"
                && layer["layer"] == "Nadir_Reflectance_Band1"
        }));
        assert!(layers.iter().any(|layer| {
            layer["product"] == "MCD43A4.061"
                && layer["layer"] == "Nadir_Reflectance_Band2"
        }));
        assert!(layers.iter().any(|layer| {
            layer["product"] == "MCD43A2.061"
                && layer["layer"] == "BRDF_Albedo_Band_Quality_Band1"
        }));
        assert!(layers.iter().any(|layer| {
            layer["product"] == "MCD43A2.061"
                && layer["layer"] == "BRDF_Albedo_Band_Quality_Band2"
        }));
        let ring = json["params"]["geo"]["features"][0]["geometry"]["coordinates"][0]
            .as_array()
            .unwrap();
        assert_eq!(ring.len(), 5);
        assert_eq!(ring[0], ring[4]);
    }

    #[test]
    fn mcd43a4_area_task_rejects_invalid_dates_and_reversed_ranges() {
        assert_eq!(
            build_mcd43a4_area_task(
                "plot-1",
                "2023-02-29",
                "2023-03-01",
                [-1.9, 35.0, -1.7, 35.2]
            ),
            Err(AppeearsTaskRequestError::InvalidDate)
        );
        assert_eq!(
            build_mcd43a4_area_task(
                "plot-1",
                "2024-12-31",
                "2024-01-01",
                [-1.9, 35.0, -1.7, 35.2]
            ),
            Err(AppeearsTaskRequestError::ReversedDateRange)
        );
    }

    #[test]
    fn mcd43a4_area_task_rejects_invalid_bounds_and_task_names() {
        assert_eq!(
            build_mcd43a4_area_task(
                "plot-1",
                "2024-01-01",
                "2024-01-02",
                [-1.9, 35.2, -1.7, 35.0]
            ),
            Err(AppeearsTaskRequestError::InvalidBoundingBox)
        );
        assert_eq!(
            build_mcd43a4_area_task(
                "bad task name",
                "2024-01-01",
                "2024-01-02",
                [-1.9, 35.0, -1.7, 35.2]
            ),
            Err(AppeearsTaskRequestError::InvalidTaskName)
        );
    }
}
