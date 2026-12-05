//! Validation port for cross-domain associations.
//!
//! Application coordinates relationship checks through this port. Adapters
//! resolve the opaque references with their owning domains and enforce the
//! biological and experimental invariants without exposing domain models here.

use super::CrossDomainLink;

/// Failures returned while validating a cross-domain association.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CrossDomainLinkValidationError {
    SourceNotFound,
    TargetNotFound,
    ReferenceNotFound,
    ContextNotFound,
    RelationshipMismatch,
    Unavailable,
    Unauthorized,
}

/// Port implemented by the application composition layer.
///
/// An implementation is responsible for resolving each reference through its
/// owning domain and checking relationship-specific invariants. For example,
/// an observation/event association must refer to the same biological culture;
/// an experiment-unit/evidence association must refer to the unit's exact target.
/// Implementations must not grant access merely because a reference is valid.
pub trait CrossDomainLinkValidator {
    fn validate(&self, link: &CrossDomainLink) -> Result<(), CrossDomainLinkValidationError>;
}

/// Validates one association before a cross-domain use case proceeds.
pub fn require_valid_cross_domain_link<V: CrossDomainLinkValidator>(
    validator: &V,
    link: &CrossDomainLink,
) -> Result<CrossDomainLink, CrossDomainLinkValidationError> {
    validator.validate(link)?;
    Ok(link.clone())
}

/// Validates a complete set of associations.
///
/// No partial result is returned: the first missing reference, relationship
/// mismatch, authorization failure, or unavailable dependency aborts the batch.
pub fn require_valid_cross_domain_links<V: CrossDomainLinkValidator>(
    validator: &V,
    links: &[CrossDomainLink],
) -> Result<Vec<CrossDomainLink>, CrossDomainLinkValidationError> {
    links
        .iter()
        .map(|link| require_valid_cross_domain_link(validator, link))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ApplicationReference, ApplicationReferenceKind, CrossDomainRelation};

    struct SetValidator {
        valid_links: Vec<CrossDomainLink>,
        failure: Option<CrossDomainLinkValidationError>,
    }

    impl CrossDomainLinkValidator for SetValidator {
        fn validate(&self, link: &CrossDomainLink) -> Result<(), CrossDomainLinkValidationError> {
            if let Some(error) = self.failure {
                return Err(error);
            }
            if self.valid_links.contains(link) {
                Ok(())
            } else {
                Err(CrossDomainLinkValidationError::RelationshipMismatch)
            }
        }
    }

    fn reference(kind: ApplicationReferenceKind, id: &str) -> ApplicationReference {
        ApplicationReference::new(kind, id).unwrap()
    }

    fn observation_event_link() -> CrossDomainLink {
        CrossDomainLink::new(
            CrossDomainRelation::ObservationOfBiologicalEvent,
            reference(
                ApplicationReferenceKind::MycologyObservation,
                "observation:1",
            ),
            reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event:1"),
            None,
        )
        .unwrap()
    }

    #[test]
    fn application_guard_accepts_a_domain_validated_link() {
        let link = observation_event_link();
        let validator = SetValidator {
            valid_links: vec![link.clone()],
            failure: None,
        };

        assert_eq!(require_valid_cross_domain_link(&validator, &link), Ok(link));
    }

    #[test]
    fn application_guard_rejects_a_biologically_inconsistent_link() {
        let link = observation_event_link();
        let validator = SetValidator {
            valid_links: Vec::new(),
            failure: None,
        };

        assert_eq!(
            require_valid_cross_domain_link(&validator, &link),
            Err(CrossDomainLinkValidationError::RelationshipMismatch)
        );
    }

    #[test]
    fn application_guard_preserves_missing_reference_errors() {
        let link = observation_event_link();
        let validator = SetValidator {
            valid_links: Vec::new(),
            failure: Some(CrossDomainLinkValidationError::TargetNotFound),
        };

        assert_eq!(
            require_valid_cross_domain_link(&validator, &link),
            Err(CrossDomainLinkValidationError::TargetNotFound)
        );
    }

    #[test]
    fn application_guard_preserves_authorization_and_availability_errors() {
        let link = observation_event_link();
        for error in [
            CrossDomainLinkValidationError::Unauthorized,
            CrossDomainLinkValidationError::Unavailable,
        ] {
            let validator = SetValidator {
                valid_links: Vec::new(),
                failure: Some(error),
            };
            assert_eq!(
                require_valid_cross_domain_link(&validator, &link),
                Err(error)
            );
        }
    }

    #[test]
    fn batch_validation_returns_all_links_only_when_every_link_is_valid() {
        let first = observation_event_link();
        let second = CrossDomainLink::new(
            CrossDomainRelation::MeasurementOfBiologicalEvent,
            reference(
                ApplicationReferenceKind::LaboratoryMeasurement,
                "measurement:1",
            ),
            reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event:1"),
            None,
        )
        .unwrap();
        let validator = SetValidator {
            valid_links: vec![first.clone(), second.clone()],
            failure: None,
        };

        assert_eq!(
            require_valid_cross_domain_links(&validator, &[first.clone(), second.clone()]),
            Ok(vec![first, second])
        );
    }

    #[test]
    fn batch_validation_returns_no_partial_result_when_a_later_link_fails() {
        let first = observation_event_link();
        let second = CrossDomainLink::new(
            CrossDomainRelation::MeasurementOfBiologicalEvent,
            reference(
                ApplicationReferenceKind::LaboratoryMeasurement,
                "measurement:missing",
            ),
            reference(ApplicationReferenceKind::MycologyBiologicalEvent, "event:1"),
            None,
        )
        .unwrap();
        let validator = SetValidator {
            valid_links: vec![first.clone()],
            failure: None,
        };

        assert_eq!(
            require_valid_cross_domain_links(&validator, &[first, second]),
            Err(CrossDomainLinkValidationError::RelationshipMismatch)
        );
    }

    #[test]
    fn batch_validation_accepts_an_empty_set() {
        let validator = SetValidator {
            valid_links: Vec::new(),
            failure: None,
        };

        assert_eq!(
            require_valid_cross_domain_links(&validator, &[]),
            Ok(Vec::new())
        );
    }
}
