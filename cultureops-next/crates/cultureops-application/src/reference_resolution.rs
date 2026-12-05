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
        let error = require_resolved_reference(
            &FakeResolver { exists: false },
            &reference,
        )
        .unwrap_err();

        assert_eq!(error, ReferenceResolutionError::NotFound);
    }

    #[test]
    fn application_guard_accepts_a_resolved_reference() {
        let reference = BiologicalReference::culture("culture:9").unwrap();
        let resolved = require_resolved_reference(
            &FakeResolver { exists: true },
            &reference,
        )
        .unwrap();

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
            BiologicalReference::from_versioned(
                BiologicalReferenceKind::Sample,
                "sample:1",
                0,
            ),
            Err(BiologicalReferenceError::InvalidVersion)
        );
    }
}
