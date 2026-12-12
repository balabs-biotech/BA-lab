//! Composition of bounded-context reference resolvers at the adapter boundary.

use cultureops_application::{
    validate_cross_domain_link_relationship, ApplicationReference, CrossDomainLink,
    CrossDomainLinkValidationError, CrossDomainLinkValidator, CrossDomainReferenceResolver,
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

/// Resolver-backed validator for application-level cross-domain links.
pub struct ResolvedCrossDomainLinkValidator<'a> {
    resolver: &'a dyn CrossDomainReferenceResolver,
}

impl<'a> ResolvedCrossDomainLinkValidator<'a> {
    pub fn new(resolver: &'a dyn CrossDomainReferenceResolver) -> Self {
        Self { resolver }
    }
}

impl CrossDomainLinkValidator for ResolvedCrossDomainLinkValidator<'_> {
    fn validate(&self, link: &CrossDomainLink) -> Result<(), CrossDomainLinkValidationError> {
        validate_cross_domain_link_relationship(self.resolver, link)
    }
}

#[cfg(test)]
mod validator_tests {
    use super::*;
    use cultureops_application::{
        ApplicationReferenceKind, CrossDomainLink, CrossDomainLinkValidator, CrossDomainRelation,
        ResolvedApplicationReference,
    };
    use cultureops_kernel::VersionedReference;

    struct BiologicalResolver {
        sample_culture: &'static str,
    }

    impl CrossDomainReferenceResolver for BiologicalResolver {
        fn resolve(
            &self,
            reference: &ApplicationReference,
        ) -> Result<ResolvedApplicationReference, CrossDomainLinkValidationError> {
            match reference.kind() {
                ApplicationReferenceKind::MycologyBiologicalEvent => {
                    Ok(ResolvedApplicationReference::BiologicalEvent {
                        culture: VersionedReference::new("CUL-1").unwrap(),
                    })
                }
                ApplicationReferenceKind::MycologySample => {
                    Ok(ResolvedApplicationReference::BiologicalSample {
                        reference: reference.reference().clone(),
                        culture: VersionedReference::new(self.sample_culture).unwrap(),
                    })
                }
                _ => Err(CrossDomainLinkValidationError::Unavailable),
            }
        }
    }

    fn event_sample_link() -> CrossDomainLink {
        CrossDomainLink::new(
            CrossDomainRelation::EventSampleOrigin,
            ApplicationReference::new(ApplicationReferenceKind::MycologyBiologicalEvent, "EVT-1")
                .unwrap(),
            ApplicationReference::new(ApplicationReferenceKind::MycologySample, "SMP-1").unwrap(),
            None,
        )
        .unwrap()
    }

    #[test]
    fn resolver_backed_validator_accepts_sample_owned_by_event_culture() {
        let resolver = BiologicalResolver {
            sample_culture: "CUL-1",
        };
        let validator = ResolvedCrossDomainLinkValidator::new(&resolver);
        assert_eq!(validator.validate(&event_sample_link()), Ok(()));
    }

    #[test]
    fn resolver_backed_validator_rejects_sample_owned_by_another_culture() {
        let resolver = BiologicalResolver {
            sample_culture: "CUL-2",
        };
        let validator = ResolvedCrossDomainLinkValidator::new(&resolver);
        assert_eq!(
            validator.validate(&event_sample_link()),
            Err(CrossDomainLinkValidationError::RelationshipMismatch)
        );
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
        let mycology =
            StubResolver::returning(Err(CrossDomainLinkValidationError::ReferenceNotFound));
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
