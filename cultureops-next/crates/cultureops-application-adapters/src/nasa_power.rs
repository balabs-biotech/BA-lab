//! NASA POWER daily point-response decoding tests.
//!
//! These tests pin the provider's YYYYMMDD daily series and -999 fill-value semantics.

#[cfg(test)]
mod tests {
    use cultureops_green_tech::{
        EnvironmentalLocationId, EnvironmentalObservationKind, EnvironmentalProvider,
        EnvironmentalQuality,
    };

    use crate::decode_nasa_power_daily_response;

    const RESPONSE: &str = r#"{
        "properties": {
            "parameter": {
                "T2M": {
                    "20200101": 1.36,
                    "20200102": -999.0
                },
                "RH2M": {
                    "20200101": 65.0
                }
            }
        },
        "parameters": {
            "T2M": { "units": "C" },
            "RH2M": { "units": "%" }
        }
    }"#;

    #[test]
    fn decodes_each_daily_parameter_with_source_units_and_no_data_quality() {
        let location = EnvironmentalLocationId::parse("field-north").unwrap();
        let observations =
            decode_nasa_power_daily_response(&location, RESPONSE, 1_800_100_000).unwrap();

        assert_eq!(observations.len(), 3);
        assert_eq!(observations[0].provider(), EnvironmentalProvider::NasaPower);
        assert_eq!(observations[0].dataset(), "POWER");
        assert_eq!(observations[0].parameter_code(), "T2M");
        assert_eq!(observations[0].unit_code(), "C");
        assert_eq!(observations[0].value(), 1.36);
        assert_eq!(observations[0].observed_from(), 1_577_836_800);
        assert_eq!(observations[0].observed_until(), 1_577_923_200);
        assert_eq!(observations[0].kind(), EnvironmentalObservationKind::GriddedEstimate);
        assert_eq!(observations[0].quality(), EnvironmentalQuality::Accepted);

        assert_eq!(observations[1].parameter_code(), "T2M");
        assert_eq!(observations[1].value(), -999.0);
        assert_eq!(observations[1].quality(), EnvironmentalQuality::NoData);

        assert_eq!(observations[2].parameter_code(), "RH2M");
        assert_eq!(observations[2].unit_code(), "%");
        assert_eq!(observations[2].value(), 65.0);
    }

    #[test]
    fn rejects_a_daily_response_without_parameter_metadata() {
        let location = EnvironmentalLocationId::parse("field-north").unwrap();
        let result = decode_nasa_power_daily_response(
            &location,
            r#"{"properties":{"parameter":{"T2M":{"20200101":1.0}}}}"#,
            1_800_100_000,
        );

        assert!(result.is_err());
    }

    #[test]
    fn rejects_invalid_daily_values_instead_of_silently_coercing_them() {
        let location = EnvironmentalLocationId::parse("field-north").unwrap();
        let result = decode_nasa_power_daily_response(
            &location,
            r#"{
                "properties":{"parameter":{"T2M":{"20200101":"not-a-number"}}},
                "parameters":{"T2M":{"units":"C"}}
            }"#,
            1_800_100_000,
        );

        assert!(result.is_err());
    }
}
