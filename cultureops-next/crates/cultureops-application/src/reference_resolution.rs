//! Versioned application contracts for resolving references across bounded contexts.

use cultureops_kernel::{VersionedReference, VersionedReferenceError};

/// Biological entity kind named by an application-level integration contract.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum BiologicalReferenceKind {
    Culture,
    Sample,
}

/// Opaque biological reference. It carries no Mycology entity or authorization.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct BiologicalReference {
    kind: BiologicalReferenceKind,
    reference: VersionedReference,
}

/// Validation failures for an application-level biological reference.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BiologicalReferenceError {
    InvalidIdentifier,
    InvalidVersion,
}

impl From<VersionedReferenceError> for BiologicalReferenceError {
    fn from(error: VersionedReferenceError) -> Self {
        match error {
            VersionedReferenceError::InvalidIdentifier => Self::InvalidIdentifier,
            VersionedReferenceError::InvalidVersion => Self::InvalidVersion,
        }
    }
}

impl BiologicalReference {
    pub fn culture(value: impl Into<String>) -> Result<Self, BiologicalReferenceError> {
        Self::new(BiologicalReferenceKind::Culture, value)
    }

    pub fn sample(value: impl Into<String>) -> Result<Self, BiologicalReferenceError> {
        Self::new(BiologicalReferenceKind::Sample, value)
    }

    pub fn new(
        kind: BiologicalReferenceKind,
        value: impl Into<String>,
    ) -> Result<Self, BiologicalReferenceError> {
        Ok(Self {
            kind,
            reference: VersionedReference::new(value)?,
        })
    }

    pub fn from_versioned(
        kind: BiologicalReferenceKind,
        value: impl Into<String>,
        version: u16,
    ) -> Result<Self, BiologicalReferenceError> {
        Ok(Self {
            kind,
            reference: VersionedReference::from_versioned(value, version)?,
        })
    }

    pub fn kind(&self) -> BiologicalReferenceKind {
        self.kind
    }

    pub fn reference(&self) -> &VersionedReference {
        &self.reference
    }
}

/// Result status returned by the adapter that owns biological reference lookup.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReferenceResolutionStatus {
    Found,
    NotFound,
}

/// Resolution result contains only the original contract reference and status.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReferenceResolution {
    reference: BiologicalReference,
    status: ReferenceResolutionStatus,
}

impl ReferenceResolution {
    pub fn new(reference: BiologicalReference, status: ReferenceResolutionStatus) -> Self {
        Self { reference, status }
    }

    pub fn reference(&self) -> &BiologicalReference {
        &self.reference
    }

    pub fn status(&self) -> ReferenceResolutionStatus {
        self.status
    }
}

/// Failures at the application integration boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReferenceResolutionError {
    NotFound,
    Unavailable,
    ContractMismatch,
    Unauthorized,
}

/// Port implemented by an application adapter/composition root.
///
/// Implementations may call the owning domain or an authorized repository,
/// but this interface exposes no Mycology internals to Laboratory.
pub trait BiologicalReferenceResolver {
    fn resolve(
        &self,
        reference: &BiologicalReference,
    ) -> Result<ReferenceResolution, ReferenceResolutionError>;
}

/// Requires a reference to resolve before a cross-domain use case proceeds.
pub fn require_resolved_reference<R: BiologicalReferenceResolver>(
    resolver: &R,
    reference: &BiologicalReference,
) -> Result<BiologicalReference, ReferenceResolutionError> {
    let resolution = resolver.resolve(reference)?;
    if resolution.reference() != reference {
        return Err(ReferenceResolutionError::ContractMismatch);
    }

    match resolution.status() {
        ReferenceResolutionStatus::Found => Ok(reference.clone()),
        ReferenceResolutionStatus::NotFound => Err(ReferenceResolutionError::NotFound),
    }
}

/// Resolves a complete set of cross-domain references before a use case proceeds.
///
/// The function returns no partial result: the first authorization, availability,
/// contract, or existence failure aborts the batch.
pub fn require_resolved_references<R: BiologicalReferenceResolver>(
    resolver: &R,
    references: &[BiologicalReference],
) -> Result<Vec<BiologicalReference>, ReferenceResolutionError> {
    references
        .iter()
        .map(|reference| require_resolved_reference(resolver, reference))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeResolver {
        exists: bool,
    }

    impl BiologicalReferenceResolver for FakeResolver {
        fn resolve(
            &self,
            reference: &BiologicalReference,
        ) -> Result<ReferenceResolution, ReferenceResolutionError> {
            Ok(ReferenceResolution::new(
                reference.clone(),
                if self.exists {
                    ReferenceResolutionStatus::Found
                } else {
                    ReferenceResolutionStatus::NotFound
                },
            ))
        }
    }

    #[test]
    fn biological_reference_keeps_kind_and_opaque_contract_version() {
        let reference = BiologicalReference::from_versioned(
            BiologicalReferenceKind::Culture,
            "opaque|culture:42",
            3,
        )
        .unwrap();

        assert_eq!(reference.kind(), BiologicalReferenceKind::Culture);
        assert_eq!(reference.reference().as_str(), "opaque|culture:42");
        assert_eq!(reference.reference().contract_version(), 3);
    }

    #[test]
    fn resolver_contract_can_report_a_found_reference_without_exposing_domain_model() {
        let reference = BiologicalReference::sample("sample:9").unwrap();
        let result = FakeResolver { exists: true }.resolve(&reference).unwrap();

        assert_eq!(result.reference(), &reference);
        assert_eq!(result.status(), ReferenceResolutionStatus::Found);
    }

    #[test]
    fn application_guard_rejects_unresolved_biological_reference() {
        let reference = BiologicalReference::culture("culture:9").unwrap();
        let error =
            require_resolved_reference(&FakeResolver { exists: false }, &reference).unwrap_err();

        assert_eq!(error, ReferenceResolutionError::NotFound);
    }

    #[test]
    fn application_guard_accepts_a_resolved_reference() {
        let reference = BiologicalReference::culture("culture:9").unwrap();
        let resolved =
            require_resolved_reference(&FakeResolver { exists: true }, &reference).unwrap();

        assert_eq!(resolved, reference);
    }

    #[test]
    fn resolver_errors_are_not_converted_into_not_found() {
        struct FailedResolver;

        impl BiologicalReferenceResolver for FailedResolver {
            fn resolve(
                &self,
                _reference: &BiologicalReference,
            ) -> Result<ReferenceResolution, ReferenceResolutionError> {
                Err(ReferenceResolutionError::Unavailable)
            }
        }

        let reference = BiologicalReference::culture("culture:9").unwrap();
        assert_eq!(
            require_resolved_reference(&FailedResolver, &reference),
            Err(ReferenceResolutionError::Unavailable)
        );
    }

    #[test]
    fn biological_reference_rejects_blank_ids_and_zero_versions() {
        assert_eq!(
            BiologicalReference::culture(" "),
            Err(BiologicalReferenceError::InvalidIdentifier)
        );
        assert_eq!(
            BiologicalReference::from_versioned(BiologicalReferenceKind::Sample, "sample:1", 0,),
            Err(BiologicalReferenceError::InvalidVersion)
        );
    }

    #[test]
    fn application_guard_rejects_a_resolver_response_for_a_different_reference() {
        struct MismatchedResolver;

        impl BiologicalReferenceResolver for MismatchedResolver {
            fn resolve(
                &self,
                _reference: &BiologicalReference,
            ) -> Result<ReferenceResolution, ReferenceResolutionError> {
                Ok(ReferenceResolution::new(
                    BiologicalReference::culture("culture:other").unwrap(),
                    ReferenceResolutionStatus::Found,
                ))
            }
        }

        let reference = BiologicalReference::culture("culture:9").unwrap();
        assert_eq!(
            require_resolved_reference(&MismatchedResolver, &reference),
            Err(ReferenceResolutionError::ContractMismatch)
        );
    }
    #[test]
    fn application_guard_resolves_all_references_before_returning_them() {
        let culture = BiologicalReference::culture("culture:1").unwrap();
        let sample = BiologicalReference::sample("sample:2").unwrap();
        let resolver = SetResolver {
            found: vec![culture.clone(), sample.clone()],
            failure: None,
        };

        let resolved =
            require_resolved_references(&resolver, &[culture.clone(), sample.clone()]).unwrap();

        assert_eq!(resolved, vec![culture, sample]);
    }

    #[test]
    fn application_guard_stops_on_the_first_unresolved_reference() {
        let found = BiologicalReference::culture("culture:1").unwrap();
        let missing = BiologicalReference::sample("sample:missing").unwrap();
        let resolver = SetResolver {
            found: vec![found.clone()],
            failure: None,
        };

        assert_eq!(
            require_resolved_references(&resolver, &[found, missing]),
            Err(ReferenceResolutionError::NotFound)
        );
    }

    #[test]
    fn application_guard_propagates_authorization_failures_in_batch_resolution() {
        let reference = BiologicalReference::culture("culture:1").unwrap();
        let resolver = SetResolver {
            found: vec![reference.clone()],
            failure: Some(ReferenceResolutionError::Unauthorized),
        };

        assert_eq!(
            require_resolved_references(&resolver, &[reference]),
            Err(ReferenceResolutionError::Unauthorized)
        );
    }

    #[test]
    fn application_guard_accepts_an_empty_reference_batch() {
        let resolver = SetResolver {
            found: Vec::new(),
            failure: None,
        };

        assert_eq!(require_resolved_references(&resolver, &[]), Ok(Vec::new()));
    }

    struct SetResolver {
        found: Vec<BiologicalReference>,
        failure: Option<ReferenceResolutionError>,
    }

    impl BiologicalReferenceResolver for SetResolver {
        fn resolve(
            &self,
            reference: &BiologicalReference,
        ) -> Result<ReferenceResolution, ReferenceResolutionError> {
            if let Some(error) = self.failure {
                return Err(error);
            }
            Ok(ReferenceResolution::new(
                reference.clone(),
                if self.found.contains(reference) {
                    ReferenceResolutionStatus::Found
                } else {
                    ReferenceResolutionStatus::NotFound
                },
            ))
        }
    }
}

/// Opaque reference to a Laboratory material definition.
///
/// Application owns cross-domain resolution; this contract deliberately
/// contains no Laboratory catalogue type or inventory behavior.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MaterialCatalogReference {
    reference: VersionedReference,
}

impl MaterialCatalogReference {
    pub fn new(value: impl Into<String>) -> Result<Self, BiologicalReferenceError> {
        Ok(Self {
            reference: VersionedReference::new(value)?,
        })
    }

    pub fn from_versioned(
        value: impl Into<String>,
        version: u16,
    ) -> Result<Self, BiologicalReferenceError> {
        Ok(Self {
            reference: VersionedReference::from_versioned(value, version)?,
        })
    }

    pub fn reference(&self) -> &VersionedReference {
        &self.reference
    }
}

/// Resolution result for a Laboratory material definition.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MaterialCatalogResolution {
    reference: MaterialCatalogReference,
    status: ReferenceResolutionStatus,
}

impl MaterialCatalogResolution {
    pub fn new(reference: MaterialCatalogReference, status: ReferenceResolutionStatus) -> Self {
        Self { reference, status }
    }

    pub fn reference(&self) -> &MaterialCatalogReference {
        &self.reference
    }

    pub fn status(&self) -> ReferenceResolutionStatus {
        self.status
    }
}

/// Application port for resolving opaque material references against Laboratory.
pub trait MaterialCatalogResolver {
    fn resolve(
        &self,
        reference: &MaterialCatalogReference,
    ) -> Result<MaterialCatalogResolution, ReferenceResolutionError>;
}

/// Requires a Laboratory material reference to resolve before a use case proceeds.
pub fn require_resolved_material<R: MaterialCatalogResolver>(
    resolver: &R,
    reference: &MaterialCatalogReference,
) -> Result<MaterialCatalogReference, ReferenceResolutionError> {
    let resolution = resolver.resolve(reference)?;
    if resolution.reference() != reference {
        return Err(ReferenceResolutionError::ContractMismatch);
    }

    match resolution.status() {
        ReferenceResolutionStatus::Found => Ok(reference.clone()),
        ReferenceResolutionStatus::NotFound => Err(ReferenceResolutionError::NotFound),
    }
}

/// Resolves a complete set of Laboratory material references before a use case proceeds.
///
/// The function returns no partial result: the first authorization, availability,
/// contract, or existence failure aborts the batch.
pub fn require_resolved_materials<R: MaterialCatalogResolver>(
    resolver: &R,
    references: &[MaterialCatalogReference],
) -> Result<Vec<MaterialCatalogReference>, ReferenceResolutionError> {
    references
        .iter()
        .map(|reference| require_resolved_material(resolver, reference))
        .collect()
}

#[cfg(test)]
mod material_resolution_tests {
    use super::*;

    struct MaterialResolver {
        found: bool,
    }

    impl MaterialCatalogResolver for MaterialResolver {
        fn resolve(
            &self,
            reference: &MaterialCatalogReference,
        ) -> Result<MaterialCatalogResolution, ReferenceResolutionError> {
            Ok(MaterialCatalogResolution::new(
                reference.clone(),
                if self.found {
                    ReferenceResolutionStatus::Found
                } else {
                    ReferenceResolutionStatus::NotFound
                },
            ))
        }
    }

    #[test]
    fn material_reference_preserves_opaque_id_and_contract_version() {
        let reference = MaterialCatalogReference::from_versioned("material:agar", 2).unwrap();

        assert_eq!(reference.reference().as_str(), "material:agar");
        assert_eq!(reference.reference().contract_version(), 2);
    }

    #[test]
    fn application_resolves_material_reference_without_laboratory_dependency() {
        let reference = MaterialCatalogReference::new("material:agar").unwrap();

        assert_eq!(
            require_resolved_material(&MaterialResolver { found: true }, &reference),
            Ok(reference)
        );
    }

    #[test]
    fn application_rejects_unknown_material_reference() {
        let reference = MaterialCatalogReference::new("material:unknown").unwrap();

        assert_eq!(
            require_resolved_material(&MaterialResolver { found: false }, &reference),
            Err(ReferenceResolutionError::NotFound)
        );
    }

    #[test]
    fn application_rejects_material_resolver_contract_mismatch() {
        struct MismatchedMaterialResolver;

        impl MaterialCatalogResolver for MismatchedMaterialResolver {
            fn resolve(
                &self,
                _reference: &MaterialCatalogReference,
            ) -> Result<MaterialCatalogResolution, ReferenceResolutionError> {
                Ok(MaterialCatalogResolution::new(
                    MaterialCatalogReference::new("material:other").unwrap(),
                    ReferenceResolutionStatus::Found,
                ))
            }
        }

        let reference = MaterialCatalogReference::new("material:agar").unwrap();
        assert_eq!(
            require_resolved_material(&MismatchedMaterialResolver, &reference),
            Err(ReferenceResolutionError::ContractMismatch)
        );
    }

    #[test]
    fn application_propagates_material_catalog_unavailability() {
        struct UnavailableMaterialResolver;

        impl MaterialCatalogResolver for UnavailableMaterialResolver {
            fn resolve(
                &self,
                _reference: &MaterialCatalogReference,
            ) -> Result<MaterialCatalogResolution, ReferenceResolutionError> {
                Err(ReferenceResolutionError::Unavailable)
            }
        }

        let reference = MaterialCatalogReference::new("material:agar").unwrap();
        assert_eq!(
            require_resolved_material(&UnavailableMaterialResolver, &reference),
            Err(ReferenceResolutionError::Unavailable)
        );
    }

    #[test]
    fn application_resolves_a_complete_material_reference_batch() {
        let agar = MaterialCatalogReference::new("material:agar").unwrap();
        let grain = MaterialCatalogReference::new("material:grain").unwrap();

        let resolved = require_resolved_materials(
            &MaterialResolver { found: true },
            &[agar.clone(), grain.clone()],
        )
        .unwrap();

        assert_eq!(resolved, vec![agar, grain]);
    }

    #[test]
    fn application_aborts_material_batch_without_returning_partial_results() {
        struct SelectiveResolver;

        impl MaterialCatalogResolver for SelectiveResolver {
            fn resolve(
                &self,
                reference: &MaterialCatalogReference,
            ) -> Result<MaterialCatalogResolution, ReferenceResolutionError> {
                Ok(MaterialCatalogResolution::new(
                    reference.clone(),
                    if reference.reference().as_str() == "material:agar" {
                        ReferenceResolutionStatus::Found
                    } else {
                        ReferenceResolutionStatus::NotFound
                    },
                ))
            }
        }

        let agar = MaterialCatalogReference::new("material:agar").unwrap();
        let missing = MaterialCatalogReference::new("material:missing").unwrap();

        assert_eq!(
            require_resolved_materials(&SelectiveResolver, &[agar, missing]),
            Err(ReferenceResolutionError::NotFound)
        );
    }

    #[test]
    fn application_accepts_an_empty_material_reference_batch() {
        assert_eq!(
            require_resolved_materials(&MaterialResolver { found: true }, &[]),
            Ok(Vec::new())
        );
    }
}
