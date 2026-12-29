//! Versioned canonical JSON payloads for Mycology cultivation events.
use cultureops_mycology::{CultivationCycleId, CultivationEvent, CultivationEventKind};
use crate::{LocalStorageScope, SyncOperation, SyncOperationId, SyncPayloadMetadataError};

pub const MYCOLOGY_CULTIVATION_PAYLOAD_KIND_V1: &str = "mycology.cultivation-event";
pub const MYCOLOGY_CULTIVATION_PAYLOAD_SCHEMA_VERSION_V1: u16 = 1;
pub const MYCOLOGY_CULTIVATION_CANONICALIZATION_V1: &str = "rfc8785-jcs";

#[derive(Clone, Debug, PartialEq)]
pub struct MycologyCultivationSyncPayload {
    cycle_id: String,
    event: CultivationEvent,
}

impl MycologyCultivationSyncPayload {
    pub fn new(cycle_id: CultivationCycleId, event: CultivationEvent) -> Self {
        Self { cycle_id: cycle_id.as_str().to_owned(), event }
    }
    pub fn cycle_id(&self) -> &str { &self.cycle_id }
    pub fn event(&self) -> &CultivationEvent { &self.event }

    /// RFC 8785 JSON bytes with object members emitted in lexicographic order.
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, MycologyCultivationPayloadError> {
        let cycle_id = json_string(&self.cycle_id);
        let event_id = json_string(self.event.id().as_str());
        let occurred_at = self.event.occurred_at().to_string();
        let kind = match self.event.kind() {
            CultivationEventKind::Inoculated => format!(r#"{{"type":"inoculated"}}"#),
            CultivationEventKind::FruitingInitiated => format!(r#"{{"type":"fruiting_initiated"}}"#),
            CultivationEventKind::HarvestRecorded { flush_number, fresh_weight_g } => {
                if !fresh_weight_g.is_finite() || *fresh_weight_g <= 0.0 || *flush_number == 0 {
                    return Err(MycologyCultivationPayloadError::InvalidEvent);
                }
                let number = serde_json::Number::from_f64(*fresh_weight_g)
                    .ok_or(MycologyCultivationPayloadError::InvalidEvent)?;
                format!(r#"{{"flush_number":{},"fresh_weight_g":{},"type":"harvest_recorded"}}"#,
                    flush_number, number)
            }
            CultivationEventKind::ContaminationReported { observation } => {
                if observation.trim().is_empty() { return Err(MycologyCultivationPayloadError::InvalidEvent); }
                format!(r#"{{"observation":{},"type":"contamination_reported"}}"#, json_string(observation))
            }
            CultivationEventKind::Closed => format!(r#"{{"type":"closed"}}"#),
            CultivationEventKind::Aborted { reason } => {
                let reason = reason.as_deref().map(json_string).unwrap_or_else(|| "null".to_owned());
                format!(r#"{{"reason":{},"type":"aborted"}}"#, reason)
            }
        };
        let json = format!(
            r#"{{"cycle_id":{},"event":{{"event_id":{},"kind":{},"occurred_at":{}}},"schema_version":1}}"#,
            cycle_id, event_id, kind, occurred_at
        );
        Ok(json.into_bytes())
    }
}

fn json_string(value: &str) -> String {
    serde_json::to_string(value).expect("serializing a UTF-8 string cannot fail")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MycologyCultivationPayloadError { InvalidEvent }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MycologyCultivationSyncOperationError {
    InvalidPayload(MycologyCultivationPayloadError),
    InvalidMetadata(SyncPayloadMetadataError),
}

pub fn mycology_cultivation_sync_operation_v1(
    operation_id: SyncOperationId,
    scope: LocalStorageScope,
    payload: MycologyCultivationSyncPayload,
) -> Result<SyncOperation<MycologyCultivationSyncPayload>, MycologyCultivationSyncOperationError> {
    let bytes = payload.canonical_bytes().map_err(MycologyCultivationSyncOperationError::InvalidPayload)?;
    SyncOperation::new_versioned_from_canonical_bytes(
        operation_id, scope, payload, MYCOLOGY_CULTIVATION_PAYLOAD_KIND_V1,
        MYCOLOGY_CULTIVATION_PAYLOAD_SCHEMA_VERSION_V1,
        MYCOLOGY_CULTIVATION_CANONICALIZATION_V1, &bytes,
    ).map_err(MycologyCultivationSyncOperationError::InvalidMetadata)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_mycology::{CultureId, CultivationCycle, CultivationCycleId, CultivationEventId, MaterialReference};

    fn cycle() -> CultivationCycle {
        CultivationCycle::start(
            CultivationCycleId::parse("cycle-1").unwrap(),
            CultureId::parse("culture-1").unwrap(),
            MaterialReference::parse("substrate-1").unwrap(),
            CultivationEventId::parse("event-0").unwrap(),
            100,
        ).unwrap()
    }

    #[test]
    fn harvest_payload_has_stable_jcs_member_order_and_schema_version() {
        let mut cycle = cycle();
        cycle.begin_fruiting(CultivationEventId::parse("event-1").unwrap(), 110).unwrap();
        cycle.record_harvest(CultivationEventId::parse("event-2").unwrap(), 1, 1250.0, 120).unwrap();
        let payload = MycologyCultivationSyncPayload::new(cycle.id().clone(), cycle.events()[2].clone());
        let bytes = payload.canonical_bytes().unwrap();
        assert_eq!(String::from_utf8(bytes).unwrap(),
            r#"{"cycle_id":"cycle-1","event":{"event_id":"event-2","kind":{"flush_number":1,"fresh_weight_g":1250.0,"type":"harvest_recorded"},"occurred_at":120},"schema_version":1}"#);
    }

    #[test]
    fn payload_escapes_unicode_and_control_characters_deterministically() {
        let mut cycle = cycle();
        cycle.report_contamination(CultivationEventId::parse("event-1").unwrap(), "moisissure-é\n", 110).unwrap();
        let payload = MycologyCultivationSyncPayload::new(cycle.id().clone(), cycle.events()[1].clone());
        let encoded = payload.canonical_bytes().unwrap();
        assert!(String::from_utf8(encoded).unwrap().contains(r#""observation":"moisissure-é\n""#));
    }
}
