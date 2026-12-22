//! Deterministic request builder for Copernicus Data Space Sentinel Hub Process API.
//!
//! This path requests a site-sized, georeferenced FLOAT32 NDVI GeoTIFF from
//! Sentinel-2 L2A. Processing is performed by the provider; this builder does
//! not claim that the result is a raw B04/B08 scene download.

use serde_json::{json, Value};

/// Geographic bounds in CRS84 order: west, south, east, north.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SentinelHubBbox {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

/// Inputs for one bounded-area Sentinel-2 L2A NDVI request.
#[derive(Clone, Debug, PartialEq)]
pub struct SentinelHubNdviRequest {
    pub bbox: SentinelHubBbox,
    /// Inclusive ISO-8601 UTC timestamp, e.g. 2026-06-01T00:00:00Z.
    pub from: String,
    /// Inclusive ISO-8601 UTC timestamp, e.g. 2026-06-30T23:59:59Z.
    pub to: String,
    pub width: u16,
    pub height: u16,
    /// Scene-level cloud coverage filter, in percent.
    pub max_cloud_coverage: u8,
}

/// Invalid input for a Sentinel Hub Process API request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SentinelHubRequestError {
    InvalidBoundingBox,
    InvalidTimeRange,
    InvalidDimensions,
    InvalidCloudCoverage,
}

const NDVI_EVALSCRIPT: &str = r#"//VERSION=3
function setup() {
  return {
    input: [{
      bands: ["B04", "B08", "dataMask"],
      units: ["REFLECTANCE", "REFLECTANCE", "DN"]
    }],
    output: {
      id: "default",
      bands: 1,
      sampleType: SampleType.FLOAT32
    }
  };
}
function evaluatePixel(sample) {
  const denominator = sample.B08 + sample.B04;
  if (sample.dataMask === 0 || denominator <= 0) {
    return [NaN];
  }
  return [(sample.B08 - sample.B04) / denominator];
}"#;

/// Builds a Process API JSON body for an AOI/time-range NDVI preview.
///
/// The provider chooses the least-cloudy acquisition in the requested time
/// range. Callers must preserve that selection policy in product provenance.
pub fn build_sentinelhub_ndvi_process_body(
    request: &SentinelHubNdviRequest,
) -> Result<String, SentinelHubRequestError> {
    let bbox = request.bbox;
    if ![bbox.west, bbox.south, bbox.east, bbox.north]
        .iter()
        .all(|value| value.is_finite())
        || bbox.west < -180.0
        || bbox.east > 180.0
        || bbox.south < -90.0
        || bbox.north > 90.0
        || bbox.west >= bbox.east
        || bbox.south >= bbox.north
    {
        return Err(SentinelHubRequestError::InvalidBoundingBox);
    }
    if !is_utc_timestamp(&request.from)
        || !is_utc_timestamp(&request.to)
        || request.from > request.to
    {
        return Err(SentinelHubRequestError::InvalidTimeRange);
    }
    // Copernicus Data Space Process API documents a 2500 x 2500 output cap.
    if request.width == 0
        || request.height == 0
        || request.width > 2500
        || request.height > 2500
    {
        return Err(SentinelHubRequestError::InvalidDimensions);
    }
    if request.max_cloud_coverage > 100 {
        return Err(SentinelHubRequestError::InvalidCloudCoverage);
    }

    let body: Value = json!({
        "input": {
            "bounds": {
                "bbox": [bbox.west, bbox.south, bbox.east, bbox.north],
                "properties": {
                    "crs": "http://www.opengis.net/def/crs/OGC/1.3/CRS84"
                }
            },
            "data": [{
                "type": "sentinel-2-l2a",
                "dataFilter": {
                    "timeRange": {
                        "from": request.from,
                        "to": request.to
                    },
                    "maxCloudCoverage": request.max_cloud_coverage,
                    "mosaickingOrder": "leastCC"
                }
            }]
        },
        "output": {
            "width": request.width,
            "height": request.height,
            "responses": [{
                "identifier": "default",
                "format": { "type": "image/tiff" }
            }]
        },
        "evalscript": NDVI_EVALSCRIPT
    });
    serde_json::to_string(&body).map_err(|_| SentinelHubRequestError::InvalidDimensions)
}

fn is_utc_timestamp(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
        || bytes[19] != b'Z'
        || !bytes.iter().enumerate().all(|(index, byte)| {
            matches!(index, 4 | 7 | 10 | 13 | 16 | 19) || byte.is_ascii_digit()
        })
    {
        return false;
    }
    let number = |range: std::ops::Range<usize>| {
        value.get(range).and_then(|part| part.parse::<u32>().ok())
    };
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
        number(0..4),
        number(5..7),
        number(8..10),
        number(11..13),
        number(14..16),
        number(17..19),
    ) else {
        return false;
    };
    let leap_year = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap_year => 29,
        2 => 28,
        _ => return false,
    };
    day >= 1 && day <= days_in_month && hour <= 23 && minute <= 59 && second <= 59
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> SentinelHubNdviRequest {
        SentinelHubNdviRequest {
            bbox: SentinelHubBbox {
                west: 5.0,
                south: 36.0,
                east: 5.1,
                north: 36.1,
            },
            from: "2026-06-01T00:00:00Z".into(),
            to: "2026-06-30T23:59:59Z".into(),
            width: 512,
            height: 512,
            max_cloud_coverage: 30,
        }
    }

    #[test]
    fn builds_georeferenced_float32_ndvi_process_request() {
        let body: Value =
            serde_json::from_str(&build_sentinelhub_ndvi_process_body(&request()).unwrap())
                .unwrap();
        assert_eq!(
            body.pointer("/input/data/0/type").and_then(Value::as_str),
            Some("sentinel-2-l2a")
        );
        assert_eq!(
            body.pointer("/input/data/0/dataFilter/mosaickingOrder")
                .and_then(Value::as_str),
            Some("leastCC")
        );
        assert_eq!(
            body.pointer("/output/responses/0/format/type")
                .and_then(Value::as_str),
            Some("image/tiff")
        );
        assert_eq!(
            body.pointer("/output/width").and_then(Value::as_u64),
            Some(512)
        );
        assert!(body["evalscript"]
            .as_str()
            .unwrap()
            .contains("SampleType.FLOAT32"));
        assert!(body["evalscript"]
            .as_str()
            .unwrap()
            .contains("(sample.B08 - sample.B04) / denominator"));
    }

    #[test]
    fn rejects_invalid_or_antimeridian_crossing_bounds() {
        let mut input = request();
        input.bbox.west = 5.2;
        assert_eq!(
            build_sentinelhub_ndvi_process_body(&input),
            Err(SentinelHubRequestError::InvalidBoundingBox)
        );
    }

    #[test]
    fn rejects_invalid_time_ranges_and_non_utc_timestamps() {
        let mut input = request();
        input.from = "2026-06-31T00:00:00Z".into();
        assert_eq!(
            build_sentinelhub_ndvi_process_body(&input),
            Err(SentinelHubRequestError::InvalidTimeRange)
        );
        let mut input = request();
        input.from = "2026-07-01T00:00:00Z".into();
        assert_eq!(
            build_sentinelhub_ndvi_process_body(&input),
            Err(SentinelHubRequestError::InvalidTimeRange)
        );
    }


    #[test]
    fn rejects_invalid_calendar_dates_and_clock_values() {
        let mut input = request();
        input.from = "2026-06-31T00:00:00Z".into();
        assert_eq!(
            build_sentinelhub_ndvi_process_body(&input),
            Err(SentinelHubRequestError::InvalidTimeRange)
        );
        let mut input = request();
        input.to = "2026-06-30T25:00:00Z".into();
        assert_eq!(
            build_sentinelhub_ndvi_process_body(&input),
            Err(SentinelHubRequestError::InvalidTimeRange)
        );
    }

    #[test]
    fn accepts_leap_day_in_gregorian_leap_year() {
        let mut input = request();
        input.from = "2024-02-29T00:00:00Z".into();
        input.to = "2024-02-29T23:59:59Z".into();
        assert!(build_sentinelhub_ndvi_process_body(&input).is_ok());
    }

    #[test]
    fn rejects_output_dimensions_above_provider_limit() {
        let mut input = request();
        input.width = 2501;
        assert_eq!(
            build_sentinelhub_ndvi_process_body(&input),
            Err(SentinelHubRequestError::InvalidDimensions)
        );
    }

    #[test]
    fn rejects_cloud_coverage_above_one_hundred_percent() {
        let mut input = request();
        input.max_cloud_coverage = 101;
        assert_eq!(
            build_sentinelhub_ndvi_process_body(&input),
            Err(SentinelHubRequestError::InvalidCloudCoverage)
        );
    }
}
