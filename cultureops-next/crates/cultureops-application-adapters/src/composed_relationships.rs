//! Composition of bounded-context reference resolvers at the adapter boundary.

use cultureops_application::{
    ApplicationReference, CrossDomainLinkValidationError, CrossDomainReferenceResolver,
    ResolvedApplicationReference,
};

/// Dispatches cross-domain references to their owning bounded-context adapter.
///
/// Unavailable means that the adapter does not own the reference kind. Domain
/// failures such as ReferenceNotFound are terminal and are never masked by the
/// next adapter.
pub struct CompositeCrossDomainReferenceResolver<'a> {
    mycology: &'a dyn CrossDomainReferenceResolver,
    laboratory: &'a dyn CrossDomainReferenceResolver,
}

impl<'a> CompositeCrossDomainReferenceResolver<'a> {
    pub fn new(
        mycology: &'a dyn CrossDomainReferenceResolver,
        laboratory: &'a dyn CrossDomainReferenceResolver,
    ) -> Self {
        Self {
            mycology,
            laboratory,
        }
    }
}

impl CrossDomainReferenceResolver for CompositeCrossDomainReferenceResolver<'_> {
    fn resolve(
        &self,
        reference: &ApplicationReference,
    ) -> Result<ResolvedApplicationReference, CrossDomainLinkValidationError> {
        match self.mycology.resolve(reference) {
            Err(CrossDomainLinkValidationError::Unavailable) => self.laboratory.resolve(reference),
            result => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_application::ApplicationReferenceKind;
    use std::cell::Cell;
    
    struct StubResolver {
        result: Result<ResolvedApplicationReference, CrossDomainLinkValidationError>,
        calls: Cell<usize>,
    }
    
    impl StubResolver {
        fn returning(
            result: Result<ResolvedApplicationReference, CrossDomainLinkValidationError>,
        ) -> Self {
            Self {
                result,
                calls: Cell::new(0),
            }
        }
    }
    
    impl CrossDomainReferenceResolver for StubResolver {
        fn resolve(
            &self,
            _reference: &ApplicationReference,
        ) -> Result<ResolvedApplicationReference, CrossDomainLinkValidationError> {
            self.calls.set(self.calls.get() + 1);
            self.result.clone()
        }
    }
    
    #[test]
    fn composed_resolver_delegates_laboratory_references_after_mycology_declines_them() {
        let mycology = StubResolver::returning(Err(CrossDomainLinkValidationError::Unavailable));
        let laboratory =
            StubResolver::returning(Ok(ResolvedApplicationReference::LaboratoryExperiment));
        let resolver = super::CompositeCrossDomainReferenceResolver::new(&mycology, &laboratory);
        let reference = ApplicationReference::new(
            ApplicationReferenceKind::LaboratoryExperiment,
            "EXP-COMPOSED",
        )
        .unwrap();
    
        assert_eq!(
            resolver.resolve(&reference),
            Ok(ResolvedApplicationReference::LaboratoryExperiment)
        );
        assert_eq!(mycology.calls.get(), 1);
        assert_eq!(laboratory.calls.get(), 1);
    }
    
    #[test]
    fn composed_resolver_does_not_hide_a_mycology_reference_not_found_error() {
        let mycology = StubResolver::returning(Err(CrossDomainLinkValidationError::ReferenceNotFound));
        let laboratory =
            StubResolver::returning(Ok(ResolvedApplicationReference::LaboratoryExperiment));
        let resolver = super::CompositeCrossDomainReferenceResolver::new(&mycology, &laboratory);
        let reference =
            ApplicationReference::new(ApplicationReferenceKind::MycologyCulture, "CUL-MISSING")
                .unwrap();
    
        assert_eq!(
            resolver.resolve(&reference),
            Err(CrossDomainLinkValidationError::ReferenceNotFound)
        );
        assert_eq!(mycology.calls.get(), 1);
        assert_eq!(laboratory.calls.get(), 0);
    }
    
    #[test]
    fn composed_resolver_returns_unavailable_when_no_domain_owns_the_reference() {
        let mycology = StubResolver::returning(Err(CrossDomainLinkValidationError::Unavailable));
        let laboratory = StubResolver::returning(Err(CrossDomainLinkValidationError::Unavailable));
        let resolver = super::CompositeCrossDomainReferenceResolver::new(&mycology, &laboratory);
        let reference = ApplicationReference::new(
            ApplicationReferenceKind::LaboratoryExperiment,
            "EXP-UNKNOWN",
        )
        .unwrap();
    
        assert_eq!(
            resolver.resolve(&reference),
            Err(CrossDomainLinkValidationError::Unavailable)
        );
        assert_eq!(mycology.calls.get(), 1);
        assert_eq!(laboratory.calls.get(), 1);
    }
    
}
