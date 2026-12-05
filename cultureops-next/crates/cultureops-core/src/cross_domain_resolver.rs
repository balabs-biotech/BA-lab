//! Transitional adapter resolving application references through Core registries.

use cultureops_application::{
    ApplicationReference, ApplicationReferenceKind, CrossDomainLinkValidationError,
    CrossDomainReferenceResolver, ResolvedApplicationReference, ResolvedBiologicalTarget,
};
use cultureops_kernel::VersionedReference;

use crate::{
    CultureId, CultureRegister, EventId, EventLog, ExperimentId, ExperimentRegister, MeasurementId,
    MeasurementRegister, ObservationId, ObservationRegister, ObservationTarget,
    ProtocolExecutionRegister, ProtocolStepExecutionId, SampleId, SampleRegister,
};

/// Resolves opaque application references through the transitional Core registries.
///
/// This adapter is deliberately located in Core during migration. Application itself
/// remains independent of domain crates and compatibility façades.
pub struct CoreCrossDomainReferenceResolver<'a> {
    cultures: &'a CultureRegister,
    samples: &'a SampleRegister,
    events: &'a EventLog,
    observations: &'a ObservationRegister,
    measurements: &'a MeasurementRegister,
    experiments: &'a ExperimentRegister,
    outcomes: &'a ProtocolExecutionRegister,
}

impl<'a> CoreCrossDomainReferenceResolver<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cultures: &'a CultureRegister,
        samples: &'a SampleRegister,
        events: &'a EventLog,
        observations: &'a ObservationRegister,
        measurements: &'a MeasurementRegister,
        experiments: &'a ExperimentRegister,
        outcomes: &'a ProtocolExecutionRegister,
    ) -> Self {
        Self {
            cultures,
            samples,
            events,
            observations,
            measurements,
            experiments,
            outcomes,
        }
    }

    fn versioned(
        value: &str,
        contract_version: u16,
    ) -> Result<VersionedReference, CrossDomainLinkValidationError> {
        VersionedReference::from_versioned(value.to_owned(), contract_version)
            .map_err(|_| CrossDomainLinkValidationError::RelationshipMismatch)
    }

    fn resolve_biological_target(
        &self,
        target: &ObservationTarget,
        contract_version: u16,
    ) -> Result<(ResolvedBiologicalTarget, VersionedReference), CrossDomainLinkValidationError>
    {
        match target {
            ObservationTarget::Culture(culture_id) => {
                self.cultures
                    .culture(culture_id)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                let reference = Self::versioned(culture_id.as_str(), contract_version)?;
                Ok((
                    ResolvedBiologicalTarget::Culture(reference.clone()),
                    reference,
                ))
            }
            ObservationTarget::Sample(sample_id) => {
                let sample = self
                    .samples
                    .sample(sample_id)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                let target = Self::versioned(sample_id.as_str(), contract_version)?;
                let culture = Self::versioned(sample.culture_id().as_str(), contract_version)?;
                Ok((ResolvedBiologicalTarget::Sample(target), culture))
            }
        }
    }
}

impl CrossDomainReferenceResolver for CoreCrossDomainReferenceResolver<'_> {
    fn resolve(
        &self,
        reference: &ApplicationReference,
    ) -> Result<ResolvedApplicationReference, CrossDomainLinkValidationError> {
        let value = reference.reference().as_str();
        let version = reference.reference().contract_version();

        match reference.kind() {
            ApplicationReferenceKind::MycologyCulture => {
                let id = CultureId::parse(value)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                self.cultures
                    .culture(&id)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                Ok(ResolvedApplicationReference::BiologicalCulture {
                    reference: Self::versioned(value, version)?,
                })
            }
            ApplicationReferenceKind::MycologySample => {
                let id = SampleId::parse(value)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                let sample = self
                    .samples
                    .sample(&id)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                Ok(ResolvedApplicationReference::BiologicalSample {
                    reference: Self::versioned(value, version)?,
                    culture: Self::versioned(sample.culture_id().as_str(), version)?,
                })
            }
            ApplicationReferenceKind::MycologyBiologicalEvent => {
                let id = EventId::parse(value)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                let event = self
                    .events
                    .event(&id)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                Ok(ResolvedApplicationReference::BiologicalEvent {
                    culture: Self::versioned(event.culture_id().as_str(), version)?,
                })
            }
            ApplicationReferenceKind::MycologyObservation => {
                let id = ObservationId::parse(value)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                let observation = self
                    .observations
                    .observation(&id)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                let (target, culture) =
                    self.resolve_biological_target(observation.target(), version)?;
                Ok(ResolvedApplicationReference::BiologicalObservation { target, culture })
            }
            ApplicationReferenceKind::LaboratoryExperiment => {
                let id = ExperimentId::parse(value)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                self.experiments
                    .experiment(&id)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                Ok(ResolvedApplicationReference::LaboratoryExperiment)
            }
            ApplicationReferenceKind::LaboratoryExperimentalUnit => {
                let mut found = None;
                for experiment in self.experiments.experiments() {
                    for unit in experiment.units() {
                        if unit.id().as_str() == value {
                            if found.is_some() {
                                return Err(CrossDomainLinkValidationError::RelationshipMismatch);
                            }
                            found = Some((experiment, unit));
                        }
                    }
                }
                let (experiment, unit) =
                    found.ok_or(CrossDomainLinkValidationError::ReferenceNotFound)?;
                let (target, culture) = self.resolve_biological_target(unit.target(), version)?;
                Ok(ResolvedApplicationReference::LaboratoryExperimentalUnit {
                    experiment: Self::versioned(experiment.id().as_str(), version)?,
                    target,
                    culture,
                })
            }
            ApplicationReferenceKind::LaboratoryProtocolStepOutcome => {
                let id = ProtocolStepExecutionId::parse(value)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                let outcome = self
                    .outcomes
                    .outcomes()
                    .iter()
                    .find(|item| item.id() == &id)
                    .ok_or(CrossDomainLinkValidationError::ReferenceNotFound)?;
                let experiment = self
                    .experiments
                    .experiment(outcome.experiment_id())
                    .map_err(|_| CrossDomainLinkValidationError::RelationshipMismatch)?;
                let unit = experiment
                    .units()
                    .iter()
                    .find(|unit| unit.id() == outcome.unit_id())
                    .ok_or(CrossDomainLinkValidationError::RelationshipMismatch)?;
                let (target, culture) = self.resolve_biological_target(unit.target(), version)?;
                Ok(
                    ResolvedApplicationReference::LaboratoryProtocolStepOutcome {
                        experiment: Self::versioned(experiment.id().as_str(), version)?,
                        target,
                        culture,
                    },
                )
            }
            ApplicationReferenceKind::LaboratoryMeasurement => {
                let id = MeasurementId::parse(value)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                let measurement = self
                    .measurements
                    .measurements()
                    .iter()
                    .find(|item| item.id() == &id)
                    .ok_or(CrossDomainLinkValidationError::ReferenceNotFound)?;
                let (target, culture) =
                    self.resolve_biological_target(measurement.target(), version)?;
                Ok(ResolvedApplicationReference::LaboratoryMeasurement { target, culture })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CoreCrossDomainReferenceResolver, ResolvedBiologicalTarget};
    use crate::*;
    use cultureops_application::{
        ApplicationReference, ApplicationReferenceKind, CrossDomainLinkValidationError,
        CrossDomainReferenceResolver, ResolvedApplicationReference,
    };
    use cultureops_kernel::VersionedReference;

    fn resolver_fixture() -> (
        CultureRegister,
        SampleRegister,
        EventLog,
        ObservationRegister,
        MeasurementRegister,
        ExperimentRegister,
        ProtocolExecutionRegister,
    ) {
        let species_id = SpeciesId::parse("SP-1").unwrap();
        let strain_id = StrainId::parse("ST-1").unwrap();
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: species_id.clone(),
                scientific_name: "Trichoderma harzianum".to_owned(),
            }],
            vec![Strain {
                id: strain_id.clone(),
                species_id,
                designation: "BA-01".to_owned(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-1").unwrap(),
                name: "Agar".to_owned(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-1").unwrap(),
                strain_id,
                material_id: MaterialReference::new("MAT-1").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = SampleRegister::new(
            vec![SampleRecord::new(
                SampleId::parse("S-1").unwrap(),
                CultureId::parse("CUL-1").unwrap(),
                None,
                2,
            )],
            &cultures,
        )
        .unwrap();
        let events = EventLog::new(
            vec![CultureEvent::new(
                EventId::parse("EV-1").unwrap(),
                CultureId::parse("CUL-1").unwrap(),
                CultureEventKind::NoteRecorded,
                1,
                None,
            )
            .unwrap()],
            &cultures,
        )
        .unwrap();
        let sample_target = ObservationTarget::Sample(SampleId::parse("S-1").unwrap());
        let observations = ObservationRegister::new(
            vec![ObservationRecord::new(
                ObservationId::parse("OBS-1").unwrap(),
                sample_target.clone(),
                ObservationKind::Note,
                "mycelium visible",
                3,
                None,
            )
            .unwrap()],
            &cultures,
            &samples,
        )
        .unwrap();
        let measurements = MeasurementRegister::new(
            vec![MeasurementRecord::new(
                MeasurementId::parse("MEAS-1").unwrap(),
                sample_target.clone(),
                "temperature",
                24.5,
                "Cel",
                4,
                None,
                None,
            )
            .unwrap()],
            &cultures,
            &samples,
        )
        .unwrap();
        let protocols = ProtocolRegister::new(vec![ProtocolDefinition::new(
            ProtocolId::parse("PROT-1").unwrap(),
            1,
            "Observation protocol",
            vec![ProtocolStep::new(1, "Inspect", "Inspect the sample")],
        )
        .unwrap()])
        .unwrap();
        let unit = ExperimentalUnit::new(
            ExperimentalUnitId::parse("UNIT-1").unwrap(),
            sample_target,
            1,
        );
        let experiments = ExperimentRegister::new(
            vec![ExperimentRecord::new(
                ExperimentId::parse("EXP-1").unwrap(),
                "Sample experiment",
                ProtocolId::parse("PROT-1").unwrap(),
                1,
                5,
                None,
                vec![unit],
            )
            .unwrap()],
            &protocols,
            &cultures,
            &samples,
        )
        .unwrap();
        let outcomes = ProtocolExecutionRegister::new(
            vec![ProtocolStepOutcome::new(
                ProtocolStepExecutionId::parse("OUT-1").unwrap(),
                ExperimentId::parse("EXP-1").unwrap(),
                ExperimentalUnitId::parse("UNIT-1").unwrap(),
                1,
                ProtocolStepStatus::Completed,
                6,
                None,
                None,
            )
            .unwrap()],
            &experiments,
            &protocols,
        )
        .unwrap();
        (
            cultures,
            samples,
            events,
            observations,
            measurements,
            experiments,
            outcomes,
        )
    }

    #[test]
    fn core_resolver_resolves_all_eight_owned_reference_kinds() {
        let (cultures, samples, events, observations, measurements, experiments, outcomes) =
            resolver_fixture();
        let resolver = CoreCrossDomainReferenceResolver::new(
            &cultures,
            &samples,
            &events,
            &observations,
            &measurements,
            &experiments,
            &outcomes,
        );
        let culture = VersionedReference::from_versioned("CUL-1", 2).unwrap();
        let sample = VersionedReference::from_versioned("S-1", 2).unwrap();
        let target = ResolvedBiologicalTarget::Sample(sample.clone());

        let cases = [
            (
                ApplicationReferenceKind::MycologyCulture,
                "CUL-1",
                ResolvedApplicationReference::BiologicalCulture {
                    reference: culture.clone(),
                },
            ),
            (
                ApplicationReferenceKind::MycologySample,
                "S-1",
                ResolvedApplicationReference::BiologicalSample {
                    reference: sample.clone(),
                    culture: culture.clone(),
                },
            ),
            (
                ApplicationReferenceKind::MycologyBiologicalEvent,
                "EV-1",
                ResolvedApplicationReference::BiologicalEvent {
                    culture: culture.clone(),
                },
            ),
            (
                ApplicationReferenceKind::MycologyObservation,
                "OBS-1",
                ResolvedApplicationReference::BiologicalObservation {
                    target: target.clone(),
                    culture: culture.clone(),
                },
            ),
            (
                ApplicationReferenceKind::LaboratoryExperiment,
                "EXP-1",
                ResolvedApplicationReference::LaboratoryExperiment,
            ),
            (
                ApplicationReferenceKind::LaboratoryExperimentalUnit,
                "UNIT-1",
                ResolvedApplicationReference::LaboratoryExperimentalUnit {
                    experiment: VersionedReference::from_versioned("EXP-1", 2).unwrap(),
                    target: target.clone(),
                    culture: culture.clone(),
                },
            ),
            (
                ApplicationReferenceKind::LaboratoryProtocolStepOutcome,
                "OUT-1",
                ResolvedApplicationReference::LaboratoryProtocolStepOutcome {
                    experiment: VersionedReference::from_versioned("EXP-1", 2).unwrap(),
                    target: target.clone(),
                    culture: culture.clone(),
                },
            ),
            (
                ApplicationReferenceKind::LaboratoryMeasurement,
                "MEAS-1",
                ResolvedApplicationReference::LaboratoryMeasurement {
                    target,
                    culture,
                },
            ),
        ];

        for (kind, id, expected) in cases {
            let reference = ApplicationReference::from_versioned(kind, id, 2).unwrap();
            assert_eq!(resolver.resolve(&reference), Ok(expected), "kind: {kind:?}");
        }
    }

    #[test]
    fn core_resolver_reports_missing_references_without_guessing_identity() {
        let (cultures, samples, events, observations, measurements, experiments, outcomes) =
            resolver_fixture();
        let resolver = CoreCrossDomainReferenceResolver::new(
            &cultures,
            &samples,
            &events,
            &observations,
            &measurements,
            &experiments,
            &outcomes,
        );
        let reference =
            ApplicationReference::new(ApplicationReferenceKind::MycologyCulture, "CUL-MISSING")
                .unwrap();

        assert_eq!(
            resolver.resolve(&reference),
            Err(CrossDomainLinkValidationError::ReferenceNotFound)
        );
    }
}
