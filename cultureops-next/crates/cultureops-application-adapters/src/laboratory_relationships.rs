//! Laboratory-backed resolver for normalized cross-domain relationship checks.

use cultureops_application::{
    ApplicationReference, ApplicationReferenceKind, CrossDomainLinkValidationError,
    CrossDomainReferenceResolver, ResolvedApplicationReference, ResolvedBiologicalTarget,
};
use cultureops_kernel::VersionedReference;
use cultureops_laboratory::{
    ExperimentId, ExperimentRegister, MaterialLotId, MaterialLotRegister, MeasurementId,
    MeasurementRegister, MeasurementSubject, MeasurementSubjectKind, ProtocolExecutionRegister,
    ProtocolStepExecutionId,
};

/// Resolves Laboratory-owned references and delegates biological identity to Mycology.
///
/// Laboratory records retain opaque biological subjects; this adapter composes their
/// lookup with the Mycology-owned resolver without moving biological ownership into
/// Laboratory or Application.
pub struct LaboratoryCrossDomainReferenceResolver<'a> {
    experiments: &'a ExperimentRegister,
    measurements: &'a MeasurementRegister,
    outcomes: &'a ProtocolExecutionRegister,
    material_lots: Option<&'a MaterialLotRegister>,
    mycology: &'a dyn CrossDomainReferenceResolver,
}

impl<'a> LaboratoryCrossDomainReferenceResolver<'a> {
    pub fn new(
        experiments: &'a ExperimentRegister,
        measurements: &'a MeasurementRegister,
        outcomes: &'a ProtocolExecutionRegister,
        mycology: &'a dyn CrossDomainReferenceResolver,
    ) -> Self {
        Self {
            experiments,
            measurements,
            outcomes,
            material_lots: None,
            mycology,
        }
    }

    /// Adds the Laboratory-owned physical lot register to this resolver.
    pub fn with_material_lots(mut self, material_lots: &'a MaterialLotRegister) -> Self {
        self.material_lots = Some(material_lots);
        self
    }

    fn versioned(
        value: &str,
        version: u16,
    ) -> Result<VersionedReference, CrossDomainLinkValidationError> {
        VersionedReference::from_versioned(value.to_owned(), version)
            .map_err(|_| CrossDomainLinkValidationError::RelationshipMismatch)
    }

    fn resolve_subject(
        &self,
        subject: &MeasurementSubject,
    ) -> Result<(ResolvedBiologicalTarget, VersionedReference), CrossDomainLinkValidationError>
    {
        let kind = match subject.kind() {
            MeasurementSubjectKind::Culture => ApplicationReferenceKind::MycologyCulture,
            MeasurementSubjectKind::Sample => ApplicationReferenceKind::MycologySample,
        };
        let reference = ApplicationReference::from_versioned(
            kind,
            subject.reference().as_str(),
            subject.reference().contract_version(),
        )
        .map_err(|_| CrossDomainLinkValidationError::RelationshipMismatch)?;
        let resolved = self.mycology.resolve(&reference)?;
        match (subject.kind(), resolved) {
            (
                MeasurementSubjectKind::Culture,
                ResolvedApplicationReference::BiologicalCulture { reference },
            ) => Ok((
                ResolvedBiologicalTarget::Culture(reference.clone()),
                reference,
            )),
            (
                MeasurementSubjectKind::Culture,
                ResolvedApplicationReference::BiologicalCultureWithMaterial { reference, .. },
            ) => Ok((
                ResolvedBiologicalTarget::Culture(reference.clone()),
                reference,
            )),
            (
                MeasurementSubjectKind::Sample,
                ResolvedApplicationReference::BiologicalSample { reference, culture },
            ) => Ok((ResolvedBiologicalTarget::Sample(reference), culture)),
            _ => Err(CrossDomainLinkValidationError::RelationshipMismatch),
        }
    }
}

impl CrossDomainReferenceResolver for LaboratoryCrossDomainReferenceResolver<'_> {
    fn resolve(
        &self,
        reference: &ApplicationReference,
    ) -> Result<ResolvedApplicationReference, CrossDomainLinkValidationError> {
        let value = reference.reference().as_str();
        let version = reference.reference().contract_version();
        match reference.kind() {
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
                let (target, culture) = self.resolve_subject(unit.subject())?;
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
                    .find(|item| item.id() == outcome.unit_id())
                    .ok_or(CrossDomainLinkValidationError::RelationshipMismatch)?;
                let (target, culture) = self.resolve_subject(unit.subject())?;
                Ok(
                    ResolvedApplicationReference::LaboratoryProtocolStepOutcome {
                        experiment: Self::versioned(experiment.id().as_str(), version)?,
                        target,
                        culture,
                    },
                )
            }
            ApplicationReferenceKind::LaboratoryMaterialLot => {
                let lots = self
                    .material_lots
                    .ok_or(CrossDomainLinkValidationError::Unavailable)?;
                let id = MaterialLotId::parse(value)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                let lot = lots
                    .lot(&id)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                Ok(ResolvedApplicationReference::LaboratoryMaterialLot {
                    material: VersionedReference::from_versioned(
                        lot.material_id().as_str(),
                        lot.material_contract_version(),
                    )
                    .map_err(|_| CrossDomainLinkValidationError::Unavailable)?,
                })
            }
            ApplicationReferenceKind::LaboratoryMeasurement => {
                let id = MeasurementId::parse(value)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                let measurement = self
                    .measurements
                    .measurements()
                    .iter()
                    .find(|item| item.id() == id.as_str())
                    .ok_or(CrossDomainLinkValidationError::ReferenceNotFound)?;
                let (target, culture) = self.resolve_subject(measurement.subject())?;
                Ok(ResolvedApplicationReference::LaboratoryMeasurement { target, culture })
            }
            _ => Err(CrossDomainLinkValidationError::Unavailable),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CompositeCrossDomainReferenceResolver, MycologyCrossDomainReferenceResolver};
    use cultureops_application::{CrossDomainLinkValidator, CrossDomainReferenceResolver};
    use cultureops_laboratory::{
        ExperimentRecord, ExperimentalUnit, ExperimentalUnitId, Material, MaterialCategory,
        MaterialLot, MaterialLotRegister, MaterialRegister, MeasurementRecord, ProtocolDefinition,
        ProtocolId, ProtocolRegister, ProtocolStep, ProtocolStepOutcome, ProtocolStepStatus,
    };
    use cultureops_mycology::{
        BiologicalCatalog, CultureEvent, CultureEventKind, CultureId, CultureRecord, EventId,
        MaterialReference, MycologyCultureRegister, MycologyEventLog, MycologyObservationRegister,
        MycologySampleRegister, ObservationKind, ObservationRecord, ObservationTarget,
        SampleRecord, Species, SpeciesId, Strain, StrainId,
    };

    #[test]
    fn laboratory_measurement_resolution_preserves_sample_identity_and_culture_owner() {
        let species_id = SpeciesId::parse("SP-LAB").unwrap();
        let strain_id = StrainId::parse("ST-LAB").unwrap();
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: species_id.clone(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: strain_id.clone(),
                species_id,
                designation: "BA-LAB".into(),
            }],
        )
        .unwrap();
        let cultures = MycologyCultureRegister::new(
            catalog,
            vec![CultureRecord {
                id: CultureId::parse("CUL-LAB").unwrap(),
                strain_id,
                material_id: MaterialReference::from_versioned("MAT-OPAQUE", 2).unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = MycologySampleRegister::new(
            vec![SampleRecord::new(
                cultureops_mycology::SampleId::parse("SMP-LAB").unwrap(),
                CultureId::parse("CUL-LAB").unwrap(),
                None,
                1,
            )],
            &cultures,
        )
        .unwrap();
        let events = MycologyEventLog::new(
            vec![CultureEvent::new(
                EventId::parse("EV-LAB").unwrap(),
                CultureId::parse("CUL-LAB").unwrap(),
                CultureEventKind::Created,
                5,
                None,
            )
            .unwrap()],
            &cultures,
        )
        .unwrap();
        let observations = MycologyObservationRegister::new(
            vec![ObservationRecord::new(
                cultureops_mycology::ObservationId::parse("OBS-LAB").unwrap(),
                ObservationTarget::Sample(cultureops_mycology::SampleId::parse("SMP-LAB").unwrap()),
                ObservationKind::Morphology,
                "dense white mycelium",
                12,
                None,
            )
            .unwrap()],
            &cultures,
            &samples,
        )
        .unwrap();
        let mycology =
            MycologyCrossDomainReferenceResolver::new(&cultures, &samples, &events, &observations);

        let subject =
            MeasurementSubject::from_versioned(MeasurementSubjectKind::Sample, "SMP-LAB", 3)
                .unwrap();
        let measurements = MeasurementRegister::new(vec![MeasurementRecord::new(
            "MEAS-LAB",
            subject,
            "temperature",
            24.0,
            "Cel",
            10,
            None,
            None,
        )
        .unwrap()])
        .unwrap();
        let protocols = ProtocolRegister::new(vec![ProtocolDefinition::new(
            ProtocolId::parse("PROT-LAB").unwrap(),
            1,
            "Observation",
            vec![ProtocolStep::new(1, "Inspect", "Inspect sample")],
        )
        .unwrap()])
        .unwrap();
        let experiments = ExperimentRegister::new(
            vec![ExperimentRecord::new(
                ExperimentId::parse("EXP-LAB").unwrap(),
                "Experiment",
                ProtocolId::parse("PROT-LAB").unwrap(),
                1,
                1,
                None,
                vec![ExperimentalUnit::new(
                    ExperimentalUnitId::parse("UNIT-LAB").unwrap(),
                    MeasurementSubject::from_versioned(
                        MeasurementSubjectKind::Sample,
                        "SMP-LAB",
                        3,
                    )
                    .unwrap(),
                    1,
                )],
            )
            .unwrap()],
            &protocols,
        )
        .unwrap();
        let outcomes = ProtocolExecutionRegister::new(
            vec![ProtocolStepOutcome::new(
                ProtocolStepExecutionId::parse("OUT-LAB").unwrap(),
                ExperimentId::parse("EXP-LAB").unwrap(),
                ExperimentalUnitId::parse("UNIT-LAB").unwrap(),
                1,
                ProtocolStepStatus::Completed,
                11,
                None,
                None,
            )
            .unwrap()],
            &experiments,
            &protocols,
        )
        .unwrap();

        let materials = MaterialRegister::new(vec![
            Material::new(
                "MAT-OPAQUE",
                "Culture medium",
                MaterialCategory::CultureMedium,
            )
            .unwrap(),
            Material::new("MAT-GRAIN", "Grain substrate", MaterialCategory::Substrate).unwrap(),
        ])
        .unwrap();
        let material_lots = MaterialLotRegister::new(
            vec![
                MaterialLot::from_versioned(
                    "LOT-MATCH",
                    "MAT-OPAQUE",
                    2,
                    "BATCH-AGAR",
                    1,
                    None,
                    1.0,
                    "kg",
                )
                .unwrap(),
                MaterialLot::new(
                    "LOT-MISMATCH",
                    "MAT-GRAIN",
                    "BATCH-GRAIN",
                    1,
                    None,
                    1.0,
                    "kg",
                )
                .unwrap(),
            ],
            &materials,
        )
        .unwrap();
        let laboratory = LaboratoryCrossDomainReferenceResolver::new(
            &experiments,
            &measurements,
            &outcomes,
            &mycology,
        )
        .with_material_lots(&material_lots);
        let resolver = CompositeCrossDomainReferenceResolver::new(&mycology, &laboratory);
        let resolved_lot = laboratory
            .resolve(
                &ApplicationReference::from_versioned(
                    ApplicationReferenceKind::LaboratoryMaterialLot,
                    "LOT-MATCH",
                    3,
                )
                .unwrap(),
            )
            .unwrap();
        match resolved_lot {
            ResolvedApplicationReference::LaboratoryMaterialLot { material } => {
                assert_eq!(material.as_str(), "MAT-OPAQUE");
                assert_eq!(material.contract_version(), 2);
            }
            _ => panic!("expected a resolved Laboratory material lot"),
        }
        let validator = crate::ResolvedCrossDomainLinkValidator::new(&resolver);
        let measurement_event_link = cultureops_application::CrossDomainLink::new(
            cultureops_application::CrossDomainRelation::MeasurementOfBiologicalEvent,
            ApplicationReference::from_versioned(
                ApplicationReferenceKind::LaboratoryMeasurement,
                "MEAS-LAB",
                3,
            )
            .unwrap(),
            ApplicationReference::from_versioned(
                ApplicationReferenceKind::MycologyBiologicalEvent,
                "EV-LAB",
                3,
            )
            .unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(validator.validate(&measurement_event_link), Ok(()));

        let culture_material_link = cultureops_application::CrossDomainLink::new(
            cultureops_application::CrossDomainRelation::CultureMaterialLot,
            ApplicationReference::from_versioned(
                ApplicationReferenceKind::MycologyCulture,
                "CUL-LAB",
                3,
            )
            .unwrap(),
            ApplicationReference::from_versioned(
                ApplicationReferenceKind::LaboratoryMaterialLot,
                "LOT-MATCH",
                3,
            )
            .unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(validator.validate(&culture_material_link), Ok(()));

        let mismatched_culture_material_link = cultureops_application::CrossDomainLink::new(
            cultureops_application::CrossDomainRelation::CultureMaterialLot,
            ApplicationReference::from_versioned(
                ApplicationReferenceKind::MycologyCulture,
                "CUL-LAB",
                3,
            )
            .unwrap(),
            ApplicationReference::from_versioned(
                ApplicationReferenceKind::LaboratoryMaterialLot,
                "LOT-MISMATCH",
                3,
            )
            .unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(
            validator.validate(&mismatched_culture_material_link),
            Err(CrossDomainLinkValidationError::RelationshipMismatch)
        );

        let experiment_ref = ApplicationReference::from_versioned(
            ApplicationReferenceKind::LaboratoryExperiment,
            "EXP-LAB",
            3,
        )
        .unwrap();
        let unit_ref = ApplicationReference::from_versioned(
            ApplicationReferenceKind::LaboratoryExperimentalUnit,
            "UNIT-LAB",
            3,
        )
        .unwrap();
        let event_ref = ApplicationReference::from_versioned(
            ApplicationReferenceKind::MycologyBiologicalEvent,
            "EV-LAB",
            3,
        )
        .unwrap();
        let origin_link = cultureops_application::CrossDomainLink::new(
            cultureops_application::CrossDomainRelation::ExperimentUnitOrigin,
            unit_ref.clone(),
            event_ref,
            Some(experiment_ref.clone()),
        )
        .unwrap();
        assert_eq!(validator.validate(&origin_link), Ok(()));

        let unit_evidence_link = cultureops_application::CrossDomainLink::new(
            cultureops_application::CrossDomainRelation::ExperimentUnitEvidence,
            unit_ref,
            ApplicationReference::from_versioned(
                ApplicationReferenceKind::LaboratoryMeasurement,
                "MEAS-LAB",
                3,
            )
            .unwrap(),
            Some(experiment_ref),
        )
        .unwrap();
        assert_eq!(validator.validate(&unit_evidence_link), Ok(()));

        let outcome_evidence_link = cultureops_application::CrossDomainLink::new(
            cultureops_application::CrossDomainRelation::ProtocolOutcomeEvidence,
            ApplicationReference::from_versioned(
                ApplicationReferenceKind::LaboratoryProtocolStepOutcome,
                "OUT-LAB",
                3,
            )
            .unwrap(),
            ApplicationReference::from_versioned(
                ApplicationReferenceKind::LaboratoryMeasurement,
                "MEAS-LAB",
                3,
            )
            .unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(validator.validate(&outcome_evidence_link), Ok(()));

        let observation_ref = ApplicationReference::from_versioned(
            ApplicationReferenceKind::MycologyObservation,
            "OBS-LAB",
            3,
        )
        .unwrap();
        let observation_event_link = cultureops_application::CrossDomainLink::new(
            cultureops_application::CrossDomainRelation::ObservationOfBiologicalEvent,
            observation_ref.clone(),
            ApplicationReference::from_versioned(
                ApplicationReferenceKind::MycologyBiologicalEvent,
                "EV-LAB",
                3,
            )
            .unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(validator.validate(&observation_event_link), Ok(()));

        let unit_observation_evidence_link = cultureops_application::CrossDomainLink::new(
            cultureops_application::CrossDomainRelation::ExperimentUnitEvidence,
            ApplicationReference::from_versioned(
                ApplicationReferenceKind::LaboratoryExperimentalUnit,
                "UNIT-LAB",
                3,
            )
            .unwrap(),
            observation_ref.clone(),
            Some(
                ApplicationReference::from_versioned(
                    ApplicationReferenceKind::LaboratoryExperiment,
                    "EXP-LAB",
                    3,
                )
                .unwrap(),
            ),
        )
        .unwrap();
        assert_eq!(validator.validate(&unit_observation_evidence_link), Ok(()));

        let outcome_observation_evidence_link = cultureops_application::CrossDomainLink::new(
            cultureops_application::CrossDomainRelation::ProtocolOutcomeEvidence,
            ApplicationReference::from_versioned(
                ApplicationReferenceKind::LaboratoryProtocolStepOutcome,
                "OUT-LAB",
                3,
            )
            .unwrap(),
            observation_ref,
            None,
        )
        .unwrap();
        assert_eq!(
            validator.validate(&outcome_observation_evidence_link),
            Ok(())
        );

        let reference = ApplicationReference::from_versioned(
            ApplicationReferenceKind::LaboratoryMeasurement,
            "MEAS-LAB",
            3,
        )
        .unwrap();
        assert_eq!(
            resolver.resolve(&reference),
            Ok(ResolvedApplicationReference::LaboratoryMeasurement {
                target: ResolvedBiologicalTarget::Sample(
                    VersionedReference::from_versioned("SMP-LAB", 3).unwrap(),
                ),
                culture: VersionedReference::new("CUL-LAB").unwrap(),
            })
        );

        let experiment = ApplicationReference::from_versioned(
            ApplicationReferenceKind::LaboratoryExperiment,
            "EXP-LAB",
            3,
        )
        .unwrap();
        assert_eq!(
            resolver.resolve(&experiment),
            Ok(ResolvedApplicationReference::LaboratoryExperiment)
        );

        let unit = ApplicationReference::from_versioned(
            ApplicationReferenceKind::LaboratoryExperimentalUnit,
            "UNIT-LAB",
            3,
        )
        .unwrap();
        let expected_target = ResolvedBiologicalTarget::Sample(
            VersionedReference::from_versioned("SMP-LAB", 3).unwrap(),
        );
        let expected_culture = VersionedReference::new("CUL-LAB").unwrap();
        assert_eq!(
            resolver.resolve(&unit),
            Ok(ResolvedApplicationReference::LaboratoryExperimentalUnit {
                experiment: VersionedReference::from_versioned("EXP-LAB", 3).unwrap(),
                target: expected_target.clone(),
                culture: expected_culture.clone(),
            })
        );

        let outcome = ApplicationReference::from_versioned(
            ApplicationReferenceKind::LaboratoryProtocolStepOutcome,
            "OUT-LAB",
            3,
        )
        .unwrap();
        assert_eq!(
            resolver.resolve(&outcome),
            Ok(
                ResolvedApplicationReference::LaboratoryProtocolStepOutcome {
                    experiment: VersionedReference::from_versioned("EXP-LAB", 3).unwrap(),
                    target: expected_target,
                    culture: expected_culture,
                }
            )
        );
    }
}
