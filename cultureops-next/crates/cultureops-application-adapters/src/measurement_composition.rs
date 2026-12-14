//! Application-level composition for Laboratory measurements with biological subjects.

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_laboratory::{
        MeasurementRecord, MeasurementSubject, MeasurementRegister as LaboratoryMeasurementRegister,
    };
    use cultureops_mycology::{
        BiologicalCatalog, CultureId, CultureRecord, MaterialReference, MycologyCultureRegister,
        MycologySampleRegister, SampleId, SampleRecord, Species, SpeciesId, Strain, StrainId,
    };

    fn biological_registers() -> (MycologyCultureRegister, MycologySampleRegister) {
        let species_id = SpeciesId::parse("SP-MEASURE").unwrap();
        let strain_id = StrainId::parse("ST-MEASURE").unwrap();
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: species_id.clone(),
                scientific_name: "Pleurotus ostreatus".to_owned(),
            }],
            vec![Strain {
                id: strain_id.clone(),
                species_id,
                designation: "BA-MEASURE".to_owned(),
            }],
        )
        .unwrap();
        let cultures = MycologyCultureRegister::new(
            catalog,
            vec![CultureRecord {
                id: CultureId::parse("CUL-MEASURE").unwrap(),
                strain_id,
                material_id: MaterialReference::new("MAT-OPAQUE").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = MycologySampleRegister::new(
            vec![SampleRecord::new(
                SampleId::parse("SMP-MEASURE").unwrap(),
                CultureId::parse("CUL-MEASURE").unwrap(),
                None,
                10,
            )],
            &cultures,
        )
        .unwrap();
        (cultures, samples)
    }

    fn measurement(id: &str, subject: MeasurementSubject) -> MeasurementRecord {
        MeasurementRecord::new(id, subject, "temperature", 24.5, "Cel", 10, None, None).unwrap()
    }

    #[test]
    fn measurement_composition_accepts_existing_culture_and_sample_subjects() {
        let (cultures, samples) = biological_registers();
        let result: LaboratoryMeasurementRegister = build_validated_measurement_register(
            vec![
                measurement(
                    "MEAS-CULTURE",
                    MeasurementSubject::culture("CUL-MEASURE").unwrap(),
                ),
                measurement(
                    "MEAS-SAMPLE",
                    MeasurementSubject::sample("SMP-MEASURE").unwrap(),
                ),
            ],
            &cultures,
            &samples,
        )
        .unwrap();

        assert_eq!(result.measurements().len(), 2);
    }

    #[test]
    fn measurement_composition_rejects_a_missing_culture_subject() {
        let (cultures, samples) = biological_registers();
        let result = build_validated_measurement_register(
            vec![measurement(
                "MEAS-MISSING",
                MeasurementSubject::culture("CUL-MISSING").unwrap(),
            )],
            &cultures,
            &samples,
        );

        assert_eq!(
            result,
            Err(MeasurementCompositionError::CultureNotFound {
                measurement_id: "MEAS-MISSING".to_owned(),
                culture_id: "CUL-MISSING".to_owned(),
            })
        );
    }

    #[test]
    fn measurement_composition_rejects_a_missing_sample_subject() {
        let (cultures, samples) = biological_registers();
        let result = build_validated_measurement_register(
            vec![measurement(
                "MEAS-MISSING",
                MeasurementSubject::sample("SMP-MISSING").unwrap(),
            )],
            &cultures,
            &samples,
        );

        assert_eq!(
            result,
            Err(MeasurementCompositionError::SampleNotFound {
                measurement_id: "MEAS-MISSING".to_owned(),
                sample_id: "SMP-MISSING".to_owned(),
            })
        );
    }

    #[test]
    fn measurement_composition_preserves_laboratory_duplicate_id_validation() {
        let (cultures, samples) = biological_registers();
        let subject = MeasurementSubject::culture("CUL-MEASURE").unwrap();
        let result = build_validated_measurement_register(
            vec![
                measurement("MEAS-DUPLICATE", subject.clone()),
                measurement("MEAS-DUPLICATE", subject),
            ],
            &cultures,
            &samples,
        );

        assert_eq!(
            result,
            Err(MeasurementCompositionError::Laboratory(
                cultureops_laboratory::MeasurementRegisterError::DuplicateMeasurementId
            ))
        );
    }

}
