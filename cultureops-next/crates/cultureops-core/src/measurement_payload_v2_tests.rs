#[cfg(test)]
mod tests {
    use crate::laboratory::{MeasurementRecord, MeasurementSubject, MeasurementSubjectKind};

    fn record(contract_version: u16) -> MeasurementRecord {
        let subject = MeasurementSubject::from_versioned(
            MeasurementSubjectKind::Culture,
            "culture-α",
            contract_version,
        )
        .unwrap();
        MeasurementRecord::new(
            "measure-1",
            subject,
            "temperature",
            24.5,
            "Cel",
            42,
            Some("probe".to_owned()),
            None,
        )
        .unwrap()
    }

    fn hex(bytes: &[u8]) -> String {
        use std::fmt::Write as _;
        let mut output = String::with_capacity(bytes.len() * 2);
        for byte in bytes {
            write!(&mut output, "{byte:02x}").unwrap();
        }
        output
    }

    #[test]
    fn canonical_measurement_v2_pins_versioned_subject_bytes() {
        let bytes = crate::canonical_measurement_v2(&record(2)).unwrap();

        assert_eq!(
            hex(&bytes),
            concat!(
                "42414c4d0002",
                "000000096d6561737572652d31",
                "00",
                "0000000a63756c747572652dceb1",
                "0002",
                "0000000b74656d7065726174757265",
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
    fn canonical_measurement_v2_distinguishes_subject_contract_versions() {
        let version_one = crate::canonical_measurement_v2(&record(1)).unwrap();
        let version_two = crate::canonical_measurement_v2(&record(2)).unwrap();

        assert_ne!(version_one, version_two);
        assert_eq!(
            &version_one[6 + 4 + "measure-1".len() + 1 + 4 + "culture-α".len()..][..2],
            &[0, 1]
        );
        assert_eq!(
            &version_two[6 + 4 + "measure-1".len() + 1 + 4 + "culture-α".len()..][..2],
            &[0, 2]
        );
    }
}
