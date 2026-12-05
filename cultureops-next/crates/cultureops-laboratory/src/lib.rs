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
        MeasurementRecord::new(
            id,
            subject,
            "temperature",
            value,
            "Cel",
            at,
            None,
            None,
        )
        .unwrap()
    }

    #[test]
    fn measurement_rejects_blank_identity_and_codes() {
        assert_eq!(
            MeasurementRecord::new("", MeasurementSubject::culture("c1").unwrap(), "temp", 1.0, "Cel", 1, None, None),
            Err(MeasurementRecordError::InvalidIdentifier)
        );
        assert_eq!(
            MeasurementRecord::new("m1", MeasurementSubject::culture("c1").unwrap(), " ", 1.0, "Cel", 1, None, None),
            Err(MeasurementRecordError::InvalidVariableCode)
        );
        assert_eq!(
            MeasurementRecord::new("m1", MeasurementSubject::culture("c1").unwrap(), "temp", 1.0, " ", 1, None, None),
            Err(MeasurementRecordError::InvalidUnitCode)
        );
    }

    #[test]
    fn measurement_rejects_non_finite_values_and_blank_optional_codes() {
        assert_eq!(
            MeasurementRecord::new("m1", MeasurementSubject::culture("c1").unwrap(), "temp", f64::NAN, "Cel", 1, None, None),
            Err(MeasurementRecordError::NonFiniteValue)
        );
        assert_eq!(
            MeasurementRecord::new("m1", MeasurementSubject::culture("c1").unwrap(), "temp", 1.0, "Cel", 1, Some(" ".into()), None),
            Err(MeasurementRecordError::InvalidMethodCode)
        );
        assert_eq!(
            MeasurementRecord::new("m1", MeasurementSubject::culture("c1").unwrap(), "temp", 1.0, "Cel", 1, None, Some(" ".into())),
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
        assert_eq!(result, Err(MeasurementRegisterError::DuplicateMeasurementId));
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
        ]).unwrap();
        let ordered = register.for_subject(&subject);
        assert_eq!(
            ordered.iter().map(|item| item.id()).collect::<Vec<_>>(),
            vec!["m-first", "m-second", "m-late"]
        );
    }
}
