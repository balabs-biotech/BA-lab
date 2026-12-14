//! Mycology-backed resolver for normalized cross-domain relationship checks.

use cultureops_application::{
    ApplicationReference, ApplicationReferenceKind, CrossDomainLinkValidationError,
    CrossDomainReferenceResolver, ResolvedApplicationReference, ResolvedBiologicalTarget,
};
use cultureops_kernel::VersionedReference;
use cultureops_mycology::{
    CultureId, EventId, MycologyCultureRegister, MycologyEventLog, MycologyObservationRegister,
    MycologySampleRegister, ObservationId, ObservationTarget, SampleId,
};

/// Resolves Mycology-owned references for Application relationship validation.
///
/// Laboratory-owned references are deliberately left to a separate adapter.
/// This resolver checks existence and normalizes biological ownership; it does
/// not grant authorization.
pub struct MycologyCrossDomainReferenceResolver<'a> {
    cultures: &'a MycologyCultureRegister,
    samples: &'a MycologySampleRegister,
    events: &'a MycologyEventLog,
    observations: &'a MycologyObservationRegister,
}

impl<'a> MycologyCrossDomainReferenceResolver<'a> {
    pub fn new(
        cultures: &'a MycologyCultureRegister,
        samples: &'a MycologySampleRegister,
        events: &'a MycologyEventLog,
        observations: &'a MycologyObservationRegister,
    ) -> Self {
        Self {
            cultures,
            samples,
            events,
            observations,
        }
    }
}

impl CrossDomainReferenceResolver for MycologyCrossDomainReferenceResolver<'_> {
    fn resolve(
        &self,
        reference: &ApplicationReference,
    ) -> Result<ResolvedApplicationReference, CrossDomainLinkValidationError> {
        match reference.kind() {
            ApplicationReferenceKind::MycologyCulture => {
                let id = CultureId::parse(reference.reference().as_str())
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                let culture = self
                    .cultures
                    .culture(&id)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                Ok(
                    ResolvedApplicationReference::BiologicalCultureWithMaterial {
                        reference: reference.reference().clone(),
                        material: VersionedReference::from_versioned(
                            culture.material_id.as_str(),
                            culture.material_id.contract_version(),
                        )
                        .map_err(|_| CrossDomainLinkValidationError::Unavailable)?,
                    },
                )
            }
            ApplicationReferenceKind::MycologySample => {
                let id = SampleId::parse(reference.reference().as_str())
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                let sample = self
                    .samples
                    .sample(&id)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                Ok(ResolvedApplicationReference::BiologicalSample {
                    reference: reference.reference().clone(),
                    culture: VersionedReference::new(sample.culture_id().as_str())
                        .map_err(|_| CrossDomainLinkValidationError::Unavailable)?,
                })
            }
            ApplicationReferenceKind::MycologyBiologicalEvent => {
                let id = EventId::parse(reference.reference().as_str())
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                let event = self
                    .events
                    .event(&id)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                Ok(ResolvedApplicationReference::BiologicalEvent {
                    culture: VersionedReference::new(event.culture_id().as_str())
                        .map_err(|_| CrossDomainLinkValidationError::Unavailable)?,
                })
            }
            ApplicationReferenceKind::MycologyObservation => {
                let id = ObservationId::parse(reference.reference().as_str())
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                let observation = self
                    .observations
                    .observation(&id)
                    .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                let (target, culture_id) = match observation.target() {
                    ObservationTarget::Culture(culture_id) => (
                        ResolvedBiologicalTarget::Culture(
                            VersionedReference::new(culture_id.as_str())
                                .map_err(|_| CrossDomainLinkValidationError::Unavailable)?,
                        ),
                        culture_id,
                    ),
                    ObservationTarget::Sample(sample_id) => {
                        let sample = self
                            .samples
                            .sample(sample_id)
                            .map_err(|_| CrossDomainLinkValidationError::ReferenceNotFound)?;
                        (
                            ResolvedBiologicalTarget::Sample(
                                VersionedReference::new(sample_id.as_str())
                                    .map_err(|_| CrossDomainLinkValidationError::Unavailable)?,
                            ),
                            sample.culture_id(),
                        )
                    }
                };
                Ok(ResolvedApplicationReference::BiologicalObservation {
                    target,
                    culture: VersionedReference::new(culture_id.as_str())
                        .map_err(|_| CrossDomainLinkValidationError::Unavailable)?,
                })
            }
            _ => Err(CrossDomainLinkValidationError::Unavailable),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_application::{
        validate_cross_domain_link_relationship, CrossDomainLinkValidator,
    };
    use cultureops_mycology::{
        BiologicalCatalog, CultureEvent, CultureEventKind, CultureRecord, EventId,
        MaterialReference, MycologyCultureRegister, MycologyEventLog, MycologyObservationRegister,
        MycologySampleRegister, ObservationKind, ObservationRecord, SampleRecord, Species,
        SpeciesId, Strain, StrainId,
    };

    struct Fixture {
        cultures: MycologyCultureRegister,
        samples: MycologySampleRegister,
        events: MycologyEventLog,
        observations: MycologyObservationRegister,
    }

    impl Fixture {
        fn new() -> Self {
            Self::with_material_reference(MaterialReference::new("MAT-OPAQUE").unwrap())
        }

        fn with_material_reference(material_reference: MaterialReference) -> Self {
            let species_id = SpeciesId::parse("SP-LINK").unwrap();
            let strain_id = StrainId::parse("ST-LINK").unwrap();
            let catalog = BiologicalCatalog::new(
                vec![Species {
                    id: species_id.clone(),
                    scientific_name: "Pleurotus ostreatus".to_owned(),
                }],
                vec![Strain {
                    id: StrainId::parse("ST-LINK").unwrap(),
                    species_id,
                    designation: "BA-LINK".to_owned(),
                }],
            )
            .unwrap();
            let cultures = MycologyCultureRegister::new(
                catalog,
                vec![CultureRecord {
                    id: CultureId::parse("CUL-LINK").unwrap(),
                    strain_id,
                    material_id: material_reference,
                    parent_id: None,
                    generation: 0,
                }],
            )
            .unwrap();
            let samples = MycologySampleRegister::new(
                vec![SampleRecord::new(
                    SampleId::parse("SMP-LINK").unwrap(),
                    CultureId::parse("CUL-LINK").unwrap(),
                    None,
                    10,
                )],
                &cultures,
            )
            .unwrap();
            let events = MycologyEventLog::new(
                vec![CultureEvent::new(
                    EventId::parse("EV-LINK").unwrap(),
                    CultureId::parse("CUL-LINK").unwrap(),
                    CultureEventKind::Created,
                    20,
                    None,
                )
                .unwrap()],
                &cultures,
            )
            .unwrap();
            let observations = MycologyObservationRegister::new(
                vec![
                    ObservationRecord::new(
                        ObservationId::parse("OBS-CULTURE").unwrap(),
                        ObservationTarget::Culture(CultureId::parse("CUL-LINK").unwrap()),
                        ObservationKind::Morphology,
                        "white mycelium",
                        30,
                        None,
                    )
                    .unwrap(),
                    ObservationRecord::new(
                        ObservationId::parse("OBS-SAMPLE").unwrap(),
                        ObservationTarget::Sample(SampleId::parse("SMP-LINK").unwrap()),
                        ObservationKind::Morphology,
                        "dense mycelium",
                        40,
                        None,
                    )
                    .unwrap(),
                ],
                &cultures,
                &samples,
            )
            .unwrap();
            Self {
                cultures,
                samples,
                events,
                observations,
            }
        }

        fn resolver(&self) -> MycologyCrossDomainReferenceResolver<'_> {
            MycologyCrossDomainReferenceResolver::new(
                &self.cultures,
                &self.samples,
                &self.events,
                &self.observations,
            )
        }
    }

    fn reference(kind: ApplicationReferenceKind, id: &str) -> ApplicationReference {
        ApplicationReference::new(kind, id).unwrap()
    }

    #[test]
    fn resolves_culture_and_sample_references_with_their_biological_owner() {
        let fixture = Fixture::new();
        let resolver = fixture.resolver();

        assert!(matches!(
            resolver.resolve(&reference(
                ApplicationReferenceKind::MycologyCulture,
                "CUL-LINK"
            )),
            Ok(ResolvedApplicationReference::BiologicalCultureWithMaterial { .. })
        ));
        assert_eq!(
            resolver.resolve(&reference(
                ApplicationReferenceKind::MycologySample,
                "SMP-LINK"
            )),
            Ok(ResolvedApplicationReference::BiologicalSample {
                reference: VersionedReference::new("SMP-LINK").unwrap(),
                culture: VersionedReference::new("CUL-LINK").unwrap(),
            })
        );
    }

    #[test]
    fn resolves_culture_material_reference_without_losing_contract_version() {
        let fixture = Fixture::with_material_reference(
            MaterialReference::from_versioned("MAT-OPAQUE", 2).unwrap(),
        );
        let resolver = fixture.resolver();

        match resolver.resolve(&reference(
            ApplicationReferenceKind::MycologyCulture,
            "CUL-LINK",
        )) {
            Ok(
                ResolvedApplicationReference::BiologicalCultureWithMaterial { material, .. },
            ) => {
                assert_eq!(material.as_str(), "MAT-OPAQUE");
                assert_eq!(material.contract_version(), 2);
            }
            other => panic!("expected a resolved biological culture, got {other:?}"),
        }
    }

    #[test]
    fn resolves_event_and_observation_to_the_same_culture() {
        let fixture = Fixture::new();
        let resolver = fixture.resolver();
        let observation = reference(ApplicationReferenceKind::MycologyObservation, "OBS-CULTURE");
        let event = reference(ApplicationReferenceKind::MycologyBiologicalEvent, "EV-LINK");
        let link = cultureops_application::CrossDomainLink::new(
            cultureops_application::CrossDomainRelation::ObservationOfBiologicalEvent,
            observation,
            event,
            None,
        )
        .unwrap();

        assert_eq!(
            validate_cross_domain_link_relationship(&resolver, &link),
            Ok(())
        );
    }

    #[test]
    fn resolver_backed_validator_accepts_sample_observation_of_its_culture_event() {
        let fixture = Fixture::new();
        let resolver = fixture.resolver();
        let validator = crate::ResolvedCrossDomainLinkValidator::new(&resolver);
        let link = cultureops_application::CrossDomainLink::new(
            cultureops_application::CrossDomainRelation::ObservationOfBiologicalEvent,
            reference(ApplicationReferenceKind::MycologyObservation, "OBS-SAMPLE"),
            reference(ApplicationReferenceKind::MycologyBiologicalEvent, "EV-LINK"),
            None,
        )
        .unwrap();

        assert_eq!(validator.validate(&link), Ok(()));
    }

    #[test]
    fn sample_observation_of_a_missing_event_is_rejected_as_target_not_found() {
        let fixture = Fixture::new();
        let resolver = fixture.resolver();
        let validator = crate::ResolvedCrossDomainLinkValidator::new(&resolver);
        let link = cultureops_application::CrossDomainLink::new(
            cultureops_application::CrossDomainRelation::ObservationOfBiologicalEvent,
            reference(ApplicationReferenceKind::MycologyObservation, "OBS-SAMPLE"),
            reference(
                ApplicationReferenceKind::MycologyBiologicalEvent,
                "EV-MISSING",
            ),
            None,
        )
        .unwrap();

        assert_eq!(
            validator.validate(&link),
            Err(CrossDomainLinkValidationError::TargetNotFound)
        );
    }

    #[test]
    fn sample_observation_keeps_sample_identity_and_normalizes_its_culture() {
        let fixture = Fixture::new();
        let resolved = fixture
            .resolver()
            .resolve(&reference(
                ApplicationReferenceKind::MycologyObservation,
                "OBS-SAMPLE",
            ))
            .unwrap();

        assert_eq!(
            resolved,
            ResolvedApplicationReference::BiologicalObservation {
                target: ResolvedBiologicalTarget::Sample(
                    VersionedReference::new("SMP-LINK").unwrap()
                ),
                culture: VersionedReference::new("CUL-LINK").unwrap(),
            }
        );
    }

    #[test]
    fn resolver_backed_validator_accepts_a_sample_owned_by_the_event_culture() {
        let fixture = Fixture::new();
        let resolver = fixture.resolver();
        let validator = crate::ResolvedCrossDomainLinkValidator::new(&resolver);
        let link = cultureops_application::CrossDomainLink::new(
            cultureops_application::CrossDomainRelation::EventSampleOrigin,
            reference(ApplicationReferenceKind::MycologyBiologicalEvent, "EV-LINK"),
            reference(ApplicationReferenceKind::MycologySample, "SMP-LINK"),
            None,
        )
        .unwrap();

        assert_eq!(validator.validate(&link), Ok(()));
    }

    #[test]
    fn resolver_backed_validator_reports_a_missing_event_as_source_not_found() {
        let fixture = Fixture::new();
        let resolver = fixture.resolver();
        let validator = crate::ResolvedCrossDomainLinkValidator::new(&resolver);
        let link = cultureops_application::CrossDomainLink::new(
            cultureops_application::CrossDomainRelation::EventSampleOrigin,
            reference(
                ApplicationReferenceKind::MycologyBiologicalEvent,
                "EV-MISSING",
            ),
            reference(ApplicationReferenceKind::MycologySample, "SMP-LINK"),
            None,
        )
        .unwrap();

        assert_eq!(
            validator.validate(&link),
            Err(CrossDomainLinkValidationError::SourceNotFound)
        );
    }

    #[test]
    fn resolver_backed_validator_reports_a_missing_sample_as_target_not_found() {
        let fixture = Fixture::new();
        let resolver = fixture.resolver();
        let validator = crate::ResolvedCrossDomainLinkValidator::new(&resolver);
        let link = cultureops_application::CrossDomainLink::new(
            cultureops_application::CrossDomainRelation::EventSampleOrigin,
            reference(ApplicationReferenceKind::MycologyBiologicalEvent, "EV-LINK"),
            reference(ApplicationReferenceKind::MycologySample, "SMP-MISSING"),
            None,
        )
        .unwrap();

        assert_eq!(
            validator.validate(&link),
            Err(CrossDomainLinkValidationError::TargetNotFound)
        );
    }

    #[test]
    fn reports_unknown_mycology_references_without_claiming_unavailability() {
        let fixture = Fixture::new();
        assert_eq!(
            fixture.resolver().resolve(&reference(
                ApplicationReferenceKind::MycologyBiologicalEvent,
                "EV-MISSING"
            )),
            Err(CrossDomainLinkValidationError::ReferenceNotFound)
        );
    }

    #[test]
    fn leaves_laboratory_owned_references_to_the_laboratory_adapter() {
        let fixture = Fixture::new();
        assert_eq!(
            fixture.resolver().resolve(&reference(
                ApplicationReferenceKind::LaboratoryMeasurement,
                "MEAS-1"
            )),
            Err(CrossDomainLinkValidationError::Unavailable)
        );
    }
}
