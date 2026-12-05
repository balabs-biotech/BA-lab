//! Transitional adapter resolving application references through Core registries.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BiologicalCatalog, CultureEvent, CultureEventKind, CultureRecord, CultureRegister,
        EventLog, ExperimentRegister, Material, MaterialCategory, MaterialId, MeasurementRegister,
        ObservationRegister, ProtocolExecutionRegister, ProtocolRegister, SampleRegister,
        Species, SpeciesId, Strain, StrainId,
    };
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
                CultureEventKind::Other,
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
        let experiments =
            ExperimentRegister::new(vec![], &protocols, &cultures, &samples).unwrap();
        let outcomes =
            ProtocolExecutionRegister::new(vec![], &experiments, &protocols).unwrap();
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
        let (
            cultures,
            samples,
            events,
            observations,
            measurements,
            experiments,
            outcomes,
        ) = resolver_fixture();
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
