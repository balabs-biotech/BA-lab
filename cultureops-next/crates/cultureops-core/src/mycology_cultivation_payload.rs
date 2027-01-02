//! Versioned canonical JSON payloads for Mycology cultivation events.
use crate::{
    LocalStorageScope, SyncApplyRequest, SyncOperation, SyncOperationId, SyncPayloadMetadataError,
    SyncProtocolVersion, SyncTransportEnvelope, SyncTransportEnvelopeError,
};
use cultureops_mycology::{
    CultivationCycle, CultivationEvent, CultivationEventKind, CultivationRegister,
};

pub const MYCOLOGY_CULTIVATION_PAYLOAD_KIND_V1: &str = "mycology.cultivation-event";
pub const MYCOLOGY_CULTIVATION_PAYLOAD_SCHEMA_VERSION_V1: u16 = 1;
pub const MYCOLOGY_CULTIVATION_PAYLOAD_SCHEMA_VERSION_V2: u16 = 2;
pub const MYCOLOGY_CULTIVATION_CANONICALIZATION_V1: &str = "rfc8785-jcs";

#[derive(Clone, Debug, PartialEq)]
pub struct MycologyCultivationSyncPayload {
    cycle_id: String,
    inoculum_culture_id: String,
    substrate_material_id: String,
    biological_catalog_version_id: Option<String>,
    biological_strain_id: Option<String>,
    event: CultivationEvent,
}

impl MycologyCultivationSyncPayload {
    pub fn new(cycle: &CultivationCycle, event: CultivationEvent) -> Self {
        Self {
            cycle_id: cycle.id().as_str().to_owned(),
            inoculum_culture_id: cycle.inoculum_culture_id().as_str().to_owned(),
            substrate_material_id: cycle.substrate_material().as_str().to_owned(),
            biological_catalog_version_id: cycle
                .biological_strain()
                .map(|reference| reference.catalog_version_id().to_owned()),
            biological_strain_id: cycle
                .biological_strain()
                .map(|reference| reference.strain_id().as_str().to_owned()),
            event,
        }
    }
    pub fn cycle_id(&self) -> &str {
        &self.cycle_id
    }
    pub fn event(&self) -> &CultivationEvent {
        &self.event
    }

    /// RFC 8785 JSON bytes with object members emitted in lexicographic order.
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, MycologyCultivationPayloadError> {
        let cycle_id = json_string(&self.cycle_id);
        let inoculum_culture_id = json_string(&self.inoculum_culture_id);
        let substrate_material_id = json_string(&self.substrate_material_id);
        let event_id = json_string(self.event.id().as_str());
        let occurred_at = self.event.occurred_at().to_string();
        let kind = match self.event.kind() {
            CultivationEventKind::Inoculated => r#"{"type":"inoculated"}"#.to_owned(),
            CultivationEventKind::FruitingInitiated => {
                r#"{"type":"fruiting_initiated"}"#.to_owned()
            }
            CultivationEventKind::HarvestRecorded {
                flush_number,
                fresh_weight_g,
            } => {
                if !fresh_weight_g.is_finite() || *fresh_weight_g <= 0.0 || *flush_number == 0 {
                    return Err(MycologyCultivationPayloadError::InvalidEvent);
                }
                let number = canonical_jcs_number(*fresh_weight_g)?;
                format!(
                    r#"{{"flush_number":{flush_number},"fresh_weight_g":{number},"type":"harvest_recorded"}}"#
                )
            }
            CultivationEventKind::ContaminationReported { observation } => {
                if observation.trim().is_empty() {
                    return Err(MycologyCultivationPayloadError::InvalidEvent);
                }
                format!(
                    r#"{{"observation":{},"type":"contamination_reported"}}"#,
                    json_string(observation)
                )
            }
            CultivationEventKind::Closed => r#"{"type":"closed"}"#.to_owned(),
            CultivationEventKind::Aborted { reason } => {
                let reason = reason
                    .as_deref()
                    .map(json_string)
                    .unwrap_or_else(|| "null".to_owned());
                format!(r#"{{"reason":{reason},"type":"aborted"}}"#)
            }
        };
        let event_json = format!(
            r#"{{"event_id":{event_id},"kind":{kind},"occurred_at":{occurred_at}}}"#
        );
        let json = match (
            self.biological_catalog_version_id.as_deref(),
            self.biological_strain_id.as_deref(),
        ) {
            (None, None) => format!(
                r#"{{"cycle_id":{cycle_id},"event":{event_json},"inoculum_culture_id":{inoculum_culture_id},"schema_version":1,"substrate_material_id":{substrate_material_id}}}"#
            ),
            (Some(catalog_version), Some(strain_id)) => format!(
                r#"{{"biological_catalog_version_id":{},"biological_strain_id":{},"cycle_id":{cycle_id},"event":{event_json},"inoculum_culture_id":{inoculum_culture_id},"schema_version":2,"substrate_material_id":{substrate_material_id}}}"#,
                json_string(catalog_version),
                json_string(strain_id),
            ),
            _ => return Err(MycologyCultivationPayloadError::InvalidBiologicalProvenance),
        };
        Ok(json.into_bytes())
    }
}

fn json_string(value: &str) -> String {
    serde_json::to_string(value).expect("serializing a UTF-8 string cannot fail")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MycologyCultivationPayloadError {
    InvalidEvent,
    InvalidBiologicalProvenance,
}

/// Formats a finite binary64 using the ECMAScript/JCS decimal thresholds.
fn canonical_jcs_number(value: f64) -> Result<String, MycologyCultivationPayloadError> {
    if !value.is_finite() {
        return Err(MycologyCultivationPayloadError::InvalidEvent);
    }
    if value == 0.0 {
        return Ok("0".to_owned());
    }
    let scientific = format!("{:e}", value.abs());
    let (mantissa, exponent) = scientific
        .split_once('e')
        .ok_or(MycologyCultivationPayloadError::InvalidEvent)?;
    let exponent: i32 = exponent
        .parse()
        .map_err(|_| MycologyCultivationPayloadError::InvalidEvent)?;
    let digits: String = mantissa
        .chars()
        .filter(|character| *character != '.')
        .collect();
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if (-6..21).contains(&exponent) {
        let decimal_position = exponent + 1;
        let body = if decimal_position <= 0 {
            format!("0.{}{}", "0".repeat((-decimal_position) as usize), digits)
        } else if decimal_position as usize >= digits.len() {
            format!(
                "{}{}",
                digits,
                "0".repeat(decimal_position as usize - digits.len())
            )
        } else {
            let split = decimal_position as usize;
            format!("{}.{}", &digits[..split], &digits[split..])
        };
        Ok(format!("{sign}{body}"))
    } else {
        let fraction = digits.get(1..).unwrap_or_default();
        let significand = if fraction.is_empty() {
            digits[..1].to_owned()
        } else {
            format!("{}.{}", &digits[..1], fraction)
        };
        let exponent_sign = if exponent >= 0 { "+" } else { "" };
        Ok(format!("{sign}{significand}e{exponent_sign}{exponent}"))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MycologyCultivationSyncOperationError {
    InvalidPayload(MycologyCultivationPayloadError),
    InvalidMetadata(SyncPayloadMetadataError),
}

pub fn mycology_cultivation_sync_operation_v1(
    operation_id: SyncOperationId,
    scope: LocalStorageScope,
    payload: MycologyCultivationSyncPayload,
) -> Result<SyncOperation<String>, MycologyCultivationSyncOperationError> {
    if payload.biological_catalog_version_id.is_some()
        || payload.biological_strain_id.is_some()
    {
        return Err(MycologyCultivationSyncOperationError::InvalidPayload(
            MycologyCultivationPayloadError::InvalidBiologicalProvenance,
        ));
    }
    let bytes = payload
        .canonical_bytes()
        .map_err(MycologyCultivationSyncOperationError::InvalidPayload)?;
    let serialized = String::from_utf8(bytes.clone()).map_err(|_| {
        MycologyCultivationSyncOperationError::InvalidPayload(
            MycologyCultivationPayloadError::InvalidEvent,
        )
    })?;
    SyncOperation::new_versioned_from_canonical_bytes(
        operation_id,
        scope,
        serialized,
        MYCOLOGY_CULTIVATION_PAYLOAD_KIND_V1,
        MYCOLOGY_CULTIVATION_PAYLOAD_SCHEMA_VERSION_V1,
        MYCOLOGY_CULTIVATION_CANONICALIZATION_V1,
        &bytes,
    )
    .map_err(MycologyCultivationSyncOperationError::InvalidMetadata)
}

/// Creates an operation using the payload schema pinned by the cycle.
/// Cycles without biological provenance retain the byte-identical V1 contract.
pub fn mycology_cultivation_sync_operation(
    operation_id: SyncOperationId,
    scope: LocalStorageScope,
    payload: MycologyCultivationSyncPayload,
) -> Result<SyncOperation<String>, MycologyCultivationSyncOperationError> {
    let bytes = payload
        .canonical_bytes()
        .map_err(MycologyCultivationSyncOperationError::InvalidPayload)?;
    let schema_version = if payload.biological_catalog_version_id.is_some() {
        MYCOLOGY_CULTIVATION_PAYLOAD_SCHEMA_VERSION_V2
    } else {
        MYCOLOGY_CULTIVATION_PAYLOAD_SCHEMA_VERSION_V1
    };
    let serialized = String::from_utf8(bytes.clone()).map_err(|_| {
        MycologyCultivationSyncOperationError::InvalidPayload(
            MycologyCultivationPayloadError::InvalidEvent,
        )
    })?;
    SyncOperation::new_versioned_from_canonical_bytes(
        operation_id,
        scope,
        serialized,
        MYCOLOGY_CULTIVATION_PAYLOAD_KIND_V1,
        schema_version,
        MYCOLOGY_CULTIVATION_CANONICALIZATION_V1,
        &bytes,
    )
    .map_err(MycologyCultivationSyncOperationError::InvalidMetadata)
}

/// Builds a transport envelope only when the queued event is present at the
/// expected position in the persisted, append-only cultivation history.
/// The server revision starts at zero before the first event, so the zero-based
/// event index is the optimistic revision expected by the RPC.
pub fn mycology_cultivation_sync_envelope_v1(
    request: SyncApplyRequest<String>,
    persisted_register: &CultivationRegister,
) -> Result<SyncTransportEnvelope, MycologyCultivationEnvelopeError> {
    let operation = request.operation();
    let metadata = operation
        .payload_metadata()
        .ok_or(MycologyCultivationEnvelopeError::UnpinnedPayload)?;
    let schema_version = metadata.schema_version();
    if metadata.payload_kind() != MYCOLOGY_CULTIVATION_PAYLOAD_KIND_V1
        || !matches!(
            schema_version,
            MYCOLOGY_CULTIVATION_PAYLOAD_SCHEMA_VERSION_V1
                | MYCOLOGY_CULTIVATION_PAYLOAD_SCHEMA_VERSION_V2
        )
        || metadata.canonicalization() != MYCOLOGY_CULTIVATION_CANONICALIZATION_V1
        || metadata.digest_algorithm() != "sha256"
    {
        return Err(MycologyCultivationEnvelopeError::UnsupportedPayload);
    }
    let canonical_bytes = metadata
        .canonical_payload_bytes()
        .ok_or(MycologyCultivationEnvelopeError::UnpinnedPayload)?;
    if operation.payload().as_bytes() != canonical_bytes {
        return Err(MycologyCultivationEnvelopeError::PayloadBytesMismatch);
    }
    let payload: serde_json::Value = serde_json::from_slice(canonical_bytes)
        .map_err(|_| MycologyCultivationEnvelopeError::InvalidPayload)?;
    if payload
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
        != Some(u64::from(schema_version))
    {
        return Err(MycologyCultivationEnvelopeError::InvalidPayload);
    }
    let cycle_id = payload
        .get("cycle_id")
        .and_then(serde_json::Value::as_str)
        .ok_or(MycologyCultivationEnvelopeError::InvalidPayload)?;
    let event_id = payload
        .get("event")
        .and_then(|event| event.get("event_id"))
        .and_then(serde_json::Value::as_str)
        .ok_or(MycologyCultivationEnvelopeError::InvalidPayload)?;
    let cycle = persisted_register
        .cycles()
        .iter()
        .find(|cycle| cycle.id().as_str() == cycle_id)
        .ok_or(MycologyCultivationEnvelopeError::CycleNotFound)?;
    let (event_index, persisted_event) = cycle
        .events()
        .iter()
        .enumerate()
        .find(|(_, event)| event.id().as_str() == event_id)
        .ok_or(MycologyCultivationEnvelopeError::EventNotFound)?;
    let expected = MycologyCultivationSyncPayload::new(cycle, persisted_event.clone())
        .canonical_bytes()
        .map_err(MycologyCultivationEnvelopeError::Payload)?;
    if expected.as_slice() != canonical_bytes
        || payload
            .get("inoculum_culture_id")
            .and_then(serde_json::Value::as_str)
            != Some(cycle.inoculum_culture_id().as_str())
        || payload
            .get("substrate_material_id")
            .and_then(serde_json::Value::as_str)
            != Some(cycle.substrate_material().as_str())
    {
        return Err(MycologyCultivationEnvelopeError::PayloadDoesNotMatchHistory);
    }
    SyncTransportEnvelope::from_apply_request(
        request,
        SyncProtocolVersion::CURRENT,
        schema_version,
        Some(event_index as u64),
    )
    .map_err(MycologyCultivationEnvelopeError::Envelope)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MycologyCultivationEnvelopeError {
    UnpinnedPayload,
    UnsupportedPayload,
    PayloadBytesMismatch,
    InvalidPayload,
    CycleNotFound,
    EventNotFound,
    PayloadDoesNotMatchHistory,
    Payload(MycologyCultivationPayloadError),
    Envelope(SyncTransportEnvelopeError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_mycology::{
        CultivationCycle, CultivationCycleId, CultivationEventId, CultureId, MaterialReference,
    };

    fn cycle() -> CultivationCycle {
        CultivationCycle::start(
            CultivationCycleId::parse("cycle-1").unwrap(),
            CultureId::parse("culture-1").unwrap(),
            MaterialReference::new("substrate-1").unwrap(),
            CultivationEventId::parse("event-0").unwrap(),
            100,
        )
        .unwrap()
    }

    #[test]
    fn harvest_payload_has_stable_jcs_member_order_and_schema_version() {
        let mut cycle = cycle();
        cycle
            .begin_fruiting(CultivationEventId::parse("event-1").unwrap(), 110)
            .unwrap();
        cycle
            .record_harvest(
                CultivationEventId::parse("event-2").unwrap(),
                1,
                1250.0,
                120,
            )
            .unwrap();
        let payload = MycologyCultivationSyncPayload::new(&cycle, cycle.events()[2].clone());
        let bytes = payload.canonical_bytes().unwrap();
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            r#"{"cycle_id":"cycle-1","event":{"event_id":"event-2","kind":{"flush_number":1,"fresh_weight_g":1250,"type":"harvest_recorded"},"occurred_at":120},"inoculum_culture_id":"culture-1","schema_version":1,"substrate_material_id":"substrate-1"}"#
        );
    }

    #[test]
    fn jcs_numbers_follow_ecmascript_decimal_and_exponent_thresholds() {
        assert_eq!(canonical_jcs_number(1.0).unwrap(), "1");
        assert_eq!(canonical_jcs_number(1_250.0).unwrap(), "1250");
        assert_eq!(canonical_jcs_number(0.000001).unwrap(), "0.000001");
        assert_eq!(canonical_jcs_number(0.0000001).unwrap(), "1e-7");
        assert_eq!(canonical_jcs_number(1e20).unwrap(), "100000000000000000000");
        assert_eq!(canonical_jcs_number(1e21).unwrap(), "1e+21");
    }

    #[test]
    fn sync_operation_pins_the_exact_canonical_payload_and_sha256() {
        use crate::{
            ApplicationContext, LocalStorageScope, OrganizationId, RequestId, SyncOperationId,
            SyncPayloadDigest, UserId,
        };
        let mut cycle = cycle();
        cycle
            .begin_fruiting(CultivationEventId::parse("event-1").unwrap(), 110)
            .unwrap();
        cycle
            .record_harvest(
                CultivationEventId::parse("event-2").unwrap(),
                1,
                1250.0,
                120,
            )
            .unwrap();
        let payload = MycologyCultivationSyncPayload::new(&cycle, cycle.events()[2].clone());
        let expected = payload.canonical_bytes().unwrap();
        let scope = LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse("user-1").unwrap(),
            OrganizationId::parse("org-1").unwrap(),
            RequestId::parse("request-1").unwrap(),
        ));
        let operation = mycology_cultivation_sync_operation_v1(
            SyncOperationId::parse("myco-op-1").unwrap(),
            scope,
            payload,
        )
        .unwrap();
        assert_eq!(operation.payload().as_bytes(), expected.as_slice());
        let metadata = operation.payload_metadata().unwrap();
        assert_eq!(
            metadata.payload_kind(),
            MYCOLOGY_CULTIVATION_PAYLOAD_KIND_V1
        );
        assert_eq!(
            metadata.schema_version(),
            MYCOLOGY_CULTIVATION_PAYLOAD_SCHEMA_VERSION_V1
        );
        assert_eq!(
            metadata.canonicalization(),
            MYCOLOGY_CULTIVATION_CANONICALIZATION_V1
        );
        assert_eq!(
            metadata.canonical_payload_bytes(),
            Some(expected.as_slice())
        );
        assert_eq!(metadata.digest(), &SyncPayloadDigest::sha256(&expected));
        assert!(metadata.canonical_bytes_verified());
    }

    fn request_for_event(
        cycle: &CultivationCycle,
        event_index: usize,
    ) -> crate::SyncApplyRequest<String> {
        use crate::{
            ApplicationContext, LocalStorageScope, OrganizationId, RequestId, SyncOperationId,
            SyncPayloadDigest, UserId,
        };
        let payload =
            MycologyCultivationSyncPayload::new(cycle, cycle.events()[event_index].clone());
        let bytes = payload.canonical_bytes().unwrap();
        let serialized = String::from_utf8(bytes.clone()).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("user-1").unwrap(),
            OrganizationId::parse("org-1").unwrap(),
            RequestId::parse("request-1").unwrap(),
        );
        let operation = SyncOperation::new_versioned_from_canonical_bytes(
            SyncOperationId::parse(format!("myco-op-{event_index}")).unwrap(),
            LocalStorageScope::from_context(&context),
            serialized,
            MYCOLOGY_CULTIVATION_PAYLOAD_KIND_V1,
            MYCOLOGY_CULTIVATION_PAYLOAD_SCHEMA_VERSION_V1,
            MYCOLOGY_CULTIVATION_CANONICALIZATION_V1,
            &bytes,
        )
        .unwrap();
        crate::SyncApplyRequest::new(context, operation, SyncPayloadDigest::sha256(&bytes)).unwrap()
    }

    #[test]
    fn envelope_factory_derives_expected_revision_from_persisted_event_position() {
        use cultureops_mycology::{CultivationEventId, CultivationRegister};
        let mut cycle = cycle();
        cycle
            .begin_fruiting(CultivationEventId::parse("event-1").unwrap(), 110)
            .unwrap();
        let mut register = CultivationRegister::new();
        register.register(cycle.clone()).unwrap();

        let envelope =
            mycology_cultivation_sync_envelope_v1(request_for_event(&cycle, 1), &register).unwrap();

        assert_eq!(envelope.expected_revision(), Some(1));
        assert_eq!(envelope.operation_id().as_str(), "myco-op-1");
        let expected = request_for_event(&cycle, 1);
        assert_eq!(
            envelope.canonical_payload_bytes(),
            expected.operation().payload().as_bytes()
        );
    }

    #[test]
    fn envelope_factory_rejects_events_not_in_the_persisted_cycle_history() {
        use cultureops_mycology::{
            CultivationCycleId, CultivationEventId, CultivationRegister, CultureId,
            MaterialReference,
        };
        let persisted = cycle();
        let mut register = CultivationRegister::new();
        register.register(persisted).unwrap();
        let forged = CultivationCycle::start(
            CultivationCycleId::parse("cycle-1").unwrap(),
            CultureId::parse("culture-1").unwrap(),
            MaterialReference::new("substrate-1").unwrap(),
            CultivationEventId::parse("event-not-persisted").unwrap(),
            100,
        )
        .unwrap();

        let request = request_for_event(&forged, 0);
        assert_eq!(
            mycology_cultivation_sync_envelope_v1(request, &register),
            Err(MycologyCultivationEnvelopeError::EventNotFound)
        );
    }

    #[test]
    fn payload_escapes_unicode_quotes_and_backslashes_deterministically() {
        let mut cycle = cycle();
        cycle
            .report_contamination(
                CultivationEventId::parse("event-1").unwrap(),
                "moisissure-é \"suspectée\" \\ zone",
                110,
            )
            .unwrap();
        let payload = MycologyCultivationSyncPayload::new(&cycle, cycle.events()[1].clone());
        let encoded = payload.canonical_bytes().unwrap();
        assert!(String::from_utf8(encoded)
            .unwrap()
            .contains(r#""observation":"moisissure-é \"suspectée\" \\ zone""#));
    }
    #[test]
    fn biological_provenance_uses_v2_and_is_pinned_through_the_transport_envelope() {
        use crate::{
            ApplicationContext, OrganizationId, RequestId, SyncPayloadDigest, UserId,
        };
        use cultureops_mycology::{BiologicalStrainReference, StrainId, CultivationRegister};

        let cycle = CultivationCycle::start_with_biological_strain(
            CultivationCycleId::parse("cycle-v2").unwrap(),
            CultureId::parse("culture-1").unwrap(),
            MaterialReference::new("substrate-1").unwrap(),
            BiologicalStrainReference::new(
                "catalog-v7",
                StrainId::parse("strain-v7-1").unwrap(),
            )
            .unwrap(),
            CultivationEventId::parse("event-v2").unwrap(),
            100,
        )
        .unwrap();
        let payload = MycologyCultivationSyncPayload::new(&cycle, cycle.events()[0].clone());
        let bytes = payload.canonical_bytes().unwrap();
        assert_eq!(
            String::from_utf8(bytes.clone()).unwrap(),
            r#"{"biological_catalog_version_id":"catalog-v7","biological_strain_id":"strain-v7-1","cycle_id":"cycle-v2","event":{"event_id":"event-v2","kind":{"type":"inoculated"},"occurred_at":100},"inoculum_culture_id":"culture-1","schema_version":2,"substrate_material_id":"substrate-1"}"#
        );

        let context = ApplicationContext::new(
            UserId::parse("user-1").unwrap(),
            OrganizationId::parse("org-1").unwrap(),
            RequestId::parse("request-1").unwrap(),
        );
        let operation = mycology_cultivation_sync_operation(
            SyncOperationId::parse("myco-v2-op").unwrap(),
            LocalStorageScope::from_context(&context),
            payload,
        )
        .unwrap();
        let metadata = operation.payload_metadata().unwrap();
        assert_eq!(metadata.schema_version(), MYCOLOGY_CULTIVATION_PAYLOAD_SCHEMA_VERSION_V2);
        assert_eq!(metadata.canonical_payload_bytes(), Some(bytes.as_slice()));
        assert_eq!(metadata.digest(), &SyncPayloadDigest::sha256(&bytes));
        assert!(metadata.canonical_bytes_verified());

        let request = crate::SyncApplyRequest::new(
            context,
            operation,
            SyncPayloadDigest::sha256(&bytes),
        )
        .unwrap();
        let mut register = CultivationRegister::new();
        register.register(cycle).unwrap();
        let envelope = mycology_cultivation_sync_envelope_v1(request, &register).unwrap();
        assert_eq!(envelope.expected_revision(), Some(0));
        assert_eq!(envelope.canonical_payload_bytes(), bytes.as_slice());
    }

    #[test]
    fn legacy_cycle_still_emits_the_exact_v1_payload_schema() {
        let cycle = cycle();
        let payload = MycologyCultivationSyncPayload::new(&cycle, cycle.events()[0].clone());
        let bytes = payload.canonical_bytes().unwrap();
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            r#"{"cycle_id":"cycle-1","event":{"event_id":"event-0","kind":{"type":"inoculated"},"occurred_at":100},"inoculum_culture_id":"culture-1","schema_version":1,"substrate_material_id":"substrate-1"}"#
        );
    }

}
