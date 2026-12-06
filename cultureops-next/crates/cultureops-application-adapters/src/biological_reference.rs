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
    fn authorized_measurement_use_case_resolves_real_mycology_culture_before_recording() {
        use cultureops_application::{
            execute_authorized_biological_use_case, UseCaseAuthorizationPort,
            UseCaseAuthorizationRequest, UseCasePermission, UseCaseTransaction,
            UseCaseUnitOfWork,
        };
        use cultureops_kernel::{ApplicationContext, OrganizationId, RequestId, UserId};
        use cultureops_laboratory::{MeasurementRecord, MeasurementSubject};
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };

        struct Transaction {
            commits: Arc<AtomicUsize>,
            committed: bool,
        }
        impl UseCaseTransaction for Transaction {
            type Error = &'static str;
            fn commit(mut self) -> Result<(), Self::Error> {
                self.commits.fetch_add(1, Ordering::SeqCst);
                self.committed = true;
                Ok(())
            }
        }
        impl Drop for Transaction {
            fn drop(&mut self) {
                // A real storage adapter performs rollback on drop.
            }
        }
        struct UnitOfWork(Arc<AtomicUsize>);
        impl UseCaseUnitOfWork for UnitOfWork {
            type Error = &'static str;
            type Transaction = Transaction;
            fn begin(&self, _: &ApplicationContext) -> Result<Transaction, Self::Error> {
                Ok(Transaction {
                    commits: self.0.clone(),
                    committed: false,
                })
            }
        }
        struct Allow;
        impl UseCaseAuthorizationPort<Transaction> for Allow {
            type Error = &'static str;
            fn authorize(
                &self,
                _: &mut Transaction,
                _: &UseCaseAuthorizationRequest,
            ) -> Result<bool, Self::Error> {
                Ok(true)
            }
        }

        let (cultures, samples) = registers();
        let resolver = MycologyBiologicalReferenceResolver::new(&cultures, &samples);
        let commits = Arc::new(AtomicUsize::new(0));
        let unit_of_work = UnitOfWork(commits.clone());
        let context = ApplicationContext::new(
            UserId::parse("user-1").unwrap(),
            OrganizationId::parse("org-1").unwrap(),
            RequestId::parse("request-1").unwrap(),
        );
        let authorization_request = UseCaseAuthorizationRequest::new(
            context,
            UseCasePermission::Create,
            "measurement",
            "MEAS-ADAPTER",
        )
        .unwrap();
        let biological_reference = BiologicalReference::culture("CUL-ADAPTER").unwrap();

        let measurement = execute_authorized_biological_use_case(
            &unit_of_work,
            &Allow,
            &resolver,
            &authorization_request,
            &biological_reference,
            |_: &mut Transaction, resolved| {
                let subject = MeasurementSubject::culture(resolved.reference().as_str())
                    .map_err(|_| "invalid biological subject")?;
                MeasurementRecord::new(
                    "MEAS-ADAPTER",
                    subject,
                    "temperature",
                    24.5,
                    "Cel",
                    1_800_000_000,
                    Some("thermometer".to_owned()),
                    Some("INC-01".to_owned()),
                )
                .map_err(|_| "invalid measurement")
            },
        )
        .unwrap();

        assert_eq!(measurement.id(), "MEAS-ADAPTER");
        assert_eq!(measurement.subject().reference().as_str(), "CUL-ADAPTER");
        assert_eq!(measurement.value(), 24.5);
        assert_eq!(commits.load(Ordering::SeqCst), 1);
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
