//! Stable, schema-specific encoding for synchronized measurement records.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CultureId, MeasurementId, MeasurementRecord, ObservationTarget};

    fn measurement(
        id: &str,
        target: ObservationTarget,
        value: f64,
        method: Option<&str>,
        instrument: Option<&str>,
    ) -> MeasurementRecord {
        MeasurementRecord::new(
            MeasurementId::parse(id).unwrap(),
            target,
            "temp",
            value,
            "Cel",
            42,
            method.map(str::to_owned),
            instrument.map(str::to_owned),
        )
        .unwrap()
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn canonical_measurement_v1_has_a_stable_field_order_and_binary_representation() {
        let record = measurement(
            "m1",
            ObservationTarget::Culture(CultureId::parse("c1").unwrap()),
            24.5,
            Some("probe"),
            None,
        );

        let bytes = canonical_measurement_v1(&record).unwrap();

        assert_eq!(
            hex(&bytes),
            concat!(
                "42414c4d0001",
                "000000026d31",
                "00",
                "000000026331",
                "0000000474656d70",
                "4038800000000000",
                "0000000343656c",
                "000000000000002a",
                "01",
                "0000000570726f6265",
                "00"
            )
        );
    }

    #[test]
    fn canonical_measurement_v1_distinguishes_culture_and_sample_targets() {
        let culture = measurement(
            "m1",
            ObservationTarget::Culture(CultureId::parse("same-id").unwrap()),
            1.0,
            None,
            None,
        );
        let sample = measurement(
            "m1",
            ObservationTarget::Sample(crate::SampleId::parse("same-id").unwrap()),
            1.0,
            None,
            None,
        );

        assert_ne!(
            canonical_measurement_v1(&culture).unwrap(),
            canonical_measurement_v1(&sample).unwrap()
        );
    }

    #[test]
    fn canonical_measurement_v1_preserves_optional_field_presence() {
        let absent = measurement(
            "m1",
            ObservationTarget::Culture(CultureId::parse("c1").unwrap()),
            1.0,
            None,
            None,
        );
        let present = measurement(
            "m1",
            ObservationTarget::Culture(CultureId::parse("c1").unwrap()),
            1.0,
            Some("method"),
            None,
        );

        assert_ne!(
            canonical_measurement_v1(&absent).unwrap(),
            canonical_measurement_v1(&present).unwrap()
        );
    }

    #[test]
    fn canonical_measurement_v1_preserves_negative_zero_bits() {
        let positive_zero = measurement(
            "m1",
            ObservationTarget::Culture(CultureId::parse("c1").unwrap()),
            0.0,
            None,
            None,
        );
        let negative_zero = measurement(
            "m1",
            ObservationTarget::Culture(CultureId::parse("c1").unwrap()),
            -0.0,
            None,
            None,
        );

        assert_ne!(
            canonical_measurement_v1(&positive_zero).unwrap(),
            canonical_measurement_v1(&negative_zero).unwrap()
        );
    }

    #[test]
    fn canonical_measurement_v1_is_deterministic_for_unicode_values() {
        let record = MeasurementRecord::new(
            MeasurementId::parse("mesure-échantillon").unwrap(),
            ObservationTarget::Sample(crate::SampleId::parse("échantillon-1").unwrap()),
            "humidité",
            67.25,
            "%",
            1_735_689_600,
            Some("méthode-éprouvée".to_owned()),
            Some("capteur-温度".to_owned()),
        )
        .unwrap();

        assert_eq!(
            canonical_measurement_v1(&record).unwrap(),
            canonical_measurement_v1(&record).unwrap()
        );
    }
}
