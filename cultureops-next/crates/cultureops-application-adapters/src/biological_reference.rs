//! Mycology-backed implementation of the Application biological reference port.

use cultureops_application::{
    BiologicalReference, BiologicalReferenceKind, BiologicalReferenceResolver, ReferenceResolution,
    ReferenceResolutionError, ReferenceResolutionStatus,
};
use cultureops_mycology::{
    CultureId, MycologyCultureRegister, MycologyCultureRegisterError, MycologySampleRegister,
    MycologySampleRegisterError, SampleId,
};

/// Resolves Culture and Sample references against their Mycology-owned registers.
///
/// This adapter checks existence only. Authorization remains a separate use-case
/// decision; an opaque reference never grants access by itself.
pub struct MycologyBiologicalReferenceResolver<'a> {
    cultures: &'a MycologyCultureRegister,
    samples: &'a MycologySampleRegister,
}

impl<'a> MycologyBiologicalReferenceResolver<'a> {
    pub fn new(cultures: &'a MycologyCultureRegister, samples: &'a MycologySampleRegister) -> Self {
        Self { cultures, samples }
    }
}

impl BiologicalReferenceResolver for MycologyBiologicalReferenceResolver<'_> {
    fn resolve(
        &self,
        reference: &BiologicalReference,
    ) -> Result<ReferenceResolution, ReferenceResolutionError> {
        let status = match reference.kind() {
            BiologicalReferenceKind::Culture => {
                let id = CultureId::parse(reference.reference().as_str())
                    .map_err(|_| ReferenceResolutionError::NotFound)?;
                match self.cultures.culture(&id) {
                    Ok(_) => ReferenceResolutionStatus::Found,
                    Err(MycologyCultureRegisterError::CultureNotFound) => {
                        ReferenceResolutionStatus::NotFound
                    }
                    Err(_) => return Err(ReferenceResolutionError::Unavailable),
                }
            }
            BiologicalReferenceKind::Sample => {
                let id = SampleId::parse(reference.reference().as_str())
                    .map_err(|_| ReferenceResolutionError::NotFound)?;
                match self.samples.sample(&id) {
                    Ok(_) => ReferenceResolutionStatus::Found,
                    Err(MycologySampleRegisterError::SampleNotFound) => {
                        ReferenceResolutionStatus::NotFound
                    }
                    Err(_) => return Err(ReferenceResolutionError::Unavailable),
                }
            }
        };

        Ok(ReferenceResolution::new(reference.clone(), status))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_application::require_resolved_reference;
    use cultureops_mycology::{
        BiologicalCatalog, CultureRecord, MaterialReference, MycologyCultureRegister, SampleRecord,
        Species, SpeciesId, Strain, StrainId,
    };

    fn registers() -> (MycologyCultureRegister, MycologySampleRegister) {
        let species_id = SpeciesId::parse("SP-ADAPTER").unwrap();
        let strain_id = StrainId::parse("ST-ADAPTER").unwrap();
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: species_id.clone(),
                scientific_name: "Pleurotus ostreatus".to_owned(),
            }],
            vec![Strain {
                id: strain_id.clone(),
                species_id,
                designation: "BA-ADAPTER".to_owned(),
            }],
        )
        .unwrap();
        let cultures = MycologyCultureRegister::new(
            catalog,
            vec![CultureRecord {
                id: CultureId::parse("CUL-ADAPTER").unwrap(),
                strain_id,
                material_id: MaterialReference::new("MAT-OPAQUE").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = MycologySampleRegister::new(
            vec![SampleRecord::new(
                SampleId::parse("SMP-ADAPTER").unwrap(),
                CultureId::parse("CUL-ADAPTER").unwrap(),
                None,
                100,
            )],
            &cultures,
        )
        .unwrap();
        (cultures, samples)
    }

    #[test]
    fn resolves_culture_reference_and_preserves_contract_version() {
        let (cultures, samples) = registers();
        let resolver = MycologyBiologicalReferenceResolver::new(&cultures, &samples);
        let reference =
            BiologicalReference::from_versioned(BiologicalReferenceKind::Culture, "CUL-ADAPTER", 3)
                .unwrap();

        let resolved = require_resolved_reference(&resolver, &reference).unwrap();

        assert_eq!(resolved, reference);
        assert_eq!(resolved.reference().contract_version(), 3);
    }

    #[test]
    fn resolves_sample_reference() {
        let (cultures, samples) = registers();
        let resolver = MycologyBiologicalReferenceResolver::new(&cultures, &samples);
        let reference = BiologicalReference::sample("SMP-ADAPTER").unwrap();

        assert_eq!(
            require_resolved_reference(&resolver, &reference),
            Ok(reference)
        );
    }

    #[test]
    fn reports_missing_culture_without_confusing_it_with_unavailability() {
        let (cultures, samples) = registers();
        let resolver = MycologyBiologicalReferenceResolver::new(&cultures, &samples);
        let reference = BiologicalReference::culture("CUL-MISSING").unwrap();

        assert_eq!(
            require_resolved_reference(&resolver, &reference),
            Err(ReferenceResolutionError::NotFound)
        );
    }

    #[test]
    fn reports_missing_sample_without_confusing_it_with_unavailability() {
        let (cultures, samples) = registers();
        let resolver = MycologyBiologicalReferenceResolver::new(&cultures, &samples);
        let reference = BiologicalReference::sample("SMP-MISSING").unwrap();

        assert_eq!(
            require_resolved_reference(&resolver, &reference),
            Err(ReferenceResolutionError::NotFound)
        );
    }

    #[test]
    fn does_not_silently_normalize_biological_identifiers() {
        let (cultures, samples) = registers();
        let resolver = MycologyBiologicalReferenceResolver::new(&cultures, &samples);
        let reference = BiologicalReference::culture("CUL-ADAPTER ").unwrap();

        assert_eq!(
            require_resolved_reference(&resolver, &reference),
            Err(ReferenceResolutionError::NotFound)
        );
    }
}
