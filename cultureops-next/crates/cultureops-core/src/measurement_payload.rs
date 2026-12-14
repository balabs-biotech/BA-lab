//! Canonical binary representation for the first synchronized measurement schema.
//!
//! The format is deliberately independent of serde and JSON canonicalization.
//! All strings are UTF-8 with their exact stored bytes; no Unicode normalization,
//! trimming, case folding or line-ending conversion is performed. Numeric
//! readings use the exact IEEE-754 binary64 bit pattern in big-endian order,
//! including the sign bit of zero. The domain constructor already rejects
//! non-finite values.

use cultureops_laboratory::{
    MeasurementRecord as LaboratoryMeasurementRecord, MeasurementSubject, MeasurementSubjectKind,
};

use crate::{
    CultureId, LocalStorageScope, MeasurementId, MeasurementRecord, ObservationTarget, SampleId,
    SyncOperation, SyncOperationId, SyncPayloadMetadataError,
};

/// Stable payload-kind identifier for measurement records.
pub const MEASUREMENT_PAYLOAD_KIND_V1: &str = "measurement";
/// Stable schema version for the first measurement payload.
pub const MEASUREMENT_PAYLOAD_SCHEMA_VERSION_V1: u32 = 1;
/// Stable canonicalization identifier for the first measurement payload.
pub const MEASUREMENT_CANONICALIZATION_V1: &str = "bal-measurement-bin-v1";
/// Stable schema version for the version-preserving measurement payload.
pub const MEASUREMENT_PAYLOAD_SCHEMA_VERSION_V2: u32 = 2;
/// Stable canonicalization identifier for the version-preserving measurement payload.
pub const MEASUREMENT_CANONICALIZATION_V2: &str = "bal-measurement-bin-v2";

/// Failure while producing the canonical measurement byte representation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeasurementPayloadError {
    FieldTooLarge,
}

/// Failure while decoding the canonical measurement v1 byte representation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeasurementPayloadDecodeError {
    InvalidEncoding,
}

/// Decodes one complete canonical measurement v1 payload.
///
/// The decoder rejects unsupported magic/version bytes, invalid UTF-8,
/// unknown discriminants, truncated fields, trailing bytes and values rejected
/// by the domain constructor. It never normalizes or rewrites field contents.
pub fn decode_measurement_v1(
    bytes: &[u8],
) -> Result<MeasurementRecord, MeasurementPayloadDecodeError> {
    let mut reader = MeasurementPayloadReader::new(bytes);
    if reader.take(6)? != b"BALM\0\x01" {
        return Err(MeasurementPayloadDecodeError::InvalidEncoding);
    }

    let id = MeasurementId::parse(reader.string()?)
        .map_err(|_| MeasurementPayloadDecodeError::InvalidEncoding)?;
    let target_tag = reader.byte()?;
    let target_id = reader.string()?;
    let target = match target_tag {
        0 => ObservationTarget::Culture(
            CultureId::parse(target_id)
                .map_err(|_| MeasurementPayloadDecodeError::InvalidEncoding)?,
        ),
        1 => ObservationTarget::Sample(
            SampleId::parse(target_id)
                .map_err(|_| MeasurementPayloadDecodeError::InvalidEncoding)?,
        ),
        _ => return Err(MeasurementPayloadDecodeError::InvalidEncoding),
    };

    let variable_code = reader.string()?;
    let value_bytes: [u8; 8] = reader
        .take(8)?
        .try_into()
        .map_err(|_| MeasurementPayloadDecodeError::InvalidEncoding)?;
    let value = f64::from_bits(u64::from_be_bytes(value_bytes));
    let unit_code = reader.string()?;
    let measured_at_bytes: [u8; 8] = reader
        .take(8)?
        .try_into()
        .map_err(|_| MeasurementPayloadDecodeError::InvalidEncoding)?;
    let measured_at = i64::from_be_bytes(measured_at_bytes);
    let method_code = reader.optional_string()?;
    let instrument_id = reader.optional_string()?;

    if !reader.finished() {
        return Err(MeasurementPayloadDecodeError::InvalidEncoding);
    }

    MeasurementRecord::new(
        id,
        target,
        variable_code,
        value,
        unit_code,
        measured_at,
        method_code,
        instrument_id,
    )
    .map_err(|_| MeasurementPayloadDecodeError::InvalidEncoding)
}

struct MeasurementPayloadReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> MeasurementPayloadReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], MeasurementPayloadDecodeError> {
        let end = self
            .offset
            .checked_add(length)
            .ok_or(MeasurementPayloadDecodeError::InvalidEncoding)?;
        let value = self
            .bytes
            .get(self.offset..end)
            .ok_or(MeasurementPayloadDecodeError::InvalidEncoding)?;
        self.offset = end;
        Ok(value)
    }

    fn byte(&mut self) -> Result<u8, MeasurementPayloadDecodeError> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, MeasurementPayloadDecodeError> {
        let bytes: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| MeasurementPayloadDecodeError::InvalidEncoding)?;
        Ok(u32::from_be_bytes(bytes))
    }

    fn u16(&mut self) -> Result<u16, MeasurementPayloadDecodeError> {
        let bytes: [u8; 2] = self
            .take(2)?
            .try_into()
            .map_err(|_| MeasurementPayloadDecodeError::InvalidEncoding)?;
        Ok(u16::from_be_bytes(bytes))
    }

    fn string(&mut self) -> Result<String, MeasurementPayloadDecodeError> {
        let length = usize::try_from(self.u32()?)
            .map_err(|_| MeasurementPayloadDecodeError::InvalidEncoding)?;
        let value = std::str::from_utf8(self.take(length)?)
            .map_err(|_| MeasurementPayloadDecodeError::InvalidEncoding)?;
        Ok(value.to_owned())
    }

    fn optional_string(&mut self) -> Result<Option<String>, MeasurementPayloadDecodeError> {
        match self.byte()? {
            0 => Ok(None),
            1 => Ok(Some(self.string()?)),
            _ => Err(MeasurementPayloadDecodeError::InvalidEncoding),
        }
    }

    fn finished(&self) -> bool {
        self.offset == self.bytes.len()
    }
}

/// Failure while constructing a versioned measurement sync operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeasurementSyncOperationError {
    CanonicalPayload(MeasurementPayloadError),
    SyncMetadata(SyncPayloadMetadataError),
}

/// Builds a versioned sync operation using the canonical measurement v1 bytes.
///
/// The supplied operation ID and local scope are retained unchanged. The
/// operation constructor calculates and stores SHA-256 over the exact bytes
/// emitted by the measurement encoder.
pub fn measurement_sync_operation_v1(
    operation_id: SyncOperationId,
    scope: LocalStorageScope,
    measurement: MeasurementRecord,
) -> Result<SyncOperation<MeasurementRecord>, MeasurementSyncOperationError> {
    let canonical_bytes = canonical_measurement_v1(&measurement)
        .map_err(MeasurementSyncOperationError::CanonicalPayload)?;
    let schema_version = u16::try_from(MEASUREMENT_PAYLOAD_SCHEMA_VERSION_V1)
        .expect("measurement schema version fits in u16");

    SyncOperation::new_versioned_from_canonical_bytes(
        operation_id,
        scope,
        measurement,
        MEASUREMENT_PAYLOAD_KIND_V1,
        schema_version,
        MEASUREMENT_CANONICALIZATION_V1,
        &canonical_bytes,
    )
    .map_err(MeasurementSyncOperationError::SyncMetadata)
}

/// Encodes a canonical Laboratory measurement using the additive, version-preserving v2 contract.
///
/// Unlike v1, v2 stores the subject's contract version. The historical v1
/// encoder remains unchanged so already-queued operations retain their bytes.
pub fn canonical_measurement_v2(
    measurement: &LaboratoryMeasurementRecord,
) -> Result<Vec<u8>, MeasurementPayloadError> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"BALM\0\x02");
    append_string(&mut bytes, measurement.id())?;

    match measurement.subject().kind() {
        MeasurementSubjectKind::Culture => bytes.push(0),
        MeasurementSubjectKind::Sample => bytes.push(1),
    }
    append_string(&mut bytes, measurement.subject().reference().as_str())?;
    bytes.extend_from_slice(
        &measurement
            .subject()
            .reference()
            .contract_version()
            .to_be_bytes(),
    );

    append_string(&mut bytes, measurement.variable_code())?;
    bytes.extend_from_slice(&measurement.value().to_bits().to_be_bytes());
    append_string(&mut bytes, measurement.unit_code())?;
    bytes.extend_from_slice(&measurement.measured_at().to_be_bytes());
    append_optional_string(&mut bytes, measurement.method_code())?;
    append_optional_string(&mut bytes, measurement.instrument_id())?;

    Ok(bytes)
}

/// Builds a versioned sync operation using the canonical measurement v2 bytes.
///
/// The v2 schema preserves the biological subject's contract version in the
/// canonical payload while retaining the stable "measurement" payload kind.
pub fn measurement_sync_operation_v2(
    operation_id: SyncOperationId,
    scope: LocalStorageScope,
    measurement: LaboratoryMeasurementRecord,
) -> Result<
    SyncOperation<LaboratoryMeasurementRecord>,
    MeasurementSyncOperationError,
> {
    let canonical_bytes = canonical_measurement_v2(&measurement)
        .map_err(MeasurementSyncOperationError::CanonicalPayload)?;
    let schema_version = u16::try_from(MEASUREMENT_PAYLOAD_SCHEMA_VERSION_V2)
        .expect("measurement schema version fits in u16");

    SyncOperation::new_versioned_from_canonical_bytes(
        operation_id,
        scope,
        measurement,
        MEASUREMENT_PAYLOAD_KIND_V1,
        schema_version,
        MEASUREMENT_CANONICALIZATION_V2,
        &canonical_bytes,
    )
    .map_err(MeasurementSyncOperationError::SyncMetadata)
}

/// Decodes one complete canonical measurement v2 payload.
///
/// Unlike the historical v1 decoder, this reconstructs the biological
/// subject's explicit contract version. The v1 decoder and byte contract
/// remain unchanged.
pub fn decode_measurement_v2(
    bytes: &[u8],
) -> Result<LaboratoryMeasurementRecord, MeasurementPayloadDecodeError> {
    let mut reader = MeasurementPayloadReader::new(bytes);
    if reader.take(6)? != b"BALM\0\x02" {
        return Err(MeasurementPayloadDecodeError::InvalidEncoding);
    }

    let id = reader.string()?;
    let subject_kind = match reader.byte()? {
        0 => MeasurementSubjectKind::Culture,
        1 => MeasurementSubjectKind::Sample,
        _ => return Err(MeasurementPayloadDecodeError::InvalidEncoding),
    };
    let subject_reference = reader.string()?;
    let subject_version = reader.u16()?;
    let subject =
        MeasurementSubject::from_versioned(subject_kind, subject_reference, subject_version)
            .map_err(|_| MeasurementPayloadDecodeError::InvalidEncoding)?;

    let variable_code = reader.string()?;
    let value_bytes: [u8; 8] = reader
        .take(8)?
        .try_into()
        .map_err(|_| MeasurementPayloadDecodeError::InvalidEncoding)?;
    let value = f64::from_bits(u64::from_be_bytes(value_bytes));
    let unit_code = reader.string()?;
    let measured_at_bytes: [u8; 8] = reader
        .take(8)?
        .try_into()
        .map_err(|_| MeasurementPayloadDecodeError::InvalidEncoding)?;
    let measured_at = i64::from_be_bytes(measured_at_bytes);
    let method_code = reader.optional_string()?;
    let instrument_id = reader.optional_string()?;

    if !reader.finished() {
        return Err(MeasurementPayloadDecodeError::InvalidEncoding);
    }

    LaboratoryMeasurementRecord::new(
        id,
        subject,
        variable_code,
        value,
        unit_code,
        measured_at,
        method_code,
        instrument_id,
    )
    .map_err(|_| MeasurementPayloadDecodeError::InvalidEncoding)
}

/// Encodes one validated Core compatibility measurement using the immutable v1 binary contract.
///
/// Layout (all integers big-endian): magic/version, measurement ID, target
/// tag and ID, variable code, binary64 value, unit, timestamp, then optional
/// method and instrument fields. The order and bytes are retained for queued
/// historical operations. Scope remains part of the outer sync key.
pub fn canonical_measurement_v1(
    measurement: &MeasurementRecord,
) -> Result<Vec<u8>, MeasurementPayloadError> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"BALM\0\x01");
    append_string(&mut bytes, measurement.id().as_str())?;

    match measurement.target() {
        ObservationTarget::Culture(id) => {
            bytes.push(0);
            append_string(&mut bytes, id.as_str())?;
        }
        ObservationTarget::Sample(id) => {
            bytes.push(1);
            append_string(&mut bytes, id.as_str())?;
        }
    }

    append_string(&mut bytes, measurement.variable_code())?;
    bytes.extend_from_slice(&measurement.value().to_bits().to_be_bytes());
    append_string(&mut bytes, measurement.unit_code())?;
    bytes.extend_from_slice(&measurement.measured_at().to_be_bytes());

    append_optional_string(&mut bytes, measurement.method_code())?;
    append_optional_string(&mut bytes, measurement.instrument_id())?;

    Ok(bytes)
}

fn append_string(bytes: &mut Vec<u8>, value: &str) -> Result<(), MeasurementPayloadError> {
    let length = u32::try_from(value.len()).map_err(|_| MeasurementPayloadError::FieldTooLarge)?;
    bytes.extend_from_slice(&length.to_be_bytes());
    bytes.extend_from_slice(value.as_bytes());
    Ok(())
}

fn append_optional_string(
    bytes: &mut Vec<u8>,
    value: Option<&str>,
) -> Result<(), MeasurementPayloadError> {
    match value {
        Some(value) => {
            bytes.push(1);
            append_string(bytes, value)
        }
        None => {
            bytes.push(0);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::canonical_measurement_v1;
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
        use std::fmt::Write as _;

        let mut encoded = String::with_capacity(bytes.len() * 2);
        for byte in bytes {
            write!(&mut encoded, "{byte:02x}").unwrap();
        }
        encoded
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

    #[test]
    fn measurement_sync_operation_v1_pins_the_canonical_bytes_and_digest() {
        use crate::{
            ApplicationContext, LocalStorageScope, OrganizationId, RequestId, SyncOperationId,
            UserId,
        };

        let record = measurement(
            "m-sync-1",
            ObservationTarget::Culture(CultureId::parse("culture-1").unwrap()),
            24.5,
            Some("probe"),
            None,
        );
        let expected_bytes = canonical_measurement_v1(&record).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("sync-user").unwrap(),
            OrganizationId::parse("sync-org").unwrap(),
            RequestId::parse("sync-request").unwrap(),
        );

        let operation = super::measurement_sync_operation_v1(
            SyncOperationId::parse("operation-1").unwrap(),
            LocalStorageScope::from_context(&context),
            record.clone(),
        )
        .unwrap();

        let metadata = operation.payload_metadata().unwrap();
        assert_eq!(metadata.payload_kind(), super::MEASUREMENT_PAYLOAD_KIND_V1);
        assert_eq!(
            metadata.schema_version(),
            super::MEASUREMENT_PAYLOAD_SCHEMA_VERSION_V1 as u16
        );
        assert_eq!(
            metadata.canonicalization(),
            super::MEASUREMENT_CANONICALIZATION_V1
        );
        assert_eq!(
            metadata.canonical_payload_bytes(),
            Some(expected_bytes.as_slice())
        );
        assert_eq!(
            metadata.digest().as_bytes(),
            crate::SyncPayloadDigest::sha256(&expected_bytes).as_bytes()
        );
        assert_eq!(operation.payload(), &record);
    }

    #[test]
    fn measurement_sync_operation_v1_keeps_the_caller_operation_id_and_scope() {
        use crate::{
            ApplicationContext, LocalStorageScope, OrganizationId, RequestId, SyncOperationId,
            UserId,
        };

        let record = measurement(
            "m-sync-2",
            ObservationTarget::Culture(CultureId::parse("culture-2").unwrap()),
            18.0,
            None,
            None,
        );
        let context = ApplicationContext::new(
            UserId::parse("sync-user-2").unwrap(),
            OrganizationId::parse("sync-org-2").unwrap(),
            RequestId::parse("sync-request-2").unwrap(),
        );
        let scope = LocalStorageScope::from_context(&context);
        let operation_id = SyncOperationId::parse("stable-operation-id").unwrap();

        let operation =
            super::measurement_sync_operation_v1(operation_id.clone(), scope.clone(), record)
                .unwrap();

        assert_eq!(operation.id(), &operation_id);
        assert_eq!(operation.scope(), &scope);
    }
    #[test]
    fn decode_measurement_v1_round_trips_the_canonical_record() {
        let original = measurement(
            "round-trip-1",
            ObservationTarget::Sample(crate::SampleId::parse("sample-1").unwrap()),
            -0.0,
            Some("méthode"),
            Some("instrument-温度"),
        );

        let bytes = canonical_measurement_v1(&original).unwrap();
        let decoded = super::decode_measurement_v1(&bytes).unwrap();

        assert_eq!(decoded, original);
        assert_eq!(canonical_measurement_v1(&decoded).unwrap(), bytes);
    }

    #[test]
    fn decode_measurement_v1_rejects_truncated_input() {
        let original = measurement(
            "truncated-1",
            ObservationTarget::Culture(CultureId::parse("culture-1").unwrap()),
            20.0,
            None,
            None,
        );
        let mut bytes = canonical_measurement_v1(&original).unwrap();
        bytes.pop();

        assert!(super::decode_measurement_v1(&bytes).is_err());
    }

    #[test]
    fn decode_measurement_v1_rejects_unknown_target_tags() {
        let original = measurement(
            "bad-target-1",
            ObservationTarget::Culture(CultureId::parse("culture-1").unwrap()),
            20.0,
            None,
            None,
        );
        let mut bytes = canonical_measurement_v1(&original).unwrap();
        let target_tag_offset = 6 + 4 + original.id().as_str().len();
        bytes[target_tag_offset] = 9;

        assert!(super::decode_measurement_v1(&bytes).is_err());
    }

    #[test]
    fn decode_measurement_v1_rejects_invalid_utf8() {
        let original = measurement(
            "invalid-utf8-1",
            ObservationTarget::Culture(CultureId::parse("culture-1").unwrap()),
            20.0,
            None,
            None,
        );
        let mut bytes = canonical_measurement_v1(&original).unwrap();
        let first_id_byte_offset = 6 + 4;
        bytes[first_id_byte_offset] = 0xff;

        assert!(super::decode_measurement_v1(&bytes).is_err());
    }

    #[test]
    fn decode_measurement_v1_rejects_trailing_bytes() {
        let original = measurement(
            "trailing-1",
            ObservationTarget::Culture(CultureId::parse("culture-1").unwrap()),
            20.0,
            None,
            None,
        );
        let mut bytes = canonical_measurement_v1(&original).unwrap();
        bytes.push(0);

        assert!(super::decode_measurement_v1(&bytes).is_err());
    }

    #[test]
    fn decode_measurement_v1_rejects_unknown_magic_or_version() {
        let original = measurement(
            "magic-1",
            ObservationTarget::Culture(CultureId::parse("culture-1").unwrap()),
            20.0,
            None,
            None,
        );
        let mut bytes = canonical_measurement_v1(&original).unwrap();
        bytes[5] = 2;

        assert!(super::decode_measurement_v1(&bytes).is_err());
    }
}
