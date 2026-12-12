//! Opaque associations between bounded contexts.
//!
//! These contracts describe relationships without importing domain models or
//! resolving identifiers. Resolution and authorization remain application
//! responsibilities; each referenced entity remains owned by its domain.

use std::collections::HashSet;

use cultureops_kernel::{VersionedReference, VersionedReferenceError};

/// Kind of entity named by an application-level cross-domain reference.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ApplicationReferenceKind {
    MycologyCulture,
    MycologySample,
    MycologyBiologicalEvent,
    MycologyObservation,
    LaboratoryExperiment,
    LaboratoryExperimentalUnit,
    LaboratoryProtocolStepOutcome,
    LaboratoryMeasurement,
    LaboratoryMaterialLot,
}

/// Opaque, versioned reference to an entity owned by a bounded context.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ApplicationReference {
    kind: ApplicationReferenceKind,
    reference: VersionedReference,
}

/// Errors raised while constructing an application reference.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ApplicationReferenceError {
    InvalidIdentifier,
    InvalidVersion,
}

impl From<VersionedReferenceError> for ApplicationReferenceError {
    fn from(error: VersionedReferenceError) -> Self {
        match error {
            VersionedReferenceError::InvalidIdentifier => Self::InvalidIdentifier,
            VersionedReferenceError::InvalidVersion => Self::InvalidVersion,
        }
    }
}

impl ApplicationReference {
    pub fn new(
        kind: ApplicationReferenceKind,
        value: impl Into<String>,
    ) -> Result<Self, ApplicationReferenceError> {
        Ok(Self {
            kind,
            reference: VersionedReference::new(value)?,
        })
    }

    pub fn from_versioned(
        kind: ApplicationReferenceKind,
        value: impl Into<String>,
        version: u16,
    ) -> Result<Self, ApplicationReferenceError> {
        Ok(Self {
            kind,
            reference: VersionedReference::from_versioned(value, version)?,
        })
    }

    pub fn kind(&self) -> ApplicationReferenceKind {
        self.kind
    }

    pub fn reference(&self) -> &VersionedReference {
        &self.reference
    }
}

/// Cross-domain relationship represented by an opaque pair of references.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum CrossDomainRelation {
    ProtocolOutcomeEvidence,
    ExperimentUnitEvidence,
    ExperimentUnitOrigin,
    ObservationOfBiologicalEvent,
    MeasurementOfBiologicalEvent,
    EventSampleOrigin,
    CultureMaterialLot,
}

/// Validation errors for cross-domain links.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CrossDomainLinkError {
    InvalidReferenceKinds,
    MissingOrInvalidContext,
    UnexpectedContext,
    DuplicateLink,
}

/// A typed relationship with optional owning context, expressed only through opaque references.
///
/// Context is required for unit-to-evidence and unit-to-origin links so the
/// application can preserve experiment scope without coupling domains.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct CrossDomainLink {
    relation: CrossDomainRelation,
    source: ApplicationReference,
    target: ApplicationReference,
    context: Option<ApplicationReference>,
}

impl CrossDomainLink {
    pub fn new(
        relation: CrossDomainRelation,
        source: ApplicationReference,
        target: ApplicationReference,
        context: Option<ApplicationReference>,
    ) -> Result<Self, CrossDomainLinkError> {
        let context_required = matches!(
            relation,
            CrossDomainRelation::ExperimentUnitEvidence | CrossDomainRelation::ExperimentUnitOrigin
        );
        let context_valid = if context_required {
            context
                .as_ref()
                .is_some_and(|value| value.kind == ApplicationReferenceKind::LaboratoryExperiment)
        } else {
            context.is_none()
        };

        let references_valid = match relation {
            CrossDomainRelation::ProtocolOutcomeEvidence => {
                source.kind == ApplicationReferenceKind::LaboratoryProtocolStepOutcome
                    && matches!(
                        target.kind,
                        ApplicationReferenceKind::MycologyObservation
                            | ApplicationReferenceKind::LaboratoryMeasurement
                    )
            }
            CrossDomainRelation::ExperimentUnitEvidence => {
                source.kind == ApplicationReferenceKind::LaboratoryExperimentalUnit
                    && matches!(
                        target.kind,
                        ApplicationReferenceKind::MycologyObservation
                            | ApplicationReferenceKind::LaboratoryMeasurement
                    )
            }
            CrossDomainRelation::ExperimentUnitOrigin => {
                source.kind == ApplicationReferenceKind::LaboratoryExperimentalUnit
                    && target.kind == ApplicationReferenceKind::MycologyBiologicalEvent
            }
            CrossDomainRelation::ObservationOfBiologicalEvent => {
                source.kind == ApplicationReferenceKind::MycologyObservation
                    && target.kind == ApplicationReferenceKind::MycologyBiologicalEvent
            }
            CrossDomainRelation::MeasurementOfBiologicalEvent => {
                source.kind == ApplicationReferenceKind::LaboratoryMeasurement
                    && target.kind == ApplicationReferenceKind::MycologyBiologicalEvent
            }
            CrossDomainRelation::EventSampleOrigin => {
                source.kind == ApplicationReferenceKind::MycologyBiologicalEvent
                    && target.kind == ApplicationReferenceKind::MycologySample
            }
            CrossDomainRelation::CultureMaterialLot => {
                source.kind == ApplicationReferenceKind::MycologyCulture
                    && target.kind == ApplicationReferenceKind::LaboratoryMaterialLot
            }
        };

        if !context_valid {
            return Err(if context_required {
                CrossDomainLinkError::MissingOrInvalidContext
            } else {
                CrossDomainLinkError::UnexpectedContext
            });
        }
        if !references_valid {
            return Err(CrossDomainLinkError::InvalidReferenceKinds);
        }

        Ok(Self {
            relation,
            source,
            target,
            context,
        })
    }

    pub fn relation(&self) -> CrossDomainRelation {
        self.relation
    }

    pub fn source(&self) -> &ApplicationReference {
        &self.source
    }

    pub fn target(&self) -> &ApplicationReference {
        &self.target
    }

    pub fn context(&self) -> Option<&ApplicationReference> {
        self.context.as_ref()
    }
}

/// In-memory validated collection of unique application-level associations.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CrossDomainLinkRegister {
    links: Vec<CrossDomainLink>,
}

impl CrossDomainLinkRegister {
    pub fn new(links: Vec<CrossDomainLink>) -> Result<Self, CrossDomainLinkError> {
        let mut unique = HashSet::with_capacity(links.len());
        for link in &links {
            if !unique.insert(link) {
                return Err(CrossDomainLinkError::DuplicateLink);
            }
        }
        Ok(Self { links })
    }

    pub fn links(&self) -> &[CrossDomainLink] {
        &self.links
    }

    pub fn for_source(&self, source: &ApplicationReference) -> Vec<&CrossDomainLink> {
        self.links
            .iter()
            .filter(|link| &link.source == source)
            .collect()
    }

    pub fn for_target(&self, target: &ApplicationReference) -> Vec<&CrossDomainLink> {
        self.links
            .iter()
            .filter(|link| &link.target == target)
            .collect()
    }

    pub fn for_context(&self, context: &ApplicationReference) -> Vec<&CrossDomainLink> {
        self.links
            .iter()
            .filter(|link| link.context.as_ref() == Some(context))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(kind: ApplicationReferenceKind, id: &str) -> ApplicationReference {
        ApplicationReference::new(kind, id).unwrap()
    }

    #[test]
    fn protocol_outcome_can_reference_observation_or_measurement_evidence() {
        let outcome = reference(
            ApplicationReferenceKind::LaboratoryProtocolStepOutcome,
            "outcome:1",
        );
        let observation = reference(
            ApplicationReferenceKind::MycologyObservation,
            "observation:1",
        );
        let measurement = reference(
            ApplicationReferenceKind::LaboratoryMeasurement,
            "measurement:1",
        );

        let observation_link = CrossDomainLink::new(
            CrossDomainRelation::ProtocolOutcomeEvidence,
            outcome.clone(),
            observation.clone(),
            None,
        )
        .unwrap();
        let measurement_link = CrossDomainLink::new(
            CrossDomainRelation::ProtocolOutcomeEvidence,
            outcome,
            measurement.clone(),
            None,
        )
        .unwrap();

        assert_eq!(observation_link.target(), &observation);
        assert_eq!(measurement_link.target(), &measurement);
    }

    #[test]
    fn experiment_unit_evidence_requires_its_experiment_context() {
        let unit = reference(
            ApplicationReferenceKind::LaboratoryExperimentalUnit,
            "unit:1",
        );
        let experiment = reference(
            ApplicationReferenceKind::LaboratoryExperiment,
            "experiment:1",
        );
        let observation = reference(
            ApplicationReferenceKind::MycologyObservation,
            "observation:1",
        );

        let link = CrossDomainLink::new(
            CrossDomainRelation::ExperimentUnitEvidence,
            unit.clone(),
            observation.clone(),
            Some(experiment.clone()),
        )
        .unwrap();

        assert_eq!(link.context(), Some(&experiment));
        assert_eq!(
            CrossDomainLink::new(
                CrossDomainRelation::ExperimentUnitEvidence,
                unit,
                observation,
                None,
            ),
            Err(CrossDomainLinkError::MissingOrInvalidContext)
        );
    }

    #[test]
    fn event_evidence_links_keep_observation_and_measurement_domains_separate() {
        let observation = reference(
            ApplicationReferenceKind::MycologyObservation,
            "observation:1",
        );
        let event = reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event:1");
        let measurement = reference(
            ApplicationReferenceKind::LaboratoryMeasurement,
            "measurement:1",
        );

        assert!(CrossDomainLink::new(
            CrossDomainRelation::ObservationOfBiologicalEvent,
            observation,
            event.clone(),
            None,
        )
        .is_ok());
        assert!(CrossDomainLink::new(
            CrossDomainRelation::MeasurementOfBiologicalEvent,
            measurement,
            event,
            None,
        )
        .is_ok());
    }

    #[test]
    fn cross_domain_link_rejects_wrong_reference_kinds_and_unexpected_context() {
        let experiment = reference(
            ApplicationReferenceKind::LaboratoryExperiment,
            "experiment:1",
        );
        let event = reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event:1");
        let observation = reference(
            ApplicationReferenceKind::MycologyObservation,
            "observation:1",
        );

        assert_eq!(
            CrossDomainLink::new(
                CrossDomainRelation::ExperimentUnitOrigin,
                observation.clone(),
                event,
                Some(experiment.clone()),
            ),
            Err(CrossDomainLinkError::InvalidReferenceKinds)
        );
        assert_eq!(
            CrossDomainLink::new(
                CrossDomainRelation::ObservationOfBiologicalEvent,
                observation,
                reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event:2"),
                Some(experiment),
            ),
            Err(CrossDomainLinkError::UnexpectedContext)
        );
    }

    #[test]
    fn link_register_rejects_duplicate_associations_and_preserves_opaque_refs() {
        let outcome = reference(
            ApplicationReferenceKind::LaboratoryProtocolStepOutcome,
            "opaque|outcome",
        );
        let evidence = reference(
            ApplicationReferenceKind::MycologyObservation,
            "opaque|observation",
        );
        let link = CrossDomainLink::new(
            CrossDomainRelation::ProtocolOutcomeEvidence,
            outcome,
            evidence,
            None,
        )
        .unwrap();
        let register = CrossDomainLinkRegister::new(vec![link.clone()]).unwrap();

        assert_eq!(register.links(), std::slice::from_ref(&link));
        assert_eq!(
            CrossDomainLinkRegister::new(vec![link.clone(), link]),
            Err(CrossDomainLinkError::DuplicateLink)
        );
    }

    #[test]
    fn event_can_be_linked_to_a_sample_through_an_opaque_application_relation() {
        let event = reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event:1");
        let sample = reference(ApplicationReferenceKind::MycologySample, "sample:1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::EventSampleOrigin,
            event.clone(),
            sample.clone(),
            None,
        )
        .unwrap();

        assert_eq!(link.relation(), CrossDomainRelation::EventSampleOrigin);
        assert_eq!(link.source(), &event);
        assert_eq!(link.target(), &sample);
        assert_eq!(link.context(), None);
    }

    #[test]
    fn application_reference_preserves_opaque_versioned_identifier() {
        let reference = ApplicationReference::from_versioned(
            ApplicationReferenceKind::MycologyCulture,
            "opaque|culture:42",
            3,
        )
        .unwrap();

        assert_eq!(reference.kind(), ApplicationReferenceKind::MycologyCulture);
        assert_eq!(reference.reference().as_str(), "opaque|culture:42");
        assert_eq!(reference.reference().contract_version(), 3);
    }

    #[test]
    fn application_reference_rejects_blank_ids_and_zero_versions() {
        assert_eq!(
            ApplicationReference::new(ApplicationReferenceKind::MycologySample, " "),
            Err(ApplicationReferenceError::InvalidIdentifier)
        );
        assert_eq!(
            ApplicationReference::from_versioned(
                ApplicationReferenceKind::MycologySample,
                "sample:1",
                0,
            ),
            Err(ApplicationReferenceError::InvalidVersion)
        );
    }
}
