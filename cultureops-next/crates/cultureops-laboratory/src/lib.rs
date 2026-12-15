//! Laboratory-owned contracts for physical operations and numerical evidence.
//!
//! This crate may reference biological subjects, but it does not import or own
//! Mycology entities. Cross-domain resolution belongs to the application layer.

use cultureops_kernel::{VersionedReference, VersionedReferenceError};

/// Kind of biological subject to which a laboratory measurement is attached.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum MeasurementSubjectKind {
    Culture,
    Sample,
}

/// A laboratory-owned, opaque reference to a biological subject.
///
/// The laboratory can retain and compare this reference without depending on
/// Mycology's identity types or resolving biological existence itself.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct MeasurementSubject {
    kind: MeasurementSubjectKind,
    reference: VersionedReference,
}

/// Validation failures for a measurement subject reference.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeasurementSubjectError {
    InvalidIdentifier,
    InvalidVersion,
}

impl From<VersionedReferenceError> for MeasurementSubjectError {
    fn from(error: VersionedReferenceError) -> Self {
        match error {
            VersionedReferenceError::InvalidIdentifier => Self::InvalidIdentifier,
            VersionedReferenceError::InvalidVersion => Self::InvalidVersion,
        }
    }
}

impl MeasurementSubject {
    pub fn culture(reference: impl Into<String>) -> Result<Self, MeasurementSubjectError> {
        Self::new(MeasurementSubjectKind::Culture, reference)
    }

    pub fn sample(reference: impl Into<String>) -> Result<Self, MeasurementSubjectError> {
        Self::new(MeasurementSubjectKind::Sample, reference)
    }

    pub fn new(
        kind: MeasurementSubjectKind,
        reference: impl Into<String>,
    ) -> Result<Self, MeasurementSubjectError> {
        Self::from_versioned(kind, reference, VersionedReference::CURRENT_VERSION)
    }

    pub fn from_versioned(
        kind: MeasurementSubjectKind,
        reference: impl Into<String>,
        contract_version: u16,
    ) -> Result<Self, MeasurementSubjectError> {
        Ok(Self {
            kind,
            reference: VersionedReference::from_versioned(reference, contract_version)?,
        })
    }

    pub fn kind(&self) -> MeasurementSubjectKind {
        self.kind
    }

    pub fn reference(&self) -> &VersionedReference {
        &self.reference
    }
}

#[cfg(test)]
mod tests {
    use super::{MeasurementSubject, MeasurementSubjectKind};

    #[test]
    fn culture_subject_keeps_opaque_versioned_reference() {
        let subject = MeasurementSubject::culture("mycology:culture/abc").unwrap();
        assert_eq!(subject.kind(), MeasurementSubjectKind::Culture);
        assert_eq!(subject.reference().as_str(), "mycology:culture/abc");
        assert_eq!(subject.reference().contract_version(), 1);
    }

    #[test]
    fn sample_subject_is_distinct_from_culture_subject() {
        let culture = MeasurementSubject::culture("same-id").unwrap();
        let sample = MeasurementSubject::sample("same-id").unwrap();
        assert_ne!(culture.kind(), sample.kind());
        assert_ne!(culture, sample);
    }

    #[test]
    fn subject_rejects_blank_reference() {
        assert!(MeasurementSubject::culture("  ").is_err());
        assert!(MeasurementSubject::sample("").is_err());
    }

    #[test]
    fn subject_can_read_an_explicit_contract_version() {
        let subject =
            MeasurementSubject::from_versioned(MeasurementSubjectKind::Sample, "sample:v2", 2)
                .unwrap();
        assert_eq!(subject.reference().contract_version(), 2);
    }
}

#[cfg(test)]
mod measurement_record_tests {
    use super::*;

    fn record(id: &str, subject: MeasurementSubject, value: f64, at: i64) -> MeasurementRecord {
        MeasurementRecord::new(id, subject, "temperature", value, "Cel", at, None, None).unwrap()
    }

    #[test]
    fn measurement_rejects_blank_identity_and_codes() {
        assert_eq!(
            MeasurementRecord::new(
                "",
                MeasurementSubject::culture("c1").unwrap(),
                "temp",
                1.0,
                "Cel",
                1,
                None,
                None
            ),
            Err(MeasurementRecordError::InvalidIdentifier)
        );
        assert_eq!(
            MeasurementRecord::new(
                "m1",
                MeasurementSubject::culture("c1").unwrap(),
                " ",
                1.0,
                "Cel",
                1,
                None,
                None
            ),
            Err(MeasurementRecordError::InvalidVariableCode)
        );
        assert_eq!(
            MeasurementRecord::new(
                "m1",
                MeasurementSubject::culture("c1").unwrap(),
                "temp",
                1.0,
                " ",
                1,
                None,
                None
            ),
            Err(MeasurementRecordError::InvalidUnitCode)
        );
    }

    #[test]
    fn measurement_rejects_non_finite_values_and_blank_optional_codes() {
        assert_eq!(
            MeasurementRecord::new(
                "m1",
                MeasurementSubject::culture("c1").unwrap(),
                "temp",
                f64::NAN,
                "Cel",
                1,
                None,
                None
            ),
            Err(MeasurementRecordError::NonFiniteValue)
        );
        assert_eq!(
            MeasurementRecord::new(
                "m1",
                MeasurementSubject::culture("c1").unwrap(),
                "temp",
                1.0,
                "Cel",
                1,
                Some(" ".into()),
                None
            ),
            Err(MeasurementRecordError::InvalidMethodCode)
        );
        assert_eq!(
            MeasurementRecord::new(
                "m1",
                MeasurementSubject::culture("c1").unwrap(),
                "temp",
                1.0,
                "Cel",
                1,
                None,
                Some(" ".into())
            ),
            Err(MeasurementRecordError::InvalidInstrumentId)
        );
    }

    #[test]
    fn register_rejects_duplicate_measurement_ids() {
        let subject = MeasurementSubject::culture("c1").unwrap();
        let result = MeasurementRegister::new(vec![
            record("m1", subject.clone(), 20.0, 2),
            record("m1", subject, 21.0, 3),
        ]);
        assert_eq!(
            result,
            Err(MeasurementRegisterError::DuplicateMeasurementId)
        );
    }

    #[test]
    fn register_returns_subject_measurements_chronologically_and_stably() {
        let subject = MeasurementSubject::sample("s1").unwrap();
        let other = MeasurementSubject::culture("c1").unwrap();
        let register = MeasurementRegister::new(vec![
            record("m-late", subject.clone(), 22.0, 20),
            record("m-first", subject.clone(), 19.0, 10),
            record("m-second", subject.clone(), 20.0, 10),
            record("m-other", other, 25.0, 5),
        ])
        .unwrap();
        let ordered = register.for_subject(&subject);
        assert_eq!(
            ordered.iter().map(|item| item.id()).collect::<Vec<_>>(),
            vec!["m-first", "m-second", "m-late"]
        );
    }
}

/// Stable laboratory-owned identity for one numeric measurement.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MeasurementId(String);

impl MeasurementId {
    pub fn parse(value: impl Into<String>) -> Result<Self, MeasurementRecordError> {
        let value = value.into();
        if value.trim().is_empty() || value.chars().any(char::is_control) {
            return Err(MeasurementRecordError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Validation failures for a numeric laboratory measurement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeasurementRecordError {
    InvalidIdentifier,
    InvalidVariableCode,
    InvalidUnitCode,
    NonFiniteValue,
    InvalidMethodCode,
    InvalidInstrumentId,
}

/// Immutable numeric reading. Descriptive biological observations belong to Mycology.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasurementRecord {
    id: MeasurementId,
    subject: MeasurementSubject,
    variable_code: String,
    value: f64,
    unit_code: String,
    measured_at: i64,
    method_code: Option<String>,
    instrument_id: Option<String>,
}

impl MeasurementRecord {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        subject: MeasurementSubject,
        variable_code: impl Into<String>,
        value: f64,
        unit_code: impl Into<String>,
        measured_at: i64,
        method_code: Option<String>,
        instrument_id: Option<String>,
    ) -> Result<Self, MeasurementRecordError> {
        let id = MeasurementId::parse(id)?;
        let variable_code = variable_code.into();
        let unit_code = unit_code.into();
        if variable_code.trim().is_empty() || variable_code.chars().any(char::is_control) {
            return Err(MeasurementRecordError::InvalidVariableCode);
        }
        if unit_code.trim().is_empty() || unit_code.chars().any(char::is_control) {
            return Err(MeasurementRecordError::InvalidUnitCode);
        }
        if !value.is_finite() {
            return Err(MeasurementRecordError::NonFiniteValue);
        }
        if method_code
            .as_deref()
            .is_some_and(|code| code.trim().is_empty() || code.chars().any(char::is_control))
        {
            return Err(MeasurementRecordError::InvalidMethodCode);
        }
        if instrument_id
            .as_deref()
            .is_some_and(|id| id.trim().is_empty() || id.chars().any(char::is_control))
        {
            return Err(MeasurementRecordError::InvalidInstrumentId);
        }
        Ok(Self {
            id,
            subject,
            variable_code,
            value,
            unit_code,
            measured_at,
            method_code,
            instrument_id,
        })
    }

    pub fn id(&self) -> &str {
        self.id.as_str()
    }
    pub fn subject(&self) -> &MeasurementSubject {
        &self.subject
    }
    pub fn variable_code(&self) -> &str {
        &self.variable_code
    }
    pub fn value(&self) -> f64 {
        self.value
    }
    pub fn unit_code(&self) -> &str {
        &self.unit_code
    }
    pub fn measured_at(&self) -> i64 {
        self.measured_at
    }
    pub fn method_code(&self) -> Option<&str> {
        self.method_code.as_deref()
    }
    pub fn instrument_id(&self) -> Option<&str> {
        self.instrument_id.as_deref()
    }
}

/// Register validates laboratory-owned identity and returns stable chronological views.
/// It deliberately does not resolve the existence of biological subjects.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasurementRegister {
    measurements: Vec<MeasurementRecord>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeasurementRegisterError {
    DuplicateMeasurementId,
}

impl MeasurementRegister {
    pub fn new(measurements: Vec<MeasurementRecord>) -> Result<Self, MeasurementRegisterError> {
        let mut ids = std::collections::HashSet::with_capacity(measurements.len());
        for measurement in &measurements {
            if !ids.insert(measurement.id.clone()) {
                return Err(MeasurementRegisterError::DuplicateMeasurementId);
            }
        }
        Ok(Self { measurements })
    }

    pub fn measurements(&self) -> &[MeasurementRecord] {
        &self.measurements
    }

    /// Equal timestamps retain the original insertion order.
    pub fn for_subject(&self, subject: &MeasurementSubject) -> Vec<&MeasurementRecord> {
        let mut result = self
            .measurements
            .iter()
            .filter(|measurement| &measurement.subject == subject)
            .collect::<Vec<_>>();
        result.sort_by_key(|measurement| measurement.measured_at);
        result
    }
}

mod equipment;
pub use equipment::{
    Equipment, EquipmentId, EquipmentKind, EquipmentOperation, EquipmentOperationId,
    EquipmentOperationKind, EquipmentOperationRegister, EquipmentOperationRegisterError,
    EquipmentOperationalReport, EquipmentRegister, EquipmentRegisterError,
    EquipmentServiceSchedule, EquipmentServiceScheduleId, EquipmentServiceScheduleRegister,
    EquipmentServiceScheduleRegisterError,
};

mod execution;
pub use execution::{
    ProtocolExecutionError, ProtocolExecutionRegister, ProtocolStepExecutionId,
    ProtocolStepOutcome, ProtocolStepOutcomeAmendmentId, ProtocolStepStatus,
};

mod amendment;
pub use amendment::{
    ExperimentProgress, ProtocolAmendmentError, ProtocolStepOutcomeAmendment,
    ProtocolStepOutcomeAmendmentRegister,
};

mod experiment;
pub use experiment::{
    ExperimentError, ExperimentId, ExperimentRecord, ExperimentRegister, ExperimentalUnit,
    ExperimentalUnitId,
};

mod status;
pub use status::{
    ExperimentStatus, ExperimentStatusError, ExperimentStatusEvent, ExperimentStatusEventId,
    ExperimentStatusRegister,
};

mod protocol;
pub use protocol::{
    LaboratoryProtocolError, ProtocolDefinition, ProtocolId, ProtocolRegister, ProtocolStep,
};

mod production;
mod production_batch;
mod production_consumption;
pub use production_consumption::{
    ProductionConsumption, ProductionConsumptionError, ProductionConsumptionRegister,
};
mod production_input;
mod production_loss;
mod production_output;
pub use production::{
    ProductionOperation, ProductionOperationError, ProductionOperationEvent,
    ProductionOperationEventId, ProductionOperationId, ProductionOperationRegister,
    ProductionOperationStatus,
};
pub use production_batch::{
    ProductionBatchContext, ProductionBatchInputTrace, ProductionBatchOutputTrace,
    ProductionBatchReport, ProductionBatchReportError,
};
pub use production_input::{ProductionInputError, ProductionInputLink, ProductionInputRegister};
pub use production_loss::{
    ProductionLoss, ProductionLossError, ProductionLossId, ProductionLossRegister, ProductionYield,
    ProductionYieldError,
};
pub use production_output::{
    ProductionOutput, ProductionOutputError, ProductionOutputId, ProductionOutputRegister,
};

mod material;
mod material_lot;
mod stock;
mod stock_fulfillment;
pub use material_lot::{MaterialLot, MaterialLotId, MaterialLotRegister, MaterialLotRegisterError};
pub use stock_fulfillment::{
    StockConsumptionLink, StockFulfillmentError, StockFulfillmentLedger, StockFulfillmentRegister,
};

pub use material::{
    Material, MaterialCategory, MaterialId, MaterialRegister, MaterialRegisterError,
};
pub use stock::{
    StockAllocationError, StockAllocationEvent, StockAllocationEventId, StockAllocationEventKind,
    StockAllocationId, StockAllocationRegister, StockLedger, StockMovement, StockMovementError,
    StockMovementId, StockMovementKind, StockReservationError, StockReservationEvent,
    StockReservationEventId, StockReservationEventKind, StockReservationId,
    StockReservationRegister,
};


#[cfg(test)]
mod identifier_control_character_tests {
    use super::*;

    #[test]
    fn measurement_identifiers_and_codes_reject_control_characters() {
        assert_eq!(
            MeasurementId::parse("measurement\\nforged"),
            Err(MeasurementRecordError::InvalidIdentifier)
        );
        let subject = MeasurementSubject::culture("culture-1").unwrap();
        assert_eq!(
            MeasurementRecord::new(
                "measurement-1",
                subject.clone(),
                "temperature\\rforged",
                20.0,
                "Cel",
                1,
                None,
                None
            ),
            Err(MeasurementRecordError::InvalidVariableCode)
        );
        assert_eq!(
            MeasurementRecord::new(
                "measurement-1",
                subject,
                "temperature",
                20.0,
                "C\\u{0000}el",
                1,
                None,
                None
            ),
            Err(MeasurementRecordError::InvalidUnitCode)
        );
    }
}
