#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ApplicationReference, ApplicationReferenceKind, CrossDomainLink, CrossDomainRelation,
    };
    use cultureops_kernel::VersionedReference;
    use std::collections::HashMap;

    #[derive(Default)]
    struct FakeResolver {
        resolved: HashMap<ApplicationReference, ResolvedApplicationReference>,
    }

    impl CrossDomainReferenceResolver for FakeResolver {
        fn resolve(
            &self,
            reference: &ApplicationReference,
        ) -> Result<ResolvedApplicationReference, CrossDomainLinkValidationError> {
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

    fn resolver(entries: Vec<(ApplicationReference, ResolvedApplicationReference)>) -> FakeResolver {
        FakeResolver {
            resolved: entries.into_iter().collect(),
        }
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
            (observation, ResolvedApplicationReference::BiologicalObservation {
                culture: versioned("culture-1"),
            }),
            (event, ResolvedApplicationReference::BiologicalEvent {
                culture: versioned("culture-1"),
            }),
        ]);

        assert_eq!(validate_cross_domain_link_relationship(&resolver, &link), Ok(()));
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
            (observation, ResolvedApplicationReference::BiologicalObservation {
                culture: versioned("culture-1"),
            }),
            (event, ResolvedApplicationReference::BiologicalEvent {
                culture: versioned("culture-2"),
            }),
        ]);

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Err(CrossDomainLinkValidationError::RelationshipMismatch)
        );
    }

    #[test]
    fn experiment_unit_evidence_requires_matching_experiment_and_biological_target() {
        let unit = reference(ApplicationReferenceKind::LaboratoryExperimentalUnit, "unit-1");
        let experiment = reference(ApplicationReferenceKind::LaboratoryExperiment, "experiment-1");
        let observation = reference(ApplicationReferenceKind::MycologyObservation, "obs-1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::ExperimentUnitEvidence,
            unit.clone(),
            observation.clone(),
            Some(experiment.clone()),
        )
        .unwrap();
        let resolver = resolver(vec![
            (unit, ResolvedApplicationReference::LaboratoryExperimentalUnit {
                experiment: versioned("experiment-1"),
                culture: versioned("culture-1"),
            }),
            (experiment, ResolvedApplicationReference::LaboratoryExperiment),
            (observation, ResolvedApplicationReference::BiologicalObservation {
                culture: versioned("culture-1"),
            }),
        ]);

        assert_eq!(validate_cross_domain_link_relationship(&resolver, &link), Ok(()));
    }

    #[test]
    fn experiment_unit_evidence_rejects_a_different_experiment_context() {
        let unit = reference(ApplicationReferenceKind::LaboratoryExperimentalUnit, "unit-1");
        let experiment = reference(ApplicationReferenceKind::LaboratoryExperiment, "experiment-2");
        let measurement = reference(ApplicationReferenceKind::LaboratoryMeasurement, "measurement-1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::ExperimentUnitEvidence,
            unit.clone(),
            measurement.clone(),
            Some(experiment.clone()),
        )
        .unwrap();
        let resolver = resolver(vec![
            (unit, ResolvedApplicationReference::LaboratoryExperimentalUnit {
                experiment: versioned("experiment-1"),
                culture: versioned("culture-1"),
            }),
            (experiment, ResolvedApplicationReference::LaboratoryExperiment),
            (measurement, ResolvedApplicationReference::LaboratoryMeasurement {
                culture: versioned("culture-1"),
            }),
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
        let measurement = reference(ApplicationReferenceKind::LaboratoryMeasurement, "measurement-1");
        let link = CrossDomainLink::new(
            CrossDomainRelation::ProtocolOutcomeEvidence,
            outcome.clone(),
            measurement.clone(),
            None,
        )
        .unwrap();
        let resolver = resolver(vec![
            (outcome, ResolvedApplicationReference::LaboratoryProtocolStepOutcome {
                experiment: versioned("experiment-1"),
                culture: versioned("culture-1"),
            }),
            (measurement, ResolvedApplicationReference::LaboratoryMeasurement {
                culture: versioned("culture-2"),
            }),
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
}
