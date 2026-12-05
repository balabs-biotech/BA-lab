//! Tests for opaque cross-domain association contracts.

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(kind: ApplicationReferenceKind, id: &str) -> ApplicationReference {
        ApplicationReference::new(kind, id).unwrap()
    }

    #[test]
    fn protocol_outcome_can_reference_observation_or_measurement_evidence() {
        let outcome = reference(ApplicationReferenceKind::LaboratoryProtocolStepOutcome, "outcome:1");
        let observation = reference(ApplicationReferenceKind::MycologyObservation, "observation:1");
        let measurement = reference(ApplicationReferenceKind::LaboratoryMeasurement, "measurement:1");

        let observation_link = CrossDomainLink::new(
            CrossDomainRelation::ProtocolOutcomeEvidence,
            outcome.clone(),
            observation.clone(),
            None,
        ).unwrap();
        let measurement_link = CrossDomainLink::new(
            CrossDomainRelation::ProtocolOutcomeEvidence,
            outcome,
            measurement.clone(),
            None,
        ).unwrap();

        assert_eq!(observation_link.target(), &observation);
        assert_eq!(measurement_link.target(), &measurement);
    }

    #[test]
    fn experiment_unit_evidence_requires_its_experiment_context() {
        let unit = reference(ApplicationReferenceKind::LaboratoryExperimentalUnit, "unit:1");
        let experiment = reference(ApplicationReferenceKind::LaboratoryExperiment, "experiment:1");
        let observation = reference(ApplicationReferenceKind::MycologyObservation, "observation:1");

        let link = CrossDomainLink::new(
            CrossDomainRelation::ExperimentUnitEvidence,
            unit.clone(),
            observation.clone(),
            Some(experiment.clone()),
        ).unwrap();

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
        let observation = reference(ApplicationReferenceKind::MycologyObservation, "observation:1");
        let event = reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event:1");
        let measurement = reference(ApplicationReferenceKind::LaboratoryMeasurement, "measurement:1");

        assert!(CrossDomainLink::new(
            CrossDomainRelation::ObservationOfBiologicalEvent,
            observation,
            event.clone(),
            None,
        ).is_ok());
        assert!(CrossDomainLink::new(
            CrossDomainRelation::MeasurementOfBiologicalEvent,
            measurement,
            event,
            None,
        ).is_ok());
    }

    #[test]
    fn cross_domain_link_rejects_wrong_reference_kinds_and_unexpected_context() {
        let experiment = reference(ApplicationReferenceKind::LaboratoryExperiment, "experiment:1");
        let event = reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event:1");
        let observation = reference(ApplicationReferenceKind::MycologyObservation, "observation:1");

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
        let outcome = reference(ApplicationReferenceKind::LaboratoryProtocolStepOutcome, "opaque|outcome");
        let evidence = reference(ApplicationReferenceKind::MycologyObservation, "opaque|observation");
        let link = CrossDomainLink::new(
            CrossDomainRelation::ProtocolOutcomeEvidence,
            outcome,
            evidence,
            None,
        ).unwrap();
        let register = CrossDomainLinkRegister::new(vec![link.clone()]).unwrap();

        assert_eq!(register.links(), &[link.clone()]);
        assert_eq!(
            CrossDomainLinkRegister::new(vec![link.clone(), link]),
            Err(CrossDomainLinkError::DuplicateLink)
        );
    }
}
