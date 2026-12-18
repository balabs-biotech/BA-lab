#[cfg(test)]
mod tests {
    use crate::laboratory::{MeasurementRecord, MeasurementSubject, MeasurementSubjectKind};
    use crate::{
        ApplicationContext, LocalStorageScope, OrganizationId, RequestId, SyncOperationId,
        SyncPayloadDigest, UserId, MEASUREMENT_CANONICALIZATION_V2, MEASUREMENT_PAYLOAD_KIND_V1,
        MEASUREMENT_PAYLOAD_SCHEMA_VERSION_V2,
    };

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

    #[test]
    fn decode_measurement_v2_round_trips_the_versioned_subject() {
        let original = record(2);
        let bytes = crate::canonical_measurement_v2(&original).unwrap();
        let decoded = crate::decode_measurement_v2(&bytes).unwrap();
        assert_eq!(decoded, original);
        assert_eq!(crate::canonical_measurement_v2(&decoded).unwrap(), bytes);
        assert_eq!(decoded.subject().reference().contract_version(), 2);
    }

    #[test]
    fn decode_measurement_v2_rejects_truncated_payloads() {
        let mut bytes = crate::canonical_measurement_v2(&record(2)).unwrap();
        bytes.pop();
        assert_eq!(
            crate::decode_measurement_v2(&bytes),
            Err(crate::MeasurementPayloadDecodeError::InvalidEncoding)
        );
    }

    #[test]
    fn decode_measurement_v2_rejects_trailing_bytes() {
        let mut bytes = crate::canonical_measurement_v2(&record(2)).unwrap();
        bytes.push(0);
        assert_eq!(
            crate::decode_measurement_v2(&bytes),
            Err(crate::MeasurementPayloadDecodeError::InvalidEncoding)
        );
    }

    #[test]
    fn decode_measurement_v2_rejects_unknown_subject_tags() {
        let mut bytes = crate::canonical_measurement_v2(&record(2)).unwrap();
        let tag_offset = 6 + 4 + "measure-1".len();
        bytes[tag_offset] = 9;
        assert_eq!(
            crate::decode_measurement_v2(&bytes),
            Err(crate::MeasurementPayloadDecodeError::InvalidEncoding)
        );
    }

    #[test]
    fn decode_measurement_v2_rejects_zero_contract_versions() {
        let mut bytes = crate::canonical_measurement_v2(&record(2)).unwrap();
        let version_offset = 6 + 4 + "measure-1".len() + 1 + 4 + "culture-α".len();
        bytes[version_offset..version_offset + 2].copy_from_slice(&0_u16.to_be_bytes());
        assert_eq!(
            crate::decode_measurement_v2(&bytes),
            Err(crate::MeasurementPayloadDecodeError::InvalidEncoding)
        );
    }

    #[test]
    fn decode_measurement_v2_round_trips_sample_subject_and_optional_fields() {
        let subject =
            MeasurementSubject::from_versioned(MeasurementSubjectKind::Sample, "sample-β", 3)
                .unwrap();
        let original = MeasurementRecord::new(
            "measure-sample",
            subject,
            "humidity",
            67.25,
            "%",
            123,
            None,
            Some("sensor-7".to_owned()),
        )
        .unwrap();
        let bytes = crate::canonical_measurement_v2(&original).unwrap();
        let decoded = crate::decode_measurement_v2(&bytes).unwrap();

        assert_eq!(decoded, original);
        assert_eq!(decoded.subject().kind(), MeasurementSubjectKind::Sample);
        assert_eq!(decoded.subject().reference().contract_version(), 3);
        assert_eq!(crate::canonical_measurement_v2(&decoded).unwrap(), bytes);
    }

    #[test]
    fn decode_measurement_v2_preserves_negative_zero_bits() {
        let subject =
            MeasurementSubject::from_versioned(MeasurementSubjectKind::Culture, "culture-zero", 1)
                .unwrap();
        let original = MeasurementRecord::new(
            "measure-zero",
            subject,
            "temperature",
            -0.0,
            "Cel",
            124,
            None,
            None,
        )
        .unwrap();
        let bytes = crate::canonical_measurement_v2(&original).unwrap();
        let decoded = crate::decode_measurement_v2(&bytes).unwrap();

        assert_eq!(decoded.value().to_bits(), (-0.0_f64).to_bits());
        assert_eq!(crate::canonical_measurement_v2(&decoded).unwrap(), bytes);
    }

    #[test]
    fn decode_measurement_v2_rejects_v1_magic() {
        let mut bytes = crate::canonical_measurement_v2(&record(2)).unwrap();
        bytes[5] = 1;
        assert_eq!(
            crate::decode_measurement_v2(&bytes),
            Err(crate::MeasurementPayloadDecodeError::InvalidEncoding)
        );
    }

    #[test]
    fn measurement_sync_operation_v2_pins_versioned_payload_metadata_and_scope() {
        let measurement = record(2);
        let canonical_bytes = crate::canonical_measurement_v2(&measurement).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("user-v2").unwrap(),
            OrganizationId::parse("org-v2").unwrap(),
            RequestId::parse("request-v2").unwrap(),
        );
        let scope = LocalStorageScope::from_context(&context);
        let operation_id = SyncOperationId::parse("operation-v2").unwrap();

        let operation = crate::measurement_sync_operation_v2(
            operation_id.clone(),
            scope.clone(),
            measurement.clone(),
        )
        .unwrap();

        assert_eq!(operation.id(), &operation_id);
        assert_eq!(operation.scope(), &scope);
        assert_eq!(operation.payload(), &measurement);

        let metadata = operation.payload_metadata().unwrap();
        assert_eq!(metadata.payload_kind(), MEASUREMENT_PAYLOAD_KIND_V1);
        assert_eq!(
            metadata.schema_version(),
            MEASUREMENT_PAYLOAD_SCHEMA_VERSION_V2 as u16
        );
        assert_eq!(metadata.digest_algorithm(), "sha256");
        assert_eq!(metadata.canonicalization(), MEASUREMENT_CANONICALIZATION_V2);
        assert!(metadata.canonical_bytes_verified());
        assert_eq!(
            metadata.canonical_payload_bytes(),
            Some(canonical_bytes.as_slice())
        );
        assert_eq!(
            metadata.digest(),
            &SyncPayloadDigest::sha256(&canonical_bytes)
        );
    }
}
