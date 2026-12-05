//! Transitional adapter resolving application references through Core registries.

use cultureops_application::{
    ApplicationReference, ApplicationReferenceKind, CrossDomainLinkValidationError,
    CrossDomainReferenceResolver, ResolvedApplicationReference, ResolvedBiologicalTarget,
};
use cultureops_kernel::VersionedReference;

use crate::{
    CultureId, CultureRegister, EventId, EventLog, ExperimentId, ExperimentRegister,
    ExperimentalUnitId, MeasurementId, MeasurementRegister, ObservationId, ObservationRegister,
    ObservationTarget, ProtocolExecutionRegister, ProtocolStepExecutionId, SampleId,
    SampleRegister,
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
                Ok(ResolvedApplicationReference::BiologicalObservation {
                    target,
                    culture,
                })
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
                let (target, culture) =
                    self.resolve_biological_target(unit.target(), version)?;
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
                let (target, culture) =
                    self.resolve_biological_target(unit.target(), version)?;
                Ok(ResolvedApplicationReference::LaboratoryProtocolStepOutcome {
                    experiment: Self::versioned(experiment.id().as_str(), version)?,
                    target,
                    culture,
                })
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
                Ok(ResolvedApplicationReference::LaboratoryMeasurement {
                    target,
                    culture,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;
    use cultureops_application::{
        ApplicationReference, ApplicationReferenceKind, CrossDomainReferenceResolver,
        ResolvedApplicationReference,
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
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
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
        let observations = ObservationRegister::new(vec![], &cultures, &samples).unwrap();
        let measurements = MeasurementRegister::new(vec![], &cultures, &samples).unwrap();
        let protocols = ProtocolRegister::new(vec![]).unwrap();
        let experiments = ExperimentRegister::new(vec![], &protocols, &cultures, &samples).unwrap();
        let outcomes = ProtocolExecutionRegister::new(vec![], &experiments, &protocols).unwrap();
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
    fn core_resolver_preserves_opaque_culture_identifier_and_contract_version() {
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
        let reference = ApplicationReference::from_versioned(
            ApplicationReferenceKind::MycologyCulture,
            "CUL-1",
            2,
        )
        .unwrap();

        assert_eq!(
            resolver.resolve(&reference),
            Ok(ResolvedApplicationReference::BiologicalCulture {
                reference: VersionedReference::from_versioned("CUL-1", 2).unwrap(),
            })
        );
    }
}
