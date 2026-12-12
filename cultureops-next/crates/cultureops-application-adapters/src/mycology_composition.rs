//! Root composition for Mycology's cultures, events, and sample provenance.

use cultureops_application::{
    validate_cross_domain_link_relationship, ApplicationReference, ApplicationReferenceKind,
    CrossDomainLink, CrossDomainLinkError, CrossDomainLinkRegister, CrossDomainLinkValidationError,
    CrossDomainRelation, MaterialCatalogResolver,
};
use cultureops_mycology::{
    BiologicalCatalog, CultureEvent, CultureId, CultureRecord, EventId, MycologyCultureRegister,
    MycologyEventLog, MycologyEventLogError, MycologyObservationRegister,
    MycologyObservationRegisterError, MycologySampleRegister, MycologySampleRegisterError,
    ObservationId, ObservationRecord, ObservationTarget, SampleId, SampleRecord,
};

use crate::{build_validated_mycology_culture_register, CultureCompositionError};

/// A biological event or qualitative observation in a culture's unified history.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MycologyTimelineEntry<'a> {
    Event(&'a CultureEvent),
    Observation(&'a ObservationRecord),
}

impl MycologyTimelineEntry<'_> {
    /// Returns the event time and stable domain identifier for chronological presentation.
    pub fn timestamp_and_id(&self) -> (i64, &str) {
        match self {
            Self::Event(event) => (event.occurred_at(), event.id().as_str()),
            Self::Observation(observation) => {
                (observation.observed_at(), observation.id().as_str())
            }
        }
    }
}

/// A validated Mycology aggregate set sharing one biological culture register.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MycologyComposition {
    cultures: MycologyCultureRegister,
    events: MycologyEventLog,
    samples: MycologySampleRegister,
    observations: MycologyObservationRegister,
}

impl MycologyComposition {
    pub fn cultures(&self) -> &MycologyCultureRegister {
        &self.cultures
    }

    pub fn events(&self) -> &MycologyEventLog {
        &self.events
    }

    pub fn event(&self, id: &EventId) -> Result<&CultureEvent, MycologyEventLogError> {
        self.events.event(id)
    }

    pub fn samples(&self) -> &MycologySampleRegister {
        &self.samples
    }

    pub fn observations(&self) -> &MycologyObservationRegister {
        &self.observations
    }

    /// Returns the culture event timeline in chronological order.
    pub fn events_for_culture(&self, culture_id: &CultureId) -> Vec<&CultureEvent> {
        self.events.for_culture(culture_id)
    }

    /// Returns samples collected from a culture in chronological order.
    pub fn samples_for_culture(&self, culture_id: &CultureId) -> Vec<&SampleRecord> {
        self.samples.samples_for_culture(culture_id)
    }

    /// Returns observations for a biological target in chronological order.
    pub fn observations_for_target(&self, target: &ObservationTarget) -> Vec<&ObservationRecord> {
        self.observations.for_target(target)
    }

    /// Returns observations attached to a culture or any sample originating from it.
    pub fn observations_for_culture(&self, culture_id: &CultureId) -> Vec<&ObservationRecord> {
        let sample_ids = self
            .samples
            .samples_for_culture(culture_id)
            .into_iter()
            .map(|sample| sample.id())
            .collect::<Vec<_>>();
        let mut observations = self
            .observations
            .observations()
            .iter()
            .filter(|observation| match observation.target() {
                ObservationTarget::Culture(target_culture) => target_culture == culture_id,
                ObservationTarget::Sample(target_sample) => sample_ids.contains(&target_sample),
            })
            .collect::<Vec<_>>();
        observations.sort_by_key(|observation| observation.observed_at());
        observations
    }

    /// Returns culture events and observations (including sample observations) in one timeline.
    ///
    /// Entries with the same timestamp retain event-first, then observation order.
    pub fn timeline_for_culture(&self, culture_id: &CultureId) -> Vec<MycologyTimelineEntry<'_>> {
        let mut timeline = self
            .events_for_culture(culture_id)
            .into_iter()
            .map(MycologyTimelineEntry::Event)
            .chain(
                self.observations_for_culture(culture_id)
                    .into_iter()
                    .map(MycologyTimelineEntry::Observation),
            )
            .collect::<Vec<_>>();
        timeline.sort_by_key(|entry| entry.timestamp_and_id().0);
        timeline
    }

    pub fn sample(&self, id: &SampleId) -> Result<&SampleRecord, MycologySampleRegisterError> {
        self.samples.sample(id)
    }

    pub fn observation(
        &self,
        id: &ObservationId,
    ) -> Result<&ObservationRecord, MycologyObservationRegisterError> {
        self.observations.observation(id)
    }

    /// Builds a unique, validated register of observation-to-event associations.
    ///
    /// Each association is checked against the owning Mycology registers before
    /// duplicate detection is applied to the complete collection.
    pub fn build_observation_event_links(
        &self,
        associations: Vec<(ObservationId, EventId)>,
    ) -> Result<CrossDomainLinkRegister, MycologyObservationEventLinkError> {
        let resolver = crate::MycologyCrossDomainReferenceResolver::new(
            &self.cultures,
            &self.samples,
            &self.events,
            &self.observations,
        );
        let mut links = Vec::with_capacity(associations.len());

        for (observation_id, event_id) in associations {
            let source = ApplicationReference::new(
                ApplicationReferenceKind::MycologyObservation,
                observation_id.as_str(),
            )
            .map_err(|_| MycologyObservationEventLinkError::InvalidReference)?;
            let target = ApplicationReference::new(
                ApplicationReferenceKind::MycologyBiologicalEvent,
                event_id.as_str(),
            )
            .map_err(|_| MycologyObservationEventLinkError::InvalidReference)?;
            let link = CrossDomainLink::new(
                CrossDomainRelation::ObservationOfBiologicalEvent,
                source,
                target,
                None,
            )
            .map_err(|_| MycologyObservationEventLinkError::InvalidLink)?;
            validate_cross_domain_link_relationship(&resolver, &link)
                .map_err(MycologyObservationEventLinkError::Relationship)?;
            links.push(link);
        }

        CrossDomainLinkRegister::new(links).map_err(|error| match error {
            CrossDomainLinkError::DuplicateLink => MycologyObservationEventLinkError::DuplicateLink,
            _ => MycologyObservationEventLinkError::InvalidLink,
        })
    }

    /// Validates that an observation and event belong to the same biological culture.
    ///
    /// Sample observations are normalized through their owning sample before comparison.
    pub fn validate_observation_event_link(
        &self,
        observation_id: &ObservationId,
        event_id: &EventId,
    ) -> Result<(), CrossDomainLinkValidationError> {
        let source = ApplicationReference::new(
            ApplicationReferenceKind::MycologyObservation,
            observation_id.as_str(),
        )
        .map_err(|_| CrossDomainLinkValidationError::Unavailable)?;
        let target = ApplicationReference::new(
            ApplicationReferenceKind::MycologyBiologicalEvent,
            event_id.as_str(),
        )
        .map_err(|_| CrossDomainLinkValidationError::Unavailable)?;
        let link = CrossDomainLink::new(
            CrossDomainRelation::ObservationOfBiologicalEvent,
            source,
            target,
            None,
        )
        .map_err(|_| CrossDomainLinkValidationError::Unavailable)?;
        let resolver = crate::MycologyCrossDomainReferenceResolver::new(
            &self.cultures,
            &self.samples,
            &self.events,
            &self.observations,
        );

        validate_cross_domain_link_relationship(&resolver, &link)
    }
}

/// Errors raised while building validated observation-to-event associations.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MycologyObservationEventLinkError {
    InvalidReference,
    InvalidLink,
    DuplicateLink,
    Relationship(CrossDomainLinkValidationError),
}

/// Errors raised while constructing the validated Mycology composition root.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MycologyCompositionError {
    Cultures(CultureCompositionError),
    EventLog(MycologyEventLogError),
    Samples(MycologySampleRegisterError),
    Observations(MycologyObservationRegisterError),
}

/// Resolves Laboratory material references, then validates cultures, events, samples, and observations.
pub fn build_mycology_composition<R: MaterialCatalogResolver>(
    catalog: BiologicalCatalog,
    cultures: Vec<CultureRecord>,
    events: Vec<CultureEvent>,
    samples: Vec<SampleRecord>,
    observations: Vec<ObservationRecord>,
    resolver: &R,
) -> Result<MycologyComposition, MycologyCompositionError> {
    let cultures = build_validated_mycology_culture_register(catalog, cultures, resolver)
        .map_err(MycologyCompositionError::Cultures)?;
    let events =
        MycologyEventLog::new(events, &cultures).map_err(MycologyCompositionError::EventLog)?;
    let samples = MycologySampleRegister::new(samples, &cultures)
        .map_err(MycologyCompositionError::Samples)?;
    let observations = MycologyObservationRegister::new(observations, &cultures, &samples)
        .map_err(MycologyCompositionError::Observations)?;

    Ok(MycologyComposition {
        cultures,
        events,
        samples,
        observations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_application::{
        MaterialCatalogReference, MaterialCatalogResolution, MaterialCatalogResolver,
        ReferenceResolutionError, ReferenceResolutionStatus,
    };
    use cultureops_laboratory::{Material, MaterialCategory, MaterialRegister};
    use cultureops_mycology::{
        BiologicalCatalog, CultureEvent, CultureEventKind, CultureId, CultureRecord, EventId,
        MaterialReference, ObservationId, ObservationKind, ObservationTarget, SampleId,
        SampleRecord, Species, SpeciesId, Strain, StrainId,
    };

    struct CatalogResolver<'a>(&'a MaterialRegister);

    impl MaterialCatalogResolver for CatalogResolver<'_> {
        fn resolve(
            &self,
            reference: &MaterialCatalogReference,
        ) -> Result<MaterialCatalogResolution, ReferenceResolutionError> {
            let id = cultureops_laboratory::MaterialId::parse(reference.reference().as_str())
                .map_err(|_| ReferenceResolutionError::NotFound)?;
            let status = if self.0.material(&id).is_ok() {
                ReferenceResolutionStatus::Found
            } else {
                ReferenceResolutionStatus::NotFound
            };
            Ok(MaterialCatalogResolution::new(reference.clone(), status))
        }
    }

    fn catalog() -> BiologicalCatalog {
        BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-COMP").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-COMP").unwrap(),
                species_id: SpeciesId::parse("SP-COMP").unwrap(),
                designation: "BA-COMP".into(),
            }],
        )
        .unwrap()
    }

    fn culture() -> CultureRecord {
        CultureRecord {
            id: CultureId::parse("CUL-COMP").unwrap(),
            strain_id: StrainId::parse("ST-COMP").unwrap(),
            material_id: MaterialReference::new("MAT-COMP").unwrap(),
            parent_id: None,
            generation: 0,
        }
    }

    fn materials() -> MaterialRegister {
        MaterialRegister::new(vec![Material::new(
            "MAT-COMP",
            "Agar",
            MaterialCategory::CultureMedium,
        )
        .unwrap()])
        .unwrap()
    }

    fn sample(id: &str, culture: &str) -> SampleRecord {
        SampleRecord::new(
            SampleId::parse(id).unwrap(),
            CultureId::parse(culture).unwrap(),
            None,
            120,
        )
    }

    fn observation(id: &str, target: ObservationTarget) -> ObservationRecord {
        ObservationRecord::new(
            ObservationId::parse(id).unwrap(),
            target,
            ObservationKind::Morphology,
            "white mycelium",
            150,
            Some("operator-1".into()),
        )
        .unwrap()
    }

    fn event(id: &str, culture: &str) -> CultureEvent {
        CultureEvent::new(
            EventId::parse(id).unwrap(),
            CultureId::parse(culture).unwrap(),
            CultureEventKind::Created,
            100,
            Some("operator-1".into()),
        )
        .unwrap()
    }

    #[test]
    fn composition_returns_validated_cultures_and_their_event_log() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let composition = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![event("EV-COMP", "CUL-COMP")],
            vec![sample("SMP-COMP", "CUL-COMP")],
            vec![
                observation(
                    "OBS-CULTURE",
                    ObservationTarget::Culture(CultureId::parse("CUL-COMP").unwrap()),
                ),
                observation(
                    "OBS-SAMPLE",
                    ObservationTarget::Sample(SampleId::parse("SMP-COMP").unwrap()),
                ),
            ],
            &resolver,
        )
        .unwrap();

        assert!(composition
            .cultures()
            .culture(&CultureId::parse("CUL-COMP").unwrap())
            .is_ok());
        assert_eq!(composition.events().events().len(), 1);
        assert_eq!(composition.samples().samples().len(), 1);
        assert_eq!(composition.observations().observations().len(), 2);
    }

    #[test]
    fn composition_rejects_an_event_for_an_unknown_culture() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let result = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![event("EV-UNKNOWN", "CUL-MISSING")],
            vec![],
            vec![],
            &resolver,
        );

        assert!(matches!(
            result,
            Err(MycologyCompositionError::EventLog(
                cultureops_mycology::MycologyEventLogError::CultureNotFound { .. }
            ))
        ));
    }

    #[test]
    fn composition_rejects_duplicate_event_identifiers() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let result = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![event("EV-DUP", "CUL-COMP"), event("EV-DUP", "CUL-COMP")],
            vec![],
            vec![],
            &resolver,
        );

        assert_eq!(
            result,
            Err(MycologyCompositionError::EventLog(
                cultureops_mycology::MycologyEventLogError::DuplicateEventId
            ))
        );
    }

    #[test]
    fn composition_rejects_a_sample_for_an_unknown_culture() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let result = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![],
            vec![sample("SMP-UNKNOWN", "CUL-MISSING")],
            vec![],
            &resolver,
        );

        assert!(matches!(
            result,
            Err(MycologyCompositionError::Samples(
                cultureops_mycology::MycologySampleRegisterError::CultureNotFound { .. }
            ))
        ));
    }

    #[test]
    fn composition_rejects_duplicate_sample_identifiers() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let result = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![],
            vec![sample("SMP-DUP", "CUL-COMP"), sample("SMP-DUP", "CUL-COMP")],
            vec![],
            &resolver,
        );

        assert_eq!(
            result,
            Err(MycologyCompositionError::Samples(
                cultureops_mycology::MycologySampleRegisterError::DuplicateSampleId
            ))
        );
    }
    #[test]
    fn composition_rejects_an_observation_for_an_unknown_sample() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let result = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![],
            vec![],
            vec![observation(
                "OBS-UNKNOWN",
                ObservationTarget::Sample(SampleId::parse("SMP-MISSING").unwrap()),
            )],
            &resolver,
        );
        assert!(matches!(
            result,
            Err(MycologyCompositionError::Observations(
                MycologyObservationRegisterError::SampleNotFound { .. }
            ))
        ));
    }

    #[test]
    fn composition_rejects_duplicate_observation_identifiers() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let target = ObservationTarget::Culture(CultureId::parse("CUL-COMP").unwrap());
        let result = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![],
            vec![],
            vec![
                observation("OBS-DUP", target.clone()),
                observation("OBS-DUP", target),
            ],
            &resolver,
        );
        assert_eq!(
            result,
            Err(MycologyCompositionError::Observations(
                MycologyObservationRegisterError::DuplicateObservationId
            ))
        );
    }
    #[test]
    fn composition_rejects_a_sample_with_a_missing_parent() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let child = SampleRecord::new(
            SampleId::parse("SMP-CHILD").unwrap(),
            CultureId::parse("CUL-COMP").unwrap(),
            Some(SampleId::parse("SMP-MISSING").unwrap()),
            160,
        );
        let result = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![],
            vec![child],
            vec![],
            &resolver,
        );

        assert_eq!(
            result,
            Err(MycologyCompositionError::Samples(
                MycologySampleRegisterError::ParentNotFound {
                    sample: SampleId::parse("SMP-CHILD").unwrap(),
                    parent: SampleId::parse("SMP-MISSING").unwrap(),
                }
            ))
        );
    }

    #[test]
    fn composition_rejects_a_sample_lineage_cycle() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let samples = vec![
            SampleRecord::new(
                SampleId::parse("SMP-A").unwrap(),
                CultureId::parse("CUL-COMP").unwrap(),
                Some(SampleId::parse("SMP-B").unwrap()),
                160,
            ),
            SampleRecord::new(
                SampleId::parse("SMP-B").unwrap(),
                CultureId::parse("CUL-COMP").unwrap(),
                Some(SampleId::parse("SMP-A").unwrap()),
                170,
            ),
        ];
        let result = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![],
            samples,
            vec![],
            &resolver,
        );

        assert_eq!(
            result,
            Err(MycologyCompositionError::Samples(
                MycologySampleRegisterError::LineageCycle
            ))
        );
    }

    #[test]
    fn composition_rejects_a_sample_parent_owned_by_another_culture() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let child_culture = CultureRecord {
            id: CultureId::parse("CUL-CHILD").unwrap(),
            strain_id: StrainId::parse("ST-COMP").unwrap(),
            material_id: MaterialReference::new("MAT-COMP").unwrap(),
            parent_id: Some(CultureId::parse("CUL-COMP").unwrap()),
            generation: 1,
        };
        let samples = vec![
            SampleRecord::new(
                SampleId::parse("SMP-PARENT").unwrap(),
                CultureId::parse("CUL-COMP").unwrap(),
                None,
                150,
            ),
            SampleRecord::new(
                SampleId::parse("SMP-CHILD").unwrap(),
                CultureId::parse("CUL-CHILD").unwrap(),
                Some(SampleId::parse("SMP-PARENT").unwrap()),
                160,
            ),
        ];
        let result = build_mycology_composition(
            catalog(),
            vec![culture(), child_culture],
            vec![],
            samples,
            vec![],
            &resolver,
        );

        assert_eq!(
            result,
            Err(MycologyCompositionError::Samples(
                MycologySampleRegisterError::ParentCultureMismatch {
                    sample: SampleId::parse("SMP-CHILD").unwrap(),
                    parent: SampleId::parse("SMP-PARENT").unwrap(),
                }
            ))
        );
    }

    #[test]
    fn composition_exposes_ordered_timelines_for_culture_sample_and_observation() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let target = ObservationTarget::Culture(CultureId::parse("CUL-COMP").unwrap());
        let composition = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![
                event("EV-LATE", "CUL-COMP"),
                CultureEvent::new(
                    EventId::parse("EV-EARLY").unwrap(),
                    CultureId::parse("CUL-COMP").unwrap(),
                    CultureEventKind::Created,
                    50,
                    Some("operator-1".into()),
                )
                .unwrap(),
            ],
            vec![
                SampleRecord::new(
                    SampleId::parse("SMP-LATE").unwrap(),
                    CultureId::parse("CUL-COMP").unwrap(),
                    None,
                    140,
                ),
                SampleRecord::new(
                    SampleId::parse("SMP-EARLY").unwrap(),
                    CultureId::parse("CUL-COMP").unwrap(),
                    None,
                    110,
                ),
            ],
            vec![
                observation("OBS-LATE", target.clone()),
                ObservationRecord::new(
                    ObservationId::parse("OBS-EARLY").unwrap(),
                    target.clone(),
                    ObservationKind::Morphology,
                    "early growth",
                    120,
                    Some("operator-1".into()),
                )
                .unwrap(),
            ],
            &resolver,
        )
        .unwrap();

        assert_eq!(
            composition
                .events_for_culture(&CultureId::parse("CUL-COMP").unwrap())
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            vec!["EV-EARLY", "EV-LATE"]
        );
        assert_eq!(
            composition
                .samples_for_culture(&CultureId::parse("CUL-COMP").unwrap())
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            vec!["SMP-EARLY", "SMP-LATE"]
        );
        assert_eq!(
            composition
                .observations_for_target(&target)
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            vec!["OBS-EARLY", "OBS-LATE"]
        );
    }

    #[test]
    fn composition_returns_one_chronological_observation_timeline_for_a_culture_and_its_samples() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let culture_id = CultureId::parse("CUL-COMP").unwrap();
        let sample_id = SampleId::parse("SMP-COMP").unwrap();
        let composition = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![],
            vec![SampleRecord::new(
                sample_id.clone(),
                culture_id.clone(),
                None,
                100,
            )],
            vec![
                ObservationRecord::new(
                    ObservationId::parse("OBS-CULTURE").unwrap(),
                    ObservationTarget::Culture(culture_id.clone()),
                    ObservationKind::Morphology,
                    "culture observation",
                    140,
                    Some("operator-1".into()),
                )
                .unwrap(),
                ObservationRecord::new(
                    ObservationId::parse("OBS-SAMPLE").unwrap(),
                    ObservationTarget::Sample(sample_id),
                    ObservationKind::Morphology,
                    "sample observation",
                    150,
                    Some("operator-1".into()),
                )
                .unwrap(),
            ],
            &resolver,
        )
        .unwrap();

        assert_eq!(
            composition
                .observations_for_culture(&culture_id)
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            vec!["OBS-CULTURE", "OBS-SAMPLE"]
        );
    }
    #[test]
    fn composition_merges_culture_events_and_observations_into_one_chronological_timeline() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let culture_id = CultureId::parse("CUL-COMP").unwrap();
        let composition = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![CultureEvent::new(
                EventId::parse("EV-LATE").unwrap(),
                culture_id.clone(),
                CultureEventKind::Created,
                300,
                Some("operator-1".into()),
            )
            .unwrap()],
            vec![],
            vec![
                ObservationRecord::new(
                    ObservationId::parse("OBS-EARLY").unwrap(),
                    ObservationTarget::Culture(culture_id.clone()),
                    ObservationKind::Morphology,
                    "early",
                    100,
                    Some("operator-1".into()),
                )
                .unwrap(),
                ObservationRecord::new(
                    ObservationId::parse("OBS-MIDDLE").unwrap(),
                    ObservationTarget::Culture(culture_id.clone()),
                    ObservationKind::Morphology,
                    "middle",
                    200,
                    Some("operator-1".into()),
                )
                .unwrap(),
            ],
            &resolver,
        )
        .unwrap();

        assert_eq!(
            composition
                .timeline_for_culture(&culture_id)
                .iter()
                .map(|entry| entry.timestamp_and_id())
                .collect::<Vec<_>>(),
            vec![(100, "OBS-EARLY"), (200, "OBS-MIDDLE"), (300, "EV-LATE")]
        );
    }

    #[test]
    fn unified_timeline_includes_sample_observations_and_keeps_events_first_on_ties() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let culture_id = CultureId::parse("CUL-COMP").unwrap();
        let sample_id = SampleId::parse("SMP-COMP").unwrap();
        let composition = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![CultureEvent::new(
                EventId::parse("EV-SAME").unwrap(),
                culture_id.clone(),
                CultureEventKind::Created,
                200,
                Some("operator-1".into()),
            )
            .unwrap()],
            vec![SampleRecord::new(
                sample_id.clone(),
                culture_id.clone(),
                None,
                150,
            )],
            vec![
                ObservationRecord::new(
                    ObservationId::parse("OBS-SAMPLE").unwrap(),
                    ObservationTarget::Sample(sample_id),
                    ObservationKind::Morphology,
                    "sample observation",
                    200,
                    Some("operator-1".into()),
                )
                .unwrap(),
                ObservationRecord::new(
                    ObservationId::parse("OBS-CULTURE").unwrap(),
                    ObservationTarget::Culture(culture_id.clone()),
                    ObservationKind::Morphology,
                    "culture observation",
                    100,
                    Some("operator-1".into()),
                )
                .unwrap(),
            ],
            &resolver,
        )
        .unwrap();

        let timeline = composition.timeline_for_culture(&culture_id);
        assert_eq!(timeline.len(), 3);
        assert!(
            matches!(timeline[0], MycologyTimelineEntry::Observation(item) if item.id().as_str() == "OBS-CULTURE")
        );
        assert!(
            matches!(timeline[1], MycologyTimelineEntry::Event(item) if item.id().as_str() == "EV-SAME")
        );
        assert!(
            matches!(timeline[2], MycologyTimelineEntry::Observation(item) if item.id().as_str() == "OBS-SAMPLE")
        );
    }

    #[test]
    fn composition_validates_observation_event_links_through_owner_resolvers() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let sample_id = SampleId::parse("SMP-COMP").unwrap();
        let composition = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![event("EV-COMP", "CUL-COMP")],
            vec![sample("SMP-COMP", "CUL-COMP")],
            vec![observation(
                "OBS-SAMPLE",
                ObservationTarget::Sample(sample_id),
            )],
            &resolver,
        )
        .unwrap();

        assert_eq!(
            composition.validate_observation_event_link(
                &ObservationId::parse("OBS-SAMPLE").unwrap(),
                &EventId::parse("EV-COMP").unwrap(),
            ),
            Ok(())
        );
    }

    #[test]
    fn composition_rejects_observation_event_links_across_different_cultures() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let other_culture = CultureRecord {
            id: CultureId::parse("CUL-OTHER").unwrap(),
            strain_id: StrainId::parse("ST-COMP").unwrap(),
            material_id: MaterialReference::new("MAT-COMP").unwrap(),
            parent_id: Some(CultureId::parse("CUL-COMP").unwrap()),
            generation: 1,
        };
        let composition = build_mycology_composition(
            catalog(),
            vec![culture(), other_culture],
            vec![event("EV-COMP", "CUL-COMP")],
            vec![sample("SMP-OTHER", "CUL-OTHER")],
            vec![observation(
                "OBS-OTHER",
                ObservationTarget::Sample(SampleId::parse("SMP-OTHER").unwrap()),
            )],
            &resolver,
        )
        .unwrap();

        assert_eq!(
            composition.validate_observation_event_link(
                &ObservationId::parse("OBS-OTHER").unwrap(),
                &EventId::parse("EV-COMP").unwrap(),
            ),
            Err(CrossDomainLinkValidationError::RelationshipMismatch)
        );
    }

    #[test]
    fn composition_builds_queryable_observation_event_association_register() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let composition = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![
                event("EV-FIRST", "CUL-COMP"),
                event("EV-SECOND", "CUL-COMP"),
            ],
            vec![],
            vec![
                observation(
                    "OBS-FIRST",
                    ObservationTarget::Culture(CultureId::parse("CUL-COMP").unwrap()),
                ),
                observation(
                    "OBS-SECOND",
                    ObservationTarget::Culture(CultureId::parse("CUL-COMP").unwrap()),
                ),
            ],
            &resolver,
        )
        .unwrap();

        let first_observation =
            ApplicationReference::new(ApplicationReferenceKind::MycologyObservation, "OBS-FIRST")
                .unwrap();
        let second_event = ApplicationReference::new(
            ApplicationReferenceKind::MycologyBiologicalEvent,
            "EV-SECOND",
        )
        .unwrap();
        let register = composition
            .build_observation_event_links(vec![
                (
                    ObservationId::parse("OBS-FIRST").unwrap(),
                    EventId::parse("EV-FIRST").unwrap(),
                ),
                (
                    ObservationId::parse("OBS-SECOND").unwrap(),
                    EventId::parse("EV-SECOND").unwrap(),
                ),
            ])
            .unwrap();

        assert_eq!(register.links().len(), 2);
        assert_eq!(
            register.links()[0].relation(),
            CrossDomainRelation::ObservationOfBiologicalEvent
        );
        assert_eq!(register.links()[0].source(), &first_observation);
        assert_eq!(register.for_source(&first_observation).len(), 1);
        assert_eq!(register.for_target(&second_event).len(), 1);
        assert_eq!(
            register.for_target(&second_event)[0]
                .source()
                .reference()
                .as_str(),
            "OBS-SECOND"
        );
    }

    #[test]
    fn composition_rejects_the_entire_association_batch_when_a_later_link_crosses_cultures() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let other_culture = CultureRecord {
            id: CultureId::parse("CUL-OTHER").unwrap(),
            strain_id: StrainId::parse("ST-COMP").unwrap(),
            material_id: MaterialReference::new("MAT-COMP").unwrap(),
            parent_id: Some(CultureId::parse("CUL-COMP").unwrap()),
            generation: 1,
        };
        let composition = build_mycology_composition(
            catalog(),
            vec![culture(), other_culture],
            vec![
                event("EV-COMP", "CUL-COMP"),
                event("EV-OTHER", "CUL-OTHER"),
            ],
            vec![],
            vec![
                observation(
                    "OBS-COMP",
                    ObservationTarget::Culture(CultureId::parse("CUL-COMP").unwrap()),
                ),
                observation(
                    "OBS-OTHER",
                    ObservationTarget::Culture(CultureId::parse("CUL-OTHER").unwrap()),
                ),
            ],
            &resolver,
        )
        .unwrap();

        assert_eq!(
            composition.build_observation_event_links(vec![
                (
                    ObservationId::parse("OBS-COMP").unwrap(),
                    EventId::parse("EV-COMP").unwrap(),
                ),
                (
                    ObservationId::parse("OBS-OTHER").unwrap(),
                    EventId::parse("EV-COMP").unwrap(),
                ),
            ]),
            Err(MycologyObservationEventLinkError::Relationship(
                CrossDomainLinkValidationError::RelationshipMismatch
            ))
        );
    }

    #[test]
    fn composition_rejects_duplicate_observation_event_associations() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let composition = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![event("EV-COMP", "CUL-COMP")],
            vec![],
            vec![observation(
                "OBS-COMP",
                ObservationTarget::Culture(CultureId::parse("CUL-COMP").unwrap()),
            )],
            &resolver,
        )
        .unwrap();
        let observation_id = ObservationId::parse("OBS-COMP").unwrap();
        let event_id = EventId::parse("EV-COMP").unwrap();

        assert_eq!(
            composition.build_observation_event_links(vec![
                (observation_id.clone(), event_id.clone()),
                (observation_id, event_id),
            ]),
            Err(MycologyObservationEventLinkError::DuplicateLink)
        );
    }

    #[test]
    fn composition_reports_missing_observation_and_event_references() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let composition = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![event("EV-COMP", "CUL-COMP")],
            vec![],
            vec![observation(
                "OBS-COMP",
                ObservationTarget::Culture(CultureId::parse("CUL-COMP").unwrap()),
            )],
            &resolver,
        )
        .unwrap();

        assert_eq!(
            composition.validate_observation_event_link(
                &ObservationId::parse("OBS-MISSING").unwrap(),
                &EventId::parse("EV-COMP").unwrap(),
            ),
            Err(CrossDomainLinkValidationError::SourceNotFound)
        );
        assert_eq!(
            composition.validate_observation_event_link(
                &ObservationId::parse("OBS-COMP").unwrap(),
                &EventId::parse("EV-MISSING").unwrap(),
            ),
            Err(CrossDomainLinkValidationError::TargetNotFound)
        );
    }
}
