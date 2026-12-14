//! Relationship-level validation using opaque references resolved by their owners.
//!
//! The application layer compares normalized biological subjects and experiment
//! scopes. Concrete resolvers remain adapters over the owning domain contexts.

use cultureops_kernel::VersionedReference;

use crate::{
    ApplicationReference, ApplicationReferenceKind, CrossDomainLink,
    CrossDomainLinkValidationError, CrossDomainLinkValidator, CrossDomainRelation,
};

/// Exact biological subject represented by an observation, measurement or experimental unit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResolvedBiologicalTarget {
    Culture(VersionedReference),
    Sample(VersionedReference),
}

/// Normalized information returned by a resolver for an opaque application reference.
///
/// Biological sample references are normalized to their owning culture by the
/// resolver. Laboratory measurements and observations are normalized in the
/// same way, allowing Application to compare biological identity without
/// importing either domain's model types.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResolvedApplicationReference {
    BiologicalCulture {
        reference: VersionedReference,
    },
    BiologicalCultureWithMaterial {
        reference: VersionedReference,
        material: VersionedReference,
    },
    LaboratoryMaterialLot {
        material: VersionedReference,
    },
    BiologicalSample {
        reference: VersionedReference,
        culture: VersionedReference,
    },
    BiologicalObservation {
        target: ResolvedBiologicalTarget,
        culture: VersionedReference,
    },
    BiologicalEvent {
        culture: VersionedReference,
    },
    LaboratoryMeasurement {
        target: ResolvedBiologicalTarget,
        culture: VersionedReference,
    },
    LaboratoryExperiment,
    LaboratoryExperimentalUnit {
        experiment: VersionedReference,
        target: ResolvedBiologicalTarget,
        culture: VersionedReference,
    },
    LaboratoryProtocolStepOutcome {
        experiment: VersionedReference,
        target: ResolvedBiologicalTarget,
        culture: VersionedReference,
    },
}

/// Resolves an opaque reference through the bounded context that owns it.
pub trait CrossDomainReferenceResolver {
    fn resolve(
        &self,
        reference: &ApplicationReference,
    ) -> Result<ResolvedApplicationReference, CrossDomainLinkValidationError>;
}

/// Checks relationship invariants after all participating references are resolved.
///
/// The resolver is responsible for existence, authorization and normalization.
/// This function is responsible for comparing the normalized identities and
/// experiment scope. It never infers identity from matching display labels.
pub fn validate_cross_domain_link_relationship<R: CrossDomainReferenceResolver + ?Sized>(
    resolver: &R,
    link: &CrossDomainLink,
) -> Result<(), CrossDomainLinkValidationError> {
    let source = resolve_typed_reference(resolver, link.source()).map_err(|error| {
        if error == CrossDomainLinkValidationError::ReferenceNotFound {
            CrossDomainLinkValidationError::SourceNotFound
        } else {
            error
        }
    })?;
    let target = resolve_typed_reference(resolver, link.target()).map_err(|error| {
        if error == CrossDomainLinkValidationError::ReferenceNotFound {
            CrossDomainLinkValidationError::TargetNotFound
        } else {
            error
        }
    })?;

    match link.relation() {
        CrossDomainRelation::ObservationOfBiologicalEvent => match (&source, &target) {
            (
                ResolvedApplicationReference::BiologicalObservation {
                    culture: observation_culture,
                    ..
                },
                ResolvedApplicationReference::BiologicalEvent {
                    culture: event_culture,
                },
            ) if observation_culture == event_culture => Ok(()),
            _ => Err(CrossDomainLinkValidationError::RelationshipMismatch),
        },
        CrossDomainRelation::MeasurementOfBiologicalEvent => match (&source, &target) {
            (
                ResolvedApplicationReference::LaboratoryMeasurement {
                    culture: measurement_culture,
                    ..
                },
                ResolvedApplicationReference::BiologicalEvent {
                    culture: event_culture,
                },
            ) if measurement_culture == event_culture => Ok(()),
            _ => Err(CrossDomainLinkValidationError::RelationshipMismatch),
        },
        CrossDomainRelation::CultureMaterialLot => match (&source, &target) {
            (
                ResolvedApplicationReference::BiologicalCultureWithMaterial {
                    material: culture_material,
                    ..
                },
                ResolvedApplicationReference::LaboratoryMaterialLot {
                    material: lot_material,
                },
            ) if culture_material.as_str() == lot_material.as_str() => Ok(()),
            _ => Err(CrossDomainLinkValidationError::RelationshipMismatch),
        },
        CrossDomainRelation::EventSampleOrigin => match (&source, &target) {
            (
                ResolvedApplicationReference::BiologicalEvent {
                    culture: event_culture,
                },
                ResolvedApplicationReference::BiologicalSample {
                    culture: sample_culture,
                    ..
                },
            ) if event_culture == sample_culture => Ok(()),
            _ => Err(CrossDomainLinkValidationError::RelationshipMismatch),
        },
        CrossDomainRelation::ProtocolOutcomeEvidence => {
            let outcome_target = match &source {
                ResolvedApplicationReference::LaboratoryProtocolStepOutcome { target, .. } => {
                    target
                }
                _ => return Err(CrossDomainLinkValidationError::RelationshipMismatch),
            };
            let evidence_target = target_of_evidence(&target)
                .ok_or(CrossDomainLinkValidationError::RelationshipMismatch)?;
            if biological_target_identity_matches(outcome_target, evidence_target) {
                Ok(())
            } else {
                Err(CrossDomainLinkValidationError::RelationshipMismatch)
            }
        }
        CrossDomainRelation::ExperimentUnitEvidence => {
            let unit = match &source {
                ResolvedApplicationReference::LaboratoryExperimentalUnit { experiment, .. } => {
                    experiment
                }
                _ => return Err(CrossDomainLinkValidationError::RelationshipMismatch),
            };
            let context = link
                .context()
                .ok_or(CrossDomainLinkValidationError::ContextNotFound)?;
            let resolved_context = match resolve_typed_reference(resolver, context) {
                Ok(resolved) => resolved,
                Err(
                    CrossDomainLinkValidationError::SourceNotFound
                    | CrossDomainLinkValidationError::TargetNotFound
                    | CrossDomainLinkValidationError::ReferenceNotFound,
                ) => return Err(CrossDomainLinkValidationError::ContextNotFound),
                Err(error) => return Err(error),
            };
            if !matches!(
                resolved_context,
                ResolvedApplicationReference::LaboratoryExperiment
            ) || unit != context.reference()
            {
                return Err(CrossDomainLinkValidationError::RelationshipMismatch);
            }
            let unit_target = match &source {
                ResolvedApplicationReference::LaboratoryExperimentalUnit { target, .. } => target,
                _ => return Err(CrossDomainLinkValidationError::RelationshipMismatch),
            };
            let evidence_target = target_of_evidence(&target)
                .ok_or(CrossDomainLinkValidationError::RelationshipMismatch)?;
            if biological_target_identity_matches(unit_target, evidence_target) {
                Ok(())
            } else {
                Err(CrossDomainLinkValidationError::RelationshipMismatch)
            }
        }
        CrossDomainRelation::ExperimentUnitOrigin => {
            let unit = match &source {
                ResolvedApplicationReference::LaboratoryExperimentalUnit {
                    experiment,
                    culture,
                    ..
                } => (experiment, culture),
                _ => return Err(CrossDomainLinkValidationError::RelationshipMismatch),
            };
            let context = link
                .context()
                .ok_or(CrossDomainLinkValidationError::ContextNotFound)?;
            let resolved_context = match resolve_typed_reference(resolver, context) {
                Ok(resolved) => resolved,
                Err(
                    CrossDomainLinkValidationError::SourceNotFound
                    | CrossDomainLinkValidationError::TargetNotFound
                    | CrossDomainLinkValidationError::ReferenceNotFound,
                ) => return Err(CrossDomainLinkValidationError::ContextNotFound),
                Err(error) => return Err(error),
            };
            if !matches!(
                resolved_context,
                ResolvedApplicationReference::LaboratoryExperiment
            ) || unit.0 != context.reference()
            {
                return Err(CrossDomainLinkValidationError::RelationshipMismatch);
            }
            match &target {
                ResolvedApplicationReference::BiologicalEvent { culture } if unit.1 == culture => {
                    Ok(())
                }
                _ => Err(CrossDomainLinkValidationError::RelationshipMismatch),
            }
        }
    }
}

fn resolve_typed_reference<R: CrossDomainReferenceResolver + ?Sized>(
    resolver: &R,
    reference: &ApplicationReference,
) -> Result<ResolvedApplicationReference, CrossDomainLinkValidationError> {
    let resolved = resolver.resolve(reference)?;
    let matches_kind = matches!(
        (reference.kind(), &resolved),
        (
            ApplicationReferenceKind::MycologyCulture,
            ResolvedApplicationReference::BiologicalCulture { .. }
                | ResolvedApplicationReference::BiologicalCultureWithMaterial { .. }
        ) | (
            ApplicationReferenceKind::MycologySample,
            ResolvedApplicationReference::BiologicalSample { .. }
        ) | (
            ApplicationReferenceKind::MycologyBiologicalEvent,
            ResolvedApplicationReference::BiologicalEvent { .. }
        ) | (
            ApplicationReferenceKind::MycologyObservation,
            ResolvedApplicationReference::BiologicalObservation { .. }
        ) | (
            ApplicationReferenceKind::LaboratoryExperiment,
            ResolvedApplicationReference::LaboratoryExperiment
        ) | (
            ApplicationReferenceKind::LaboratoryExperimentalUnit,
            ResolvedApplicationReference::LaboratoryExperimentalUnit { .. }
        ) | (
            ApplicationReferenceKind::LaboratoryProtocolStepOutcome,
            ResolvedApplicationReference::LaboratoryProtocolStepOutcome { .. }
        ) | (
            ApplicationReferenceKind::LaboratoryMeasurement,
            ResolvedApplicationReference::LaboratoryMeasurement { .. }
        ) | (
            ApplicationReferenceKind::LaboratoryMaterialLot,
            ResolvedApplicationReference::LaboratoryMaterialLot { .. }
        )
    );
    if matches_kind {
        Ok(resolved)
    } else {
        Err(CrossDomainLinkValidationError::RelationshipMismatch)
    }
}

fn biological_target_identity_matches(
    left: &ResolvedBiologicalTarget,
    right: &ResolvedBiologicalTarget,
) -> bool {
    match (left, right) {
        (ResolvedBiologicalTarget::Culture(left), ResolvedBiologicalTarget::Culture(right))
        | (ResolvedBiologicalTarget::Sample(left), ResolvedBiologicalTarget::Sample(right)) => {
            left.as_str() == right.as_str()
        }
        _ => false,
    }
}

fn target_of_evidence(
    reference: &ResolvedApplicationReference,
) -> Option<&ResolvedBiologicalTarget> {
    match reference {
        ResolvedApplicationReference::BiologicalObservation { target, .. }
        | ResolvedApplicationReference::LaboratoryMeasurement { target, .. } => Some(target),
        _ => None,
    }
}

/// Adapter that exposes normalized relationship validation through the general
/// application link-validator port.
pub struct ResolvedCrossDomainLinkValidator<R> {
    resolver: R,
}

impl<R> ResolvedCrossDomainLinkValidator<R> {
    pub fn new(resolver: R) -> Self {
        Self { resolver }
    }

    pub fn resolver(&self) -> &R {
        &self.resolver
    }
}

impl<R: CrossDomainReferenceResolver> CrossDomainLinkValidator
    for ResolvedCrossDomainLinkValidator<R>
{
    fn validate(&self, link: &CrossDomainLink) -> Result<(), CrossDomainLinkValidationError> {
        validate_cross_domain_link_relationship(&self.resolver, link)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ApplicationReferenceKind, CrossDomainLink};
    use std::collections::HashMap;

    #[derive(Default)]
    struct FakeResolver {
        resolved: HashMap<ApplicationReference, ResolvedApplicationReference>,
        failures: HashMap<ApplicationReference, CrossDomainLinkValidationError>,
    }

    impl CrossDomainReferenceResolver for FakeResolver {
        fn resolve(
            &self,
            reference: &ApplicationReference,
        ) -> Result<ResolvedApplicationReference, CrossDomainLinkValidationError> {
            if let Some(error) = self.failures.get(reference) {
                return Err(*error);
            }
            self.resolved
                .get(reference)
                .cloned()
                .ok_or(CrossDomainLinkValidationError::TargetNotFound)
        }
    }

    fn reference(kind: ApplicationReferenceKind, id: &str) -> ApplicationReference {
        ApplicationReference::new(kind, id).unwrap()
    }

    fn versioned(id: &str) -> VersionedReference {
        VersionedReference::new(id).unwrap()
    }

    fn resolver(
        entries: Vec<(ApplicationReference, ResolvedApplicationReference)>,
    ) -> FakeResolver {
        FakeResolver {
            resolved: entries.into_iter().collect(),
            failures: HashMap::new(),
        }
    }

    #[test]
    fn typed_resolution_rejects_a_result_from_another_reference_kind() {
        let reference = reference(ApplicationReferenceKind::MycologyCulture, "culture-1");
        let resolver = resolver(vec![(
            reference.clone(),
            ResolvedApplicationReference::BiologicalEvent {
                culture: versioned("culture-1"),
            },
        )]);

        assert_eq!(
            resolve_typed_reference(&resolver, &reference),
            Err(CrossDomainLinkValidationError::RelationshipMismatch)
        );
    }

    #[test]
    fn typed_resolution_accepts_a_matching_biological_culture() {
        let reference = reference(ApplicationReferenceKind::MycologyCulture, "culture-1");
        let resolver = resolver(vec![(
            reference.clone(),
            ResolvedApplicationReference::BiologicalCulture {
                reference: versioned("culture-1"),
            },
        )]);

        assert_eq!(
            resolve_typed_reference(&resolver, &reference),
            Ok(ResolvedApplicationReference::BiologicalCulture {
                reference: versioned("culture-1"),
            })
        );
    }

    #[test]
    fn typed_resolution_accepts_all_eight_owned_reference_kinds() {
        let cases = vec![
            (
                ApplicationReferenceKind::MycologyCulture,
                "culture-1",
                ResolvedApplicationReference::BiologicalCulture {
                    reference: versioned("culture-1"),
                },
            ),
            (
                ApplicationReferenceKind::MycologySample,
                "sample-1",
                ResolvedApplicationReference::BiologicalSample {
                    reference: versioned("sample-1"),
                    culture: versioned("culture-1"),
                },
            ),
            (
                ApplicationReferenceKind::MycologyBiologicalEvent,
                "event-1",
                ResolvedApplicationReference::BiologicalEvent {
                    culture: versioned("culture-1"),
                },
            ),
            (
                ApplicationReferenceKind::MycologyObservation,
                "observation-1",
                ResolvedApplicationReference::BiologicalObservation {
                    target: ResolvedBiologicalTarget::Sample(versioned("sample-1")),
                    culture: versioned("culture-1"),
                },
            ),
            (
                ApplicationReferenceKind::LaboratoryExperiment,
                "experiment-1",
                ResolvedApplicationReference::LaboratoryExperiment,
            ),
            (
                ApplicationReferenceKind::LaboratoryExperimentalUnit,
                "unit-1",
                ResolvedApplicationReference::LaboratoryExperimentalUnit {
                    experiment: versioned("experiment-1"),
                    target: ResolvedBiologicalTarget::Sample(versioned("sample-1")),
                    culture: versioned("culture-1"),
                },
            ),
            (
                ApplicationReferenceKind::LaboratoryProtocolStepOutcome,
                "outcome-1",
                ResolvedApplicationReference::LaboratoryProtocolStepOutcome {
                    experiment: versioned("experiment-1"),
                    target: ResolvedBiologicalTarget::Sample(versioned("sample-1")),
                    culture: versioned("culture-1"),
                },
            ),
            (
                ApplicationReferenceKind::LaboratoryMeasurement,
                "measurement-1",
                ResolvedApplicationReference::LaboratoryMeasurement {
                    target: ResolvedBiologicalTarget::Sample(versioned("sample-1")),
                    culture: versioned("culture-1"),
                },
            ),
        ];

        for (kind, id, expected) in cases {
            let reference = reference(kind, id);
            let resolver = resolver(vec![(reference.clone(), expected.clone())]);

            assert_eq!(
                resolve_typed_reference(&resolver, &reference),
                Ok(expected),
                "reference kind {kind:?} must resolve to its matching owned type"
            );
        }
    }

    #[test]
    fn experiment_context_resolution_preserves_authorization_and_availability_failures() {
        let unit = reference(
            ApplicationReferenceKind::LaboratoryExperimentalUnit,
            "unit-1",
        );
        let experiment = reference(
            ApplicationReferenceKind::LaboratoryExperiment,
            "experiment-1",
        );
        let observation = reference(ApplicationReferenceKind::MycologyObservation, "obs-1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::ExperimentUnitEvidence,
            unit.clone(),
            observation.clone(),
            Some(experiment.clone()),
        )
        .unwrap();

        for error in [
            CrossDomainLinkValidationError::Unauthorized,
            CrossDomainLinkValidationError::Unavailable,
        ] {
            let mut resolver = resolver(vec![
                (
                    unit.clone(),
                    ResolvedApplicationReference::LaboratoryExperimentalUnit {
                        experiment: versioned("experiment-1"),
                        culture: versioned("culture-1"),
                        target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                    },
                ),
                (
                    observation.clone(),
                    ResolvedApplicationReference::BiologicalObservation {
                        culture: versioned("culture-1"),
                        target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                    },
                ),
            ]);
            resolver.failures.insert(experiment.clone(), error);

            assert_eq!(
                validate_cross_domain_link_relationship(&resolver, &link),
                Err(error)
            );
        }
    }

    #[test]
    fn missing_experiment_context_is_reported_as_context_not_found() {
        let unit = reference(
            ApplicationReferenceKind::LaboratoryExperimentalUnit,
            "unit-1",
        );
        let experiment = reference(
            ApplicationReferenceKind::LaboratoryExperiment,
            "experiment-missing",
        );
        let observation = reference(ApplicationReferenceKind::MycologyObservation, "obs-1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::ExperimentUnitEvidence,
            unit.clone(),
            observation.clone(),
            Some(experiment),
        )
        .unwrap();
        let resolver = resolver(vec![
            (
                unit,
                ResolvedApplicationReference::LaboratoryExperimentalUnit {
                    experiment: versioned("experiment-1"),
                    culture: versioned("culture-1"),
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                },
            ),
            (
                observation,
                ResolvedApplicationReference::BiologicalObservation {
                    culture: versioned("culture-1"),
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                },
            ),
        ]);

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Err(CrossDomainLinkValidationError::ContextNotFound)
        );
    }

    #[test]
    fn observation_event_link_requires_the_same_biological_culture() {
        let observation = reference(ApplicationReferenceKind::MycologyObservation, "obs-1");
        let event = reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event-1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::ObservationOfBiologicalEvent,
            observation.clone(),
            event.clone(),
            None,
        )
        .unwrap();
        let resolver = resolver(vec![
            (
                observation,
                ResolvedApplicationReference::BiologicalObservation {
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                    culture: versioned("culture-1"),
                },
            ),
            (
                event,
                ResolvedApplicationReference::BiologicalEvent {
                    culture: versioned("culture-1"),
                },
            ),
        ]);

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Ok(())
        );
    }

    #[test]
    fn observation_event_link_rejects_a_different_biological_culture() {
        let observation = reference(ApplicationReferenceKind::MycologyObservation, "obs-1");
        let event = reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event-1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::ObservationOfBiologicalEvent,
            observation.clone(),
            event.clone(),
            None,
        )
        .unwrap();
        let resolver = resolver(vec![
            (
                observation,
                ResolvedApplicationReference::BiologicalObservation {
                    culture: versioned("culture-1"),
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                },
            ),
            (
                event,
                ResolvedApplicationReference::BiologicalEvent {
                    culture: versioned("culture-2"),
                },
            ),
        ]);

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Err(CrossDomainLinkValidationError::RelationshipMismatch)
        );
    }

    #[test]
    fn experiment_unit_evidence_requires_matching_experiment_and_biological_target() {
        let unit = reference(
            ApplicationReferenceKind::LaboratoryExperimentalUnit,
            "unit-1",
        );
        let experiment = reference(
            ApplicationReferenceKind::LaboratoryExperiment,
            "experiment-1",
        );
        let observation = reference(ApplicationReferenceKind::MycologyObservation, "obs-1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::ExperimentUnitEvidence,
            unit.clone(),
            observation.clone(),
            Some(experiment.clone()),
        )
        .unwrap();
        let resolver = resolver(vec![
            (
                unit,
                ResolvedApplicationReference::LaboratoryExperimentalUnit {
                    experiment: versioned("experiment-1"),
                    culture: versioned("culture-1"),
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                },
            ),
            (
                experiment,
                ResolvedApplicationReference::LaboratoryExperiment,
            ),
            (
                observation,
                ResolvedApplicationReference::BiologicalObservation {
                    culture: versioned("culture-1"),
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                },
            ),
        ]);

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Ok(())
        );
    }

    #[test]
    fn experiment_unit_evidence_rejects_a_different_experiment_context() {
        let unit = reference(
            ApplicationReferenceKind::LaboratoryExperimentalUnit,
            "unit-1",
        );
        let experiment = reference(
            ApplicationReferenceKind::LaboratoryExperiment,
            "experiment-2",
        );
        let measurement = reference(
            ApplicationReferenceKind::LaboratoryMeasurement,
            "measurement-1",
        );
        let link = CrossDomainLink::new(
            CrossDomainRelation::ExperimentUnitEvidence,
            unit.clone(),
            measurement.clone(),
            Some(experiment.clone()),
        )
        .unwrap();
        let resolver = resolver(vec![
            (
                unit,
                ResolvedApplicationReference::LaboratoryExperimentalUnit {
                    experiment: versioned("experiment-1"),
                    culture: versioned("culture-1"),
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                },
            ),
            (
                experiment,
                ResolvedApplicationReference::LaboratoryExperiment,
            ),
            (
                measurement,
                ResolvedApplicationReference::LaboratoryMeasurement {
                    culture: versioned("culture-1"),
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                },
            ),
        ]);

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Err(CrossDomainLinkValidationError::RelationshipMismatch)
        );
    }

    #[test]
    fn protocol_outcome_evidence_must_match_the_exact_experimental_target() {
        let outcome = reference(
            ApplicationReferenceKind::LaboratoryProtocolStepOutcome,
            "outcome-1",
        );
        let measurement = reference(
            ApplicationReferenceKind::LaboratoryMeasurement,
            "measurement-1",
        );
        let link = CrossDomainLink::new(
            CrossDomainRelation::ProtocolOutcomeEvidence,
            outcome.clone(),
            measurement.clone(),
            None,
        )
        .unwrap();
        let resolver = resolver(vec![
            (
                outcome,
                ResolvedApplicationReference::LaboratoryProtocolStepOutcome {
                    experiment: versioned("experiment-1"),
                    culture: versioned("culture-1"),
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                },
            ),
            (
                measurement,
                ResolvedApplicationReference::LaboratoryMeasurement {
                    culture: versioned("culture-2"),
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-2")),
                },
            ),
        ]);

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Err(CrossDomainLinkValidationError::RelationshipMismatch)
        );
    }

    #[test]
    fn measurement_event_link_requires_the_same_biological_culture() {
        let measurement = reference(
            ApplicationReferenceKind::LaboratoryMeasurement,
            "measurement-1",
        );
        let event = reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event-1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::MeasurementOfBiologicalEvent,
            measurement.clone(),
            event.clone(),
            None,
        )
        .unwrap();
        let resolver = resolver(vec![
            (
                measurement,
                ResolvedApplicationReference::LaboratoryMeasurement {
                    culture: versioned("culture-1"),
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                },
            ),
            (
                event,
                ResolvedApplicationReference::BiologicalEvent {
                    culture: versioned("culture-1"),
                },
            ),
        ]);

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Ok(())
        );
    }

    #[test]
    fn experiment_unit_origin_requires_matching_experiment_and_event_culture() {
        let unit = reference(
            ApplicationReferenceKind::LaboratoryExperimentalUnit,
            "unit-1",
        );
        let experiment = reference(
            ApplicationReferenceKind::LaboratoryExperiment,
            "experiment-1",
        );
        let event = reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event-1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::ExperimentUnitOrigin,
            unit.clone(),
            event.clone(),
            Some(experiment.clone()),
        )
        .unwrap();
        let resolver = resolver(vec![
            (
                unit,
                ResolvedApplicationReference::LaboratoryExperimentalUnit {
                    experiment: versioned("experiment-1"),
                    culture: versioned("culture-1"),
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                },
            ),
            (
                experiment,
                ResolvedApplicationReference::LaboratoryExperiment,
            ),
            (
                event,
                ResolvedApplicationReference::BiologicalEvent {
                    culture: versioned("culture-1"),
                },
            ),
        ]);

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Ok(())
        );
    }

    #[test]
    fn experiment_unit_origin_rejects_event_from_another_culture() {
        let unit = reference(
            ApplicationReferenceKind::LaboratoryExperimentalUnit,
            "unit-1",
        );
        let experiment = reference(
            ApplicationReferenceKind::LaboratoryExperiment,
            "experiment-1",
        );
        let event = reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event-2");
        let link = CrossDomainLink::new(
            CrossDomainRelation::ExperimentUnitOrigin,
            unit.clone(),
            event.clone(),
            Some(experiment.clone()),
        )
        .unwrap();
        let resolver = resolver(vec![
            (
                unit,
                ResolvedApplicationReference::LaboratoryExperimentalUnit {
                    experiment: versioned("experiment-1"),
                    culture: versioned("culture-1"),
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                },
            ),
            (
                experiment,
                ResolvedApplicationReference::LaboratoryExperiment,
            ),
            (
                event,
                ResolvedApplicationReference::BiologicalEvent {
                    culture: versioned("culture-2"),
                },
            ),
        ]);

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Err(CrossDomainLinkValidationError::RelationshipMismatch)
        );
    }

    #[test]
    fn missing_references_keep_the_resolver_error() {
        let observation = reference(ApplicationReferenceKind::MycologyObservation, "missing");
        let event = reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event-1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::ObservationOfBiologicalEvent,
            observation,
            event,
            None,
        )
        .unwrap();

        assert_eq!(
            validate_cross_domain_link_relationship(&FakeResolver::default(), &link),
            Err(CrossDomainLinkValidationError::TargetNotFound)
        );
    }

    #[test]
    fn experiment_unit_evidence_rejects_same_culture_but_different_biological_target() {
        let unit = reference(
            ApplicationReferenceKind::LaboratoryExperimentalUnit,
            "unit-sample",
        );
        let experiment = reference(
            ApplicationReferenceKind::LaboratoryExperiment,
            "experiment-sample",
        );
        let observation = reference(
            ApplicationReferenceKind::MycologyObservation,
            "observation-on-parent-culture",
        );
        let link = CrossDomainLink::new(
            CrossDomainRelation::ExperimentUnitEvidence,
            unit.clone(),
            observation.clone(),
            Some(experiment.clone()),
        )
        .unwrap();
        let resolver = resolver(vec![
            (
                unit,
                ResolvedApplicationReference::LaboratoryExperimentalUnit {
                    experiment: versioned("experiment-sample"),
                    target: ResolvedBiologicalTarget::Sample(versioned("sample-1")),
                    culture: versioned("culture-1"),
                },
            ),
            (
                experiment,
                ResolvedApplicationReference::LaboratoryExperiment,
            ),
            (
                observation,
                ResolvedApplicationReference::BiologicalObservation {
                    culture: versioned("culture-1"),
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                },
            ),
        ]);

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Err(CrossDomainLinkValidationError::RelationshipMismatch)
        );
    }

    #[test]
    fn generic_missing_source_reference_maps_to_source_not_found() {
        let observation = reference(
            ApplicationReferenceKind::MycologyObservation,
            "missing-observation",
        );
        let event = reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event-1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::ObservationOfBiologicalEvent,
            observation.clone(),
            event.clone(),
            None,
        )
        .unwrap();
        let mut resolver = resolver(vec![(
            event,
            ResolvedApplicationReference::BiologicalEvent {
                culture: versioned("culture-1"),
            },
        )]);
        resolver.failures.insert(
            observation,
            CrossDomainLinkValidationError::ReferenceNotFound,
        );

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Err(CrossDomainLinkValidationError::SourceNotFound)
        );
    }

    #[test]
    fn generic_missing_target_reference_maps_to_target_not_found() {
        let observation = reference(
            ApplicationReferenceKind::MycologyObservation,
            "observation-1",
        );
        let event = reference(
            ApplicationReferenceKind::MycologyBiologicalEvent,
            "missing-event",
        );
        let link = CrossDomainLink::new(
            CrossDomainRelation::ObservationOfBiologicalEvent,
            observation.clone(),
            event.clone(),
            None,
        )
        .unwrap();
        let mut resolver = resolver(vec![(
            observation,
            ResolvedApplicationReference::BiologicalObservation {
                target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                culture: versioned("culture-1"),
            },
        )]);
        resolver
            .failures
            .insert(event, CrossDomainLinkValidationError::ReferenceNotFound);

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Err(CrossDomainLinkValidationError::TargetNotFound)
        );
    }

    #[test]
    fn generic_missing_context_reference_maps_to_context_not_found() {
        let unit = reference(
            ApplicationReferenceKind::LaboratoryExperimentalUnit,
            "unit-1",
        );
        let experiment = reference(
            ApplicationReferenceKind::LaboratoryExperiment,
            "missing-experiment",
        );
        let observation = reference(
            ApplicationReferenceKind::MycologyObservation,
            "observation-1",
        );
        let link = CrossDomainLink::new(
            CrossDomainRelation::ExperimentUnitEvidence,
            unit.clone(),
            observation.clone(),
            Some(experiment.clone()),
        )
        .unwrap();
        let mut resolver = resolver(vec![
            (
                unit,
                ResolvedApplicationReference::LaboratoryExperimentalUnit {
                    experiment: versioned("experiment-1"),
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                    culture: versioned("culture-1"),
                },
            ),
            (
                observation,
                ResolvedApplicationReference::BiologicalObservation {
                    target: ResolvedBiologicalTarget::Culture(versioned("culture-1")),
                    culture: versioned("culture-1"),
                },
            ),
        ]);
        resolver.failures.insert(
            experiment,
            CrossDomainLinkValidationError::ReferenceNotFound,
        );

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Err(CrossDomainLinkValidationError::ContextNotFound)
        );
    }
    #[test]
    fn event_sample_origin_requires_the_sample_to_belong_to_the_event_culture() {
        let event = reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event:1");
        let sample = reference(ApplicationReferenceKind::MycologySample, "sample:1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::EventSampleOrigin,
            event.clone(),
            sample.clone(),
            None,
        )
        .unwrap();
        let valid = resolver(vec![
            (
                event.clone(),
                ResolvedApplicationReference::BiologicalEvent {
                    culture: versioned("culture:1"),
                },
            ),
            (
                sample.clone(),
                ResolvedApplicationReference::BiologicalSample {
                    reference: versioned("sample:1"),
                    culture: versioned("culture:1"),
                },
            ),
        ]);
        assert_eq!(
            validate_cross_domain_link_relationship(&valid, &link),
            Ok(())
        );

        let mismatched = resolver(vec![
            (
                event,
                ResolvedApplicationReference::BiologicalEvent {
                    culture: versioned("culture:1"),
                },
            ),
            (
                sample,
                ResolvedApplicationReference::BiologicalSample {
                    reference: versioned("sample:1"),
                    culture: versioned("culture:2"),
                },
            ),
        ]);
        assert_eq!(
            validate_cross_domain_link_relationship(&mismatched, &link),
            Err(CrossDomainLinkValidationError::RelationshipMismatch)
        );
    }
    #[test]
    fn culture_material_lot_rejects_the_same_material_id_with_a_different_contract_version() {
        let culture = reference(ApplicationReferenceKind::MycologyCulture, "culture-1");
        let lot = reference(ApplicationReferenceKind::LaboratoryMaterialLot, "lot-1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::CultureMaterialLot,
            culture.clone(),
            lot.clone(),
            None,
        )
        .unwrap();
        let resolver = resolver(vec![
            (
                culture,
                ResolvedApplicationReference::BiologicalCultureWithMaterial {
                    reference: versioned("culture-1"),
                    material: VersionedReference::from_versioned("material-agar", 2).unwrap(),
                },
            ),
            (
                lot,
                ResolvedApplicationReference::LaboratoryMaterialLot {
                    material: VersionedReference::from_versioned("material-agar", 3).unwrap(),
                },
            ),
        ]);

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Err(CrossDomainLinkValidationError::RelationshipMismatch)
        );
    }

    #[test]
    fn culture_material_lot_requires_the_lot_material_to_match_the_culture_reference() {
        let culture = reference(ApplicationReferenceKind::MycologyCulture, "culture-1");
        let lot = reference(ApplicationReferenceKind::LaboratoryMaterialLot, "lot-1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::CultureMaterialLot,
            culture.clone(),
            lot.clone(),
            None,
        )
        .unwrap();
        let matching = resolver(vec![
            (
                culture.clone(),
                ResolvedApplicationReference::BiologicalCultureWithMaterial {
                    reference: versioned("culture-1"),
                    material: versioned("material-agar"),
                },
            ),
            (
                lot.clone(),
                ResolvedApplicationReference::LaboratoryMaterialLot {
                    material: versioned("material-agar"),
                },
            ),
        ]);
        assert_eq!(
            validate_cross_domain_link_relationship(&matching, &link),
            Ok(())
        );

        let mismatched = resolver(vec![
            (
                culture,
                ResolvedApplicationReference::BiologicalCultureWithMaterial {
                    reference: versioned("culture-1"),
                    material: versioned("material-agar"),
                },
            ),
            (
                lot,
                ResolvedApplicationReference::LaboratoryMaterialLot {
                    material: versioned("material-grain"),
                },
            ),
        ]);
        assert_eq!(
            validate_cross_domain_link_relationship(&mismatched, &link),
            Err(CrossDomainLinkValidationError::RelationshipMismatch)
        );
    }
}
