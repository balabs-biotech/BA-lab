//! Application-level composition for Laboratory measurements with biological subjects.

use cultureops_laboratory::{
    MeasurementRecord, MeasurementRegister, MeasurementRegisterError, MeasurementSubjectKind,
};
use cultureops_mycology::{CultureId, MycologyCultureRegister, MycologySampleRegister, SampleId};

/// Failure while validating the biological subject of a Laboratory measurement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MeasurementCompositionError {
    InvalidSubjectReference {
        measurement_id: String,
    },
    CultureNotFound {
        measurement_id: String,
        culture_id: String,
    },
    SampleNotFound {
        measurement_id: String,
        sample_id: String,
    },
    Laboratory(MeasurementRegisterError),
}

/// Validates biological subject existence at the application boundary, then
/// delegates measurement identity and ordering to Laboratory.
///
/// The Laboratory model remains independent: this adapter does not modify or
/// reinterpret the opaque subject reference stored on each measurement.
pub fn build_validated_measurement_register(
    measurements: Vec<MeasurementRecord>,
    cultures: &MycologyCultureRegister,
    samples: &MycologySampleRegister,
) -> Result<MeasurementRegister, MeasurementCompositionError> {
    for measurement in &measurements {
        let subject = measurement.subject();
        match subject.kind() {
            MeasurementSubjectKind::Culture => {
                let value = subject.reference().as_str();
                let id = CultureId::parse(value).map_err(|_| {
                    MeasurementCompositionError::InvalidSubjectReference {
                        measurement_id: measurement.id().to_owned(),
                    }
                })?;
                cultures.culture(&id).map_err(|_| {
                    MeasurementCompositionError::CultureNotFound {
                        measurement_id: measurement.id().to_owned(),
                        culture_id: value.to_owned(),
                    }
                })?;
            }
            MeasurementSubjectKind::Sample => {
                let value = subject.reference().as_str();
                let id = SampleId::parse(value).map_err(|_| {
                    MeasurementCompositionError::InvalidSubjectReference {
                        measurement_id: measurement.id().to_owned(),
                    }
                })?;
                samples
                    .sample(&id)
                    .map_err(|_| MeasurementCompositionError::SampleNotFound {
                        measurement_id: measurement.id().to_owned(),
                        sample_id: value.to_owned(),
                    })?;
            }
        }
    }

    MeasurementRegister::new(measurements).map_err(MeasurementCompositionError::Laboratory)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_laboratory::{
        MeasurementRecord, MeasurementRegister as LaboratoryMeasurementRegister,
        MeasurementSubject,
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
